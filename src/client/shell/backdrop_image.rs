//! Image sources for the shell backdrop: animated GIF or still PNG files.
//!
//! Files are decoded once when the config is loaded. Every composited frame is
//! shrunk to at most `MAX_SIDE` pixels on its long side right away, so a large
//! GIF never stays resident at full resolution. Frames are fitted to the
//! terminal lazily and cached per size by [`ScaledFrames`].

use std::io::Cursor;
use std::num::NonZeroU64;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::SystemTime;

/// Longest side kept in memory; a phone terminal shows ~60-200 pixels.
const MAX_SIDE: usize = 320;
/// Frames kept after shrinking, in pixels across all frames (64 MiB of RGBA).
/// Longer animations are cut off at this point and loop early.
const MAX_STORED_PIXELS: usize = 16 * 1024 * 1024;
const MAX_FILE_BYTES: u64 = 32 * 1024 * 1024;
const DECODE_MEMORY_LIMIT: u64 = 96 * 1024 * 1024;
const MAX_CANVAS_PIXELS: usize = 4096 * 4096;
const DEFAULT_DELAY_MS: u32 = 100;
/// Fitted frames kept for one terminal size (32 MiB of RGBA). A longer or
/// larger animation keeps only the frame on screen and refits each new one.
const MAX_SCALED_PIXELS: usize = 8 * 1024 * 1024;

pub(crate) type Rgba = [u8; 4];

pub(crate) struct BackdropImage {
    pub path: PathBuf,
    pub modified: Option<SystemTime>,
    pub width: usize,
    pub height: usize,
    frames: Vec<Vec<Rgba>>,
    /// Cumulative end time of each frame in milliseconds.
    ends_ms: Vec<u64>,
    min_delay_ms: u32,
}

impl std::fmt::Debug for BackdropImage {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("BackdropImage")
            .field("path", &self.path)
            .field("width", &self.width)
            .field("height", &self.height)
            .field("frames", &self.frames.len())
            .finish()
    }
}

impl BackdropImage {
    pub(crate) fn load(path: &Path) -> Result<Self, String> {
        let metadata =
            std::fs::metadata(path).map_err(|err| format!("{}: {err}", path.display()))?;
        if metadata.len() > MAX_FILE_BYTES {
            return Err(format!(
                "{}: larger than {} MiB",
                path.display(),
                MAX_FILE_BYTES / 1024 / 1024
            ));
        }
        let bytes = std::fs::read(path).map_err(|err| format!("{}: {err}", path.display()))?;
        let decoded = if bytes.starts_with(b"GIF8") {
            decode_gif(&bytes)
        } else if bytes.starts_with(b"\x89PNG\r\n\x1a\n") {
            decode_png(&bytes)
        } else {
            Err("not a GIF or PNG file".to_owned())
        }
        .map_err(|err| format!("{}: {err}", path.display()))?;
        let Decoded {
            width,
            height,
            frames,
        } = decoded;
        if frames.is_empty() {
            return Err(format!("{}: no frames", path.display()));
        }
        let mut ends_ms = Vec::with_capacity(frames.len());
        let mut total = 0_u64;
        let mut min_delay_ms = u32::MAX;
        let mut pixels = Vec::with_capacity(frames.len());
        for (frame, delay) in frames {
            total += u64::from(delay);
            ends_ms.push(total);
            min_delay_ms = min_delay_ms.min(delay);
            pixels.push(frame);
        }
        Ok(Self {
            path: path.to_owned(),
            modified: metadata.modified().ok(),
            width,
            height,
            frames: pixels,
            ends_ms,
            min_delay_ms,
        })
    }

    pub(crate) fn is_animated(&self) -> bool {
        self.frames.len() > 1
    }

    pub(crate) fn min_delay_ms(&self) -> u32 {
        self.min_delay_ms
    }

    pub(crate) fn frame_count(&self) -> usize {
        self.frames.len()
    }

    pub(crate) fn frame_at(&self, elapsed_ms: u64) -> usize {
        let Some(&total) = self.ends_ms.last() else {
            return 0;
        };
        if total == 0 {
            return 0;
        }
        let t = elapsed_ms % total;
        self.ends_ms.partition_point(|&end| end <= t)
    }
}

/// Frames fitted to one terminal size, filled in as they are first shown.
#[derive(Default)]
pub(crate) struct ScaledFrames {
    key: Option<(usize, usize, usize)>,
    frames: Vec<Option<Vec<Rgba>>>,
}

