//! GIF/PNG backdrop painted behind every transparent cell.
//!
//! Cells whose background is the terminal default (`Reset`) are treated as
//! transparent. Blank ones become two square "pixels" via a half block, in a
//! muted strength. Cells holding text keep the plain terminal background, so
//! text stays readable and no colour patches follow it when it scrolls. Configured
//! through `[theme] backdrop`: the name of a GIF/PNG file in
//! `<config dir>/backdrops/`, or a path to one.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use super::backdrop_image::{BackdropImage, ScaledFrames};
use crate::protocol::{CellData, FrameData};

const RESET: u32 = 0;
const RGB_TAG: u32 = 0x02_00_00_00;
const UPPER_HALF: &str = "\u{2580}";
const LOWER_HALF: &str = "\u{2584}";
// Reverse video, underline and strikethrough would expose the replaced glyph.
const UNSAFE_MODIFIERS: u16 = 0b0000_0001_0110_1000;
// Pixels below this coverage count as transparent.
const ALPHA_THRESHOLD: u8 = 128;

/// Value that turns the backdrop off.
pub(crate) const OFF: &str = "off";
/// Folder under the config directory searched for backdrops by name.
pub(crate) const BACKDROP_DIR: &str = "backdrops";
const IMAGE_EXTENSIONS: &[&str] = &["gif", "png"];
const DEFAULT_OPACITY: u8 = 55;
const DEFAULT_FPS: u8 = 8;
const MAX_FPS: u8 = 30;

#[derive(Debug, Clone)]
pub(crate) struct BackdropConfig {
    /// The configured value, [`OFF`] when unset.
    pub name: String,
    /// What to draw; `None` when off or when the image failed to load.
    pub source: Option<Arc<BackdropImage>>,
    /// Scene strength behind blank cells, 0.0..=1.0.
    pub opacity: f32,
    /// Frame rate cap; 0 keeps a still image.
    pub fps: u8,
    /// Four pixels per cell (2x2 quadrant blocks) instead of two.
    pub high_detail: bool,
}

impl Default for BackdropConfig {
    fn default() -> Self {
        Self {
            name: OFF.to_owned(),
            source: None,
            opacity: f32::from(DEFAULT_OPACITY) / 100.0,
            fps: DEFAULT_FPS,
            high_detail: false,
        }
    }
}

impl BackdropConfig {
    /// Builds the backdrop from `[theme]`. An image that is unchanged on disk is
    /// reused from `previous` instead of being decoded again. A source that
    /// fails to load leaves the backdrop off and comes back as a diagnostic.
    pub(crate) fn from_theme(
        theme: &crate::config::ThemeConfig,
        config_dir: Option<&Path>,
        previous: Option<&Self>,
    ) -> (Self, Option<String>) {
        let settings = Self {
            opacity: f32::from(theme.backdrop_opacity.unwrap_or(DEFAULT_OPACITY).min(100)) / 100.0,
            fps: theme.backdrop_fps.unwrap_or(DEFAULT_FPS).min(MAX_FPS),
            high_detail: theme
                .backdrop_detail
                .as_deref()
                .is_some_and(|detail| detail.trim().eq_ignore_ascii_case("high")),
            ..Self::default()
        };
        let name = theme
            .backdrop
            .as_deref()
            .map(str::trim)
            .filter(|name| !name.is_empty())
            .unwrap_or(OFF);
        settings.with_source(name, config_dir, previous)
    }

    /// The same opacity and frame rate with another source, for previews.
    pub(crate) fn with_source(
        &self,
        name: &str,
        config_dir: Option<&Path>,
        previous: Option<&Self>,
    ) -> (Self, Option<String>) {
        let (source, diagnostic) = match load_source(name, config_dir, previous) {
            Ok(source) => (source, None),
            Err(err) => (None, Some(format!("theme.backdrop: {err}; backdrop off"))),
        };
        let config = Self {
            name: name.to_owned(),
            source,
            opacity: self.opacity,
            fps: self.fps,
            high_detail: self.high_detail,
        };
        (config, diagnostic)
    }

    pub(crate) fn frame_interval(&self) -> Option<std::time::Duration> {
        if self.fps == 0 {
            return None;
        }
        let image = self.source.as_ref().filter(|image| image.is_animated())?;
        let cap_ms = 1000 / u64::from(self.fps);
        Some(std::time::Duration::from_millis(
            cap_ms.max(u64::from(image.min_delay_ms())),
        ))
    }
}

/// Whether two configured backdrop values name the same source.
pub(crate) fn same_name(a: &str, b: &str) -> bool {
    a.trim().eq_ignore_ascii_case(b.trim())
}

/// Every backdrop that can be chosen by name: off, then the images in `<config dir>/backdrops/`, sorted. Reads the directory, so
/// call it when a picker opens, never while rendering.
pub(crate) fn choices(config_dir: Option<&Path>) -> Vec<String> {
    let mut images: Vec<String> = config_dir
        .map(|dir| dir.join(BACKDROP_DIR))
        .and_then(|dir| std::fs::read_dir(dir).ok())
        .into_iter()
        .flatten()
        .filter_map(Result::ok)
        .filter(|entry| entry.file_type().is_ok_and(|kind| !kind.is_dir()))
        .filter_map(|entry| {
            let path = entry.path();
            let extension = path.extension()?.to_str()?.to_ascii_lowercase();
            IMAGE_EXTENSIONS
                .contains(&extension.as_str())
                .then(|| path.file_stem()?.to_str().map(str::to_owned))
                .flatten()
        })
        .filter(|stem| !same_name(stem, OFF))
        .collect();
    images.sort_by_key(|name| name.to_lowercase());
    images.dedup_by(|a, b| same_name(a, b));
    std::iter::once(OFF.to_owned()).chain(images).collect()
}

fn load_source(
    name: &str,
    config_dir: Option<&Path>,
    previous: Option<&BackdropConfig>,
) -> Result<Option<Arc<BackdropImage>>, String> {
    if same_name(name, OFF) {
        return Ok(None);
    }
    let path = resolve_path(name, config_dir)?;
    let modified = std::fs::metadata(&path)
        .and_then(|metadata| metadata.modified())
        .ok();
    let reusable = previous
        .and_then(|previous| previous.source.as_ref())
        .filter(|image| image.path == path && modified.is_some() && image.modified == modified)
        .map(Arc::clone);
    let image = match reusable {
        Some(image) => image,
        None => Arc::new(BackdropImage::load(&path)?),
    };
    Ok(Some(image))
}

/// A bare name such as `neon-skyline` is looked up as a GIF or PNG in
/// `<config dir>/backdrops/`. Anything else is a file path; relative paths
/// resolve against the config directory.
fn resolve_path(value: &str, config_dir: Option<&Path>) -> Result<PathBuf, String> {
    let as_path = Path::new(value);
    let bare = as_path.components().count() == 1
        && as_path.extension().is_none()
        && !value.starts_with('~');
    if bare {
        let dir = config_dir
            .map(|dir| dir.join(BACKDROP_DIR))
            .ok_or_else(|| format!("no config directory to look up {value:?} in"))?;
        return IMAGE_EXTENSIONS
            .iter()
            .map(|extension| dir.join(format!("{value}.{extension}")))
            .find(|path| path.is_file())
            .ok_or_else(|| {
                format!(
                    "no backdrop named {value:?}; expected {value}.gif or {value}.png in {}",
                    dir.display()
                )
            });
    }
    let path = crate::worktree::expand_tilde_path(value);
    Ok(match config_dir {
        Some(dir) if path.is_relative() => dir.join(path),
        _ => path,
    })
}

/// Per-client render cache for image backdrops.
#[derive(Default)]
pub(crate) struct BackdropCache {
    scaled: ScaledFrames,
}

type Rgb = [f32; 3];

/// How long the scene holds still after a key press, paste, scroll or click.
pub(crate) const INPUT_HOLD: std::time::Duration = std::time::Duration::from_millis(750);

/// Full opacity mixes the scene this far toward its true colours, which keeps
/// pane text readable next to it.
const READABLE_STRENGTH: f32 = 0.6;