impl ScaledFrames {
    pub(crate) fn frame(
        &mut self,
        image: &Arc<BackdropImage>,
        index: usize,
        width: usize,
        height: usize,
    ) -> &[Rgba] {
        let key = (Arc::as_ptr(image) as usize, width, height);
        if self.key != Some(key) {
            self.key = Some(key);
            self.frames = vec![None; image.frame_count()];
        }
        let index = index.min(image.frame_count().saturating_sub(1));
        if width * height * image.frame_count() > MAX_SCALED_PIXELS {
            for (other, slot) in self.frames.iter_mut().enumerate() {
                if other != index {
                    *slot = None;
                }
            }
        }
        let slot = &mut self.frames[index];
        slot.get_or_insert_with(|| {
            let source = &image.frames[index];
            let (sw, sh) = (image.width as f32, image.height as f32);
            // Cover: fill the whole terminal and crop the overflow, centred.
            let scale = (width as f32 / sw).max(height as f32 / sh);
            let crop_w = width as f32 / scale;
            let crop_h = height as f32 / scale;
            let crop = Crop {
                x: (sw - crop_w) / 2.0,
                y: (sh - crop_h) / 2.0,
                w: crop_w,
                h: crop_h,
            };
            resample(source, image.width, image.height, crop, width, height)
        })
    }
}

struct Decoded {
    width: usize,
    height: usize,
    frames: Vec<(Vec<Rgba>, u32)>,
}

fn decode_gif(bytes: &[u8]) -> Result<Decoded, String> {
    let mut options = gif::DecodeOptions::new();
    options.set_color_output(gif::ColorOutput::RGBA);
    if let Some(limit) = NonZeroU64::new(DECODE_MEMORY_LIMIT) {
        options.set_memory_limit(gif::MemoryLimit::Bytes(limit));
    }
    let mut decoder = options
        .read_info(Cursor::new(bytes))
        .map_err(|err| err.to_string())?;
    let width = usize::from(decoder.width());
    let height = usize::from(decoder.height());
    check_canvas(width, height)?;
    let mut canvas = vec![[0_u8; 4]; width * height];
    let mut frames = Vec::new();
    let mut shrunk_size = (width, height);
    let mut stored = 0_usize;
    while let Some(frame) = decoder.read_next_frame().map_err(|err| err.to_string())? {
        let left = usize::from(frame.left);
        let top = usize::from(frame.top);
        let frame_w = usize::from(frame.width);
        let frame_h = usize::from(frame.height);
        let previous = (frame.dispose == gif::DisposalMethod::Previous).then(|| canvas.clone());
        for y in 0..frame_h {
            let cy = top + y;
            if cy >= height {
                break;
            }
            for x in 0..frame_w {
                let cx = left + x;
                if cx >= width {
                    break;
                }
                let i = (y * frame_w + x) * 4;
                let Some(px) = frame.buffer.get(i..i + 4) else {
                    break;
                };
                if px[3] != 0 {
                    canvas[cy * width + cx] = [px[0], px[1], px[2], px[3]];
                }
            }
        }
        let delay = match u32::from(frame.delay) * 10 {
            0..=10 => DEFAULT_DELAY_MS,
            ms => ms,
        };
        let (shrunk, w, h) = shrink(&canvas, width, height);
        stored += shrunk.len();
        if stored > MAX_STORED_PIXELS && !frames.is_empty() {
            break;
        }
        shrunk_size = (w, h);
        frames.push((shrunk, delay));
        match frame.dispose {
            gif::DisposalMethod::Background => {
                for y in top..(top + frame_h).min(height) {
                    for x in left..(left + frame_w).min(width) {
                        canvas[y * width + x] = [0; 4];
                    }
                }
            }
            gif::DisposalMethod::Previous => {
                if let Some(previous) = previous {
                    canvas = previous;
                }
            }
            _ => {}
        }
    }
    Ok(Decoded {
        width: shrunk_size.0,
        height: shrunk_size.1,
        frames,
    })
}

fn decode_png(bytes: &[u8]) -> Result<Decoded, String> {
    let mut decoder = png::Decoder::new_with_limits(
        Cursor::new(bytes),
        png::Limits {
            bytes: DECODE_MEMORY_LIMIT as usize,
        },
    );
    decoder.set_transformations(png::Transformations::EXPAND | png::Transformations::STRIP_16);
    decoder.set_ignore_text_chunk(true);
    let mut reader = decoder.read_info().map_err(|err| err.to_string())?;
    let width = reader.info().width as usize;
    let height = reader.info().height as usize;
    check_canvas(width, height)?;
    let (color, _) = reader.output_color_type();
    let mut buffer = vec![0_u8; reader.output_buffer_size()];
    let info = reader
        .next_frame(&mut buffer)
        .map_err(|err| err.to_string())?;
    buffer.truncate(info.buffer_size());
    let channels = match color {
        png::ColorType::Grayscale => 1,
        png::ColorType::GrayscaleAlpha => 2,
        png::ColorType::Rgb => 3,
        png::ColorType::Rgba => 4,
        png::ColorType::Indexed => return Err("unexpanded indexed PNG".to_owned()),
    };
    let canvas: Vec<Rgba> = buffer
        .chunks_exact(channels)
        .map(|px| match channels {
            1 => [px[0], px[0], px[0], 255],
            2 => [px[0], px[0], px[0], px[1]],
            3 => [px[0], px[1], px[2], 255],
            _ => [px[0], px[1], px[2], px[3]],
        })
        .collect();
    if canvas.len() != width * height {
        return Err("truncated PNG data".to_owned());
    }
    let (shrunk, w, h) = shrink(&canvas, width, height);
    Ok(Decoded {
        width: w,
        height: h,
        frames: vec![(shrunk, DEFAULT_DELAY_MS)],
    })
}

fn check_canvas(width: usize, height: usize) -> Result<(), String> {
    if width == 0 || height == 0 || width * height > MAX_CANVAS_PIXELS {
        return Err(format!("unsupported image size {width}x{height}"));
    }
    Ok(())
}

fn shrink(canvas: &[Rgba], width: usize, height: usize) -> (Vec<Rgba>, usize, usize) {
    let long = width.max(height);
    if long <= MAX_SIDE {
        return (canvas.to_vec(), width, height);
    }
    let w = (width * MAX_SIDE / long).max(1);
    let h = (height * MAX_SIDE / long).max(1);
    let crop = Crop {
        x: 0.0,
        y: 0.0,
        w: width as f32,
        h: height as f32,
    };
    (resample(canvas, width, height, crop, w, h), w, h)
}

#[derive(Clone, Copy)]
struct Crop {
    x: f32,
    y: f32,
    w: f32,
    h: f32,
}

/// Area-average `crop` of the source into a `width` x `height` image, using
/// premultiplied alpha so transparent pixels do not darken their neighbours.
/// When upscaling this degrades to nearest-neighbour, which keeps pixel art crisp.
fn resample(
    source: &[Rgba],
    source_w: usize,
    source_h: usize,
    crop: Crop,
    width: usize,
    height: usize,
) -> Vec<Rgba> {
    let mut out = Vec::with_capacity(width * height);
    let span = |start: f32, size: f32, index: usize, count: usize, limit: usize| {
        let a = start + size * index as f32 / count as f32;
        let b = start + size * (index + 1) as f32 / count as f32;
        let lo = (a.floor().max(0.0) as usize).min(limit - 1);
        let hi = (b.ceil() as usize).clamp(lo + 1, limit);
        (lo, hi)
    };
    for y in 0..height {
        let (y0, y1) = span(crop.y, crop.h, y, height, source_h);
        for x in 0..width {
            let (x0, x1) = span(crop.x, crop.w, x, width, source_w);
            let (mut r, mut g, mut b, mut a, mut n) = (0_u32, 0_u32, 0_u32, 0_u32, 0_u32);
            for sy in y0..y1 {
                for px in &source[sy * source_w + x0..sy * source_w + x1] {
                    let alpha = u32::from(px[3]);
                    r += u32::from(px[0]) * alpha;
                    g += u32::from(px[1]) * alpha;
                    b += u32::from(px[2]) * alpha;
                    a += alpha;
                    n += 1;
                }
            }
            out.push(if a == 0 {
                [0; 4]
            } else {
                [
                    (r / a) as u8,
                    (g / a) as u8,
                    (b / a) as u8,
                    (a / n.max(1)) as u8,
                ]
            });
        }
    }
    out
}

#[cfg(test)]
impl BackdropImage {
    /// A one-pixel still image, for tests that only need some colour.
    pub(crate) fn solid(color: Rgba) -> Self {
        Self::still(1, 1, vec![color])
    }