/// Paints the backdrop into every transparent cell of `frame`. The scene fades
/// toward `base`, the theme's panel colour, as opacity drops; a terminal-default
/// panel fades toward black.
pub(crate) fn paint(
    frame: &mut FrameData,
    config: &BackdropConfig,
    base: ratatui::style::Color,
    elapsed: std::time::Duration,
    cache: &mut BackdropCache,
) {
    let Some(image) = config.source.as_ref() else {
        return;
    };
    let width = usize::from(frame.width);
    let height = usize::from(frame.height);
    if width == 0 || height == 0 {
        return;
    }
    let base = match base {
        ratatui::style::Color::Rgb(r, g, b) => [f32::from(r), f32::from(g), f32::from(b)],
        _ => [0.0; 3],
    };
    let elapsed_ms = u64::try_from(elapsed.as_millis()).unwrap_or(u64::MAX);
    let index = image.frame_at(elapsed_ms);
    let columns = if config.high_detail { 2 } else { 1 };
    let pixel_width = width * columns;
    let pixels = cache.scaled.frame(image, index, pixel_width, height * 2);
    let pixel = |x: usize, y: usize| {
        let px = pixels.get(y * pixel_width + x)?;
        (px[3] >= ALPHA_THRESHOLD).then(|| [f32::from(px[0]), f32::from(px[1]), f32::from(px[2])])
    };
    if config.high_detail {
        paint_quadrants(frame, base, config.opacity, pixel);
    } else {
        paint_pixels(frame, base, config.opacity, pixel);
    }
}

/// Cells the backdrop may draw into: blank, default background, no
/// hyperlink, styling that keeps a replaced glyph hidden, and not the cursor.
/// Text cells are left alone: a tinted cell behind each glyph shows up as
/// colour patches that move with scrolling.
fn backdrop_cells(frame: &mut FrameData) -> impl Iterator<Item = (usize, usize, &mut CellData)> {
    let width = usize::from(frame.width).max(1);
    let cursor = frame
        .cursor
        .as_ref()
        .filter(|cursor| cursor.visible)
        .map(|cursor| (usize::from(cursor.x), usize::from(cursor.y)));
    frame
        .cells
        .iter_mut()
        .enumerate()
        .map(move |(index, cell)| (index % width, index / width, cell))
        .filter(move |(col, row, cell)| {
            cell.bg == RESET
                && !cell.skip
                && cell.modifier & UNSAFE_MODIFIERS == 0
                && (cell.symbol == " " || cell.symbol.is_empty())
                && cell.hyperlink.is_none()
                && cursor != Some((*col, *row))
        })
}

/// Quadrant glyphs indexed by which of the four pixels use the foreground:
/// bit 0 top-left, 1 top-right, 2 bottom-left, 3 bottom-right.
const QUADRANTS: [&str; 16] = [
    " ", "\u{2598}", "\u{259D}", "\u{2580}", "\u{2596}", "\u{258C}", "\u{259E}", "\u{259B}",
    "\u{2597}", "\u{259A}", "\u{2590}", "\u{259C}", "\u{2584}", "\u{2599}", "\u{259F}", "\u{2588}",
];

/// Draws each blank cell as 2x2 pixels. A cell holds only two colours, so its
/// four pixels are split into the two most different groups and each group
/// shows its average colour.
fn paint_quadrants(
    frame: &mut FrameData,
    base: Rgb,
    opacity: f32,
    pixel: impl Fn(usize, usize) -> Option<Rgb>,
) {
    let strength = opacity * READABLE_STRENGTH;
    for (col, row, cell) in backdrop_cells(frame) {
        let raw = [
            pixel(col * 2, row * 2),
            pixel(col * 2 + 1, row * 2),
            pixel(col * 2, row * 2 + 1),
            pixel(col * 2 + 1, row * 2 + 1),
        ];
        if raw.iter().all(Option::is_none) {
            continue;
        }
        // Transparent pixels show the theme base, which is what the plain
        // terminal background looks like next to the mixed colours.
        let colors = raw.map(|px| px.map_or(base, |px| mix(base, px, strength)));
        let (mask, fg, bg) = split_two(&colors);
        cell.symbol.clear();
        if mask == 0 || mask == 15 {
            cell.symbol.push(' ');
            cell.bg = pack(if mask == 0 { bg } else { fg });
        } else {
            cell.symbol.push_str(QUADRANTS[mask]);
            cell.fg = pack(fg);
            cell.bg = pack(bg);
        }
    }
}

/// Splits four colours into two groups around the most distant pair.
/// Returns the foreground mask and the two group averages.
fn split_two(colors: &[Rgb; 4]) -> (usize, Rgb, Rgb) {
    let distance =
        |a: Rgb, b: Rgb| (a[0] - b[0]).powi(2) + (a[1] - b[1]).powi(2) + (a[2] - b[2]).powi(2);
    let mut seeds = (0, 0, -1.0_f32);
    for i in 0..4 {
        for j in i + 1..4 {
            let d = distance(colors[i], colors[j]);
            if d > seeds.2 {
                seeds = (i, j, d);
            }
        }
    }
    let (fg_seed, bg_seed) = (colors[seeds.0], colors[seeds.1]);
    let mut mask = 0;
    let (mut fg, mut bg) = (([0.0; 3], 0.0), ([0.0; 3], 0.0));
    for (index, color) in colors.iter().enumerate() {
        let group = if distance(*color, fg_seed) <= distance(*color, bg_seed) {
            mask |= 1 << index;
            &mut fg
        } else {
            &mut bg
        };
        for channel in 0..3 {
            group.0[channel] += color[channel];
        }
        group.1 += 1.0;
    }
    let average = |(sum, count): ([f32; 3], f32), fallback: Rgb| {
        if count == 0.0 {
            fallback
        } else {
            sum.map(|channel| channel / count)
        }
    };
    let fg = average(fg, fg_seed);
    (mask, fg, average(bg, fg))
}

fn paint_pixels(
    frame: &mut FrameData,
    base: Rgb,
    opacity: f32,
    pixel: impl Fn(usize, usize) -> Option<Rgb>,
) {
    let strength = opacity * READABLE_STRENGTH;
    for (col, row, cell) in backdrop_cells(frame) {
        let (symbol, fg, bg) = match (pixel(col, row * 2), pixel(col, row * 2 + 1)) {
            (Some(top), Some(bottom)) => (UPPER_HALF, top, Some(bottom)),
            (Some(top), None) => (UPPER_HALF, top, None),
            (None, Some(bottom)) => (LOWER_HALF, bottom, None),
            (None, None) => continue,
        };
        cell.symbol.clear();
        cell.symbol.push_str(symbol);
        cell.fg = pack(mix(base, fg, strength));
        if let Some(bg) = bg {
            cell.bg = pack(mix(base, bg, strength));
        }
    }
}

fn mix(a: Rgb, b: Rgb, t: f32) -> Rgb {
    let t = t.clamp(0.0, 1.0);
    [
        a[0] + (b[0] - a[0]) * t,
        a[1] + (b[1] - a[1]) * t,
        a[2] + (b[2] - a[2]) * t,
    ]
}