    /// A still image from row-major pixels.
    pub(crate) fn still(width: usize, height: usize, pixels: Vec<Rgba>) -> Self {
        Self {
            path: PathBuf::new(),
            modified: None,
            width,
            height,
            frames: vec![pixels],
            ends_ms: vec![0],
            min_delay_ms: 0,
        }
    }

    /// A one-pixel animation that alternates two colours every 100 ms.
    pub(crate) fn blinking(first: Rgba, second: Rgba) -> Self {
        Self {
            frames: vec![vec![first], vec![second]],
            ends_ms: vec![100, 200],
            min_delay_ms: 100,
            ..Self::still(1, 1, vec![first])
        }
    }
}

/// Writes a small two-frame animated GIF, for tests that load files.
#[cfg(test)]
pub(crate) fn write_test_gif(path: &Path) {
    let mut bytes = Vec::new();
    {
        let palette = [255, 0, 0, 0, 0, 255];
        let mut encoder = gif::Encoder::new(&mut bytes, 2, 2, &palette).unwrap();
        for index in [0u8, 1] {
            let mut frame = gif::Frame::default();
            frame.width = 2;
            frame.height = 2;
            frame.delay = 10;
            frame.buffer = std::borrow::Cow::Owned(vec![index; 4]);
            encoder.write_frame(&frame).unwrap();
        }
    }
    std::fs::write(path, bytes).unwrap();
}

#[cfg(test)]
mod tests {
    use super::*;

    fn image(frames: Vec<(Vec<Rgba>, u32)>, width: usize, height: usize) -> BackdropImage {
        let mut ends_ms = Vec::new();
        let mut total = 0;
        for (_, delay) in &frames {
            total += u64::from(*delay);
            ends_ms.push(total);
        }
        BackdropImage {
            path: PathBuf::new(),
            modified: None,
            width,
            height,
            min_delay_ms: frames.iter().map(|(_, d)| *d).min().unwrap_or(0),
            frames: frames.into_iter().map(|(f, _)| f).collect(),
            ends_ms,
        }
    }

    #[test]
    fn frame_at_follows_cumulative_delays_and_loops() {
        let img = image(
            vec![(vec![[0; 4]], 100), (vec![[0; 4]], 50), (vec![[0; 4]], 100)],
            1,
            1,
        );
        assert_eq!(img.frame_at(0), 0);
        assert_eq!(img.frame_at(99), 0);
        assert_eq!(img.frame_at(100), 1);
        assert_eq!(img.frame_at(149), 1);
        assert_eq!(img.frame_at(150), 2);
        assert_eq!(img.frame_at(250), 0);
    }

    #[test]
    fn resample_averages_and_keeps_transparency() {
        let red = [255, 0, 0, 255];
        let clear = [0, 0, 0, 0];
        let source = vec![red, clear, clear, clear];
        let crop = Crop {
            x: 0.0,
            y: 0.0,
            w: 2.0,
            h: 2.0,
        };
        let out = resample(&source, 2, 2, crop, 1, 1);
        // Colour stays pure red (premultiplied); coverage drops to a quarter.
        assert_eq!(out, vec![[255, 0, 0, 63]]);
        let up = resample(&source, 2, 2, crop, 4, 4);
        assert_eq!(up[0], red);
        assert_eq!(up[3], clear);
    }

    #[test]
    fn decodes_gif_with_partial_frames_onto_a_canvas() {
        // 2x1 GIF: frame 1 fills both pixels, frame 2 only repaints the right one.
        let mut bytes = Vec::new();
        {
            let palette = [255, 0, 0, 0, 0, 255];
            let mut encoder = gif::Encoder::new(&mut bytes, 2, 1, &palette).unwrap();
            let mut first = gif::Frame::default();
            first.width = 2;
            first.height = 1;
            first.buffer = std::borrow::Cow::Owned(vec![0, 0]);
            encoder.write_frame(&first).unwrap();
            let mut second = gif::Frame::default();
            second.left = 1;
            second.width = 1;
            second.height = 1;
            second.buffer = std::borrow::Cow::Owned(vec![1]);
            encoder.write_frame(&second).unwrap();
        }
        let decoded = decode_gif(&bytes).unwrap();
        assert_eq!(decoded.frames.len(), 2);
        assert_eq!(
            decoded.frames[0].0,
            vec![[255, 0, 0, 255], [255, 0, 0, 255]]
        );
        assert_eq!(
            decoded.frames[1].0,
            vec![[255, 0, 0, 255], [0, 0, 255, 255]]
        );
    }
}