fn pack(color: Rgb) -> u32 {
    let channel = |value: f32| value.round().clamp(0.0, 255.0) as u32;
    RGB_TAG | (channel(color[0]) << 16) | (channel(color[1]) << 8) | channel(color[2])
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::protocol::CellData;

    fn cell(symbol: &str, bg: u32) -> CellData {
        CellData {
            symbol: symbol.to_owned(),
            fg: RESET,
            bg,
            modifier: 0,
            skip: false,
            hyperlink: None,
        }
    }

    #[test]
    fn paints_only_transparent_cells() {
        let mut frame = FrameData {
            cells: vec![
                cell(" ", RESET),
                cell("a", RESET),
                cell(" ", RGB_TAG | 0x123456),
            ],
            width: 3,
            height: 1,
            cursor: None,
            hyperlinks: Vec::new(),
            graphics: Vec::new(),
        };
        let config = BackdropConfig {
            name: "red".to_owned(),
            source: Some(Arc::new(BackdropImage::solid([255, 0, 0, 255]))),
            opacity: 0.5,
            fps: 8,
            high_detail: false,
        };
        paint(
            &mut frame,
            &config,
            ratatui::style::Color::Reset,
            std::time::Duration::from_secs(1),
            &mut BackdropCache::default(),
        );
        assert_eq!(frame.cells[0].symbol, UPPER_HALF);
        assert_eq!(frame.cells[0].bg >> 24, 2);
        assert_eq!(frame.cells[1].symbol, "a");
        assert_eq!(frame.cells[1].bg, RESET);
        assert_eq!(frame.cells[2].symbol, " ");
        assert_eq!(frame.cells[2].bg, RGB_TAG | 0x123456);
    }

    #[test]
    fn high_detail_draws_two_by_two_pixels_per_cell() {
        // Left half red, right half blue: the blank cell becomes a left half
        // block in red on blue, and the text cell below is untouched.
        let red = [255, 0, 0, 255];
        let blue = [0, 0, 255, 255];
        let image = BackdropImage::still(2, 2, vec![red, blue, red, blue]);
        let mut frame = FrameData {
            cells: vec![cell(" ", RESET), cell("a", RESET)],
            width: 1,
            height: 2,
            cursor: None,
            hyperlinks: Vec::new(),
            graphics: Vec::new(),
        };
        let config = BackdropConfig {
            name: "split".to_owned(),
            source: Some(Arc::new(image)),
            opacity: 1.0,
            fps: 0,
            high_detail: true,
        };
        paint(
            &mut frame,
            &config,
            ratatui::style::Color::Rgb(0, 0, 0),
            std::time::Duration::ZERO,
            &mut BackdropCache::default(),
        );
        assert_eq!(frame.cells[0].symbol, "\u{258C}");
        assert_ne!(frame.cells[0].fg, frame.cells[0].bg);
        assert_eq!(frame.cells[1].symbol, "a");
        assert_eq!(frame.cells[1].bg, RESET);
    }

    #[test]
    fn split_two_groups_the_most_different_colours() {
        let dark = [0.0, 0.0, 0.0];
        let light = [200.0, 200.0, 200.0];
        let (mask, fg, bg) = split_two(&[dark, light, light, dark]);
        assert_eq!(mask, 0b1001);
        assert_eq!((fg, bg), (dark, light));
        let (mask, _, _) = split_two(&[light; 4]);
        assert_eq!(mask, 15);
    }

    fn temp_config_dir(tag: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("herdr-backdrop-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join(BACKDROP_DIR)).unwrap();
        dir
    }

    #[test]
    fn choices_list_off_then_images_by_name() {
        let dir = temp_config_dir("choices");
        for file in ["Zeta.gif", "alpha.png", "alpha.gif", "notes.txt", "off.gif"] {
            std::fs::write(dir.join(BACKDROP_DIR).join(file), b"").unwrap();
        }
        std::fs::create_dir(dir.join(BACKDROP_DIR).join("folder.gif")).unwrap();
        let found = choices(Some(&dir));
        let _ = std::fs::remove_dir_all(&dir);
        assert_eq!(found, ["off", "alpha", "Zeta"]);
    }

    #[test]
    fn bare_names_resolve_in_the_backdrops_folder() {
        let dir = temp_config_dir("resolve");
        std::fs::write(dir.join(BACKDROP_DIR).join("city.png"), b"").unwrap();
        let bare = resolve_path("city", Some(&dir));
        let missing = resolve_path("nowhere", Some(&dir));
        let relative = resolve_path("art/city.gif", Some(&dir));
        let _ = std::fs::remove_dir_all(&dir);
        assert_eq!(bare.unwrap(), dir.join(BACKDROP_DIR).join("city.png"));
        assert!(missing
            .unwrap_err()
            .contains("no backdrop named \"nowhere\""));
        assert_eq!(relative.unwrap(), dir.join("art/city.gif"));
    }

    #[test]
    fn unknown_backdrop_turns_off_with_a_diagnostic() {
        let theme = crate::config::ThemeConfig {
            backdrop: Some("missing-scene".into()),
            backdrop_opacity: Some(250),
            backdrop_fps: Some(99),
            ..Default::default()
        };
        let dir = temp_config_dir("unknown");
        let (config, diagnostic) = BackdropConfig::from_theme(&theme, Some(&dir), None);
        let _ = std::fs::remove_dir_all(&dir);
        assert!(config.source.is_none());
        assert_eq!(config.name, "missing-scene");
        assert_eq!(config.opacity, 1.0);
        assert_eq!(config.fps, MAX_FPS);
        assert!(diagnostic
            .unwrap()
            .starts_with("theme.backdrop: no backdrop named"));
        assert!(config.frame_interval().is_none());
    }

    #[test]
    fn unset_backdrop_is_off_without_a_diagnostic() {
        let (config, diagnostic) =
            BackdropConfig::from_theme(&crate::config::ThemeConfig::default(), None, None);
        assert_eq!(config.name, OFF);
        assert!(config.source.is_none());
        assert!(diagnostic.is_none());
    }
}
