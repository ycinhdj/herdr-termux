# herdr on Termux (Android)

Unofficial port of [herdrdev/herdr](https://github.com/herdrdev/herdr). It is not supported upstream, so please don't report port issues there.

## Install a release

```bash
curl -fsSL https://raw.githubusercontent.com/ycinhdj/herdr-termux/termux/scripts/termux/install.sh | sh
```

Release binaries are cross-built by [`termux.yml`](../../.github/workflows/termux.yml) with the Android NDK (API 29) for all four Termux architectures (`aarch64`, `arm`, `x86_64`, `i686`), named after `dpkg --print-architecture`. CI checks that they link only bionic system libraries, then [`package.sh`](package.sh) packs each one as `herdr_<version>_<arch>.deb` (installs to `$PREFIX/bin/herdr`, owned by dpkg) and `herdr-android-<arch>.tar.xz` (bare binary + LICENSE); one `SHA256SUMS` covers all assets. `install.sh` checks the `.deb` against it and installs it with `dpkg -i`. Package versions are `<version>-<N>` for stable and `<version>+preview.<yyyymmdd>.<sha>-<N>` for preview. `herdr update` is disabled on Android; reinstall from Releases instead.

## Build on the device

```bash
pkg install rust curl python patch clang
scripts/termux/build.sh --install     # -> $PREFIX/bin/herdr
```

First run: about 10–15 min on a recent phone. Later runs are incremental. The on-device toolchain setup (Zig download, NDK shim) is written for `aarch64`; other architectures use the CI builds.

## What the port changes

| Change | Why |
|---|---|
| `crates/ghostty-vt/build.rs`: map `*-linux-android` → Zig target | upstream panics on any target not in its table |
| `target_os = "linux"` → `any(linux, android)` across `src/` | Rust treats Android as its own OS; without this herdr falls back to `platform/fallback.rs`, which stubs out `/proc` foreground-process, cwd, and session detection (that is, agent detection) |
| `crates/ghostty-vt`: 32-bit builds compile the bindings without bindgen's layout checks | the committed bindings are generated on a 64-bit host, so their size/offset checks only hold there; bindgen emits identical declarations for all four Android targets, and `build.rs` refuses bindings with target-sized blobs |
| `vendor/libghostty-vt` `page.zig`: `MetaLayout.alignment` typed `usize` | Zig narrows the comptime `@max` to `u3` on 32-bit x86 (alignment 4), which breaks a comptime assert; also unfixed in Ghostty `main` |
| `platform/linux.rs`: logind shutdown hook stays `linux`-only | Android has no system D-Bus; `platform/mod.rs`'s no-op is used instead |
| `update.rs`: Android reports OS `android` | stops `herdr update` from replacing this build with the glibc `linux-aarch64` release |
| `platform/linux.rs`: ppid-scan fallback for child processes | Android kernels lack `CONFIG_PROC_CHILDREN` (no `/proc/<pid>/task/<tid>/children`), so agents behind wrappers were invisible |
| `remote/attach.rs`: the local platform is `android`, not `linux` | otherwise `herdr --remote` to an `aarch64` Linux host offers to install this bionic binary there (it matched `linux-aarch64`); now such hosts get upstream's release asset |
| `platform/unix_common.rs`: SSH control sockets in `$HOME/.h` | no root-owned sticky `/tmp` on Android, and Termux paths overflow the 103-byte socket path budget |

## Known test noise on Android

Around 40 upstream tests fail on-device for environmental reasons, not behaviour: they hardcode `/tmp` or `/var/tmp` (absent on Android), use `exec -a codex sleep` (Termux's multicall coreutils rejects an unknown `argv[0]`), or are timing-sensitive under full parallel load.

## Toolchain workarounds (build.sh)

- **Zig 0.16.0**: herdr requires it exactly. Termux ships 0.17.x, and its `zig build` crashes (SIGILL) even on an empty `build.zig`. The script fetches the official static tarball and checks its sha256 against ziglang.org's `index.json`.
- **`zig-0.16.0-android-no-tmpfile.patch`**: Zig's build runner writes cache files with an `O_TMPFILE` fd plus `linkat()`. Android's SELinux denies hard links from app data (`AccessDenied`), so on Android it uses the named-temp + `renameat2(RENAME_NOREPLACE)` path instead.
- **`ndk-shim.sh`**: libghostty-vt's `pkg/android-ndk` wants an NDK layout. This builds one out of symlinks into Termux's own sysroot (`ndk-sysroot`, `libc++`, `/system/lib64` link-time libs). No 1.5 GB NDK download is needed.
- **Dependency prefetch**: static Zig cannot resolve DNS on Android (it reads `/etc/resolv.conf`, which doesn't exist). The script downloads each package URL with curl and imports it with `zig fetch`.

## Branches, CI, and upstream sync

| branch | channel | follows | released as |
| --- | --- | --- | --- |
| `termux` (default) | stable | upstream releases `vX.Y.Z` | `termux-vX.Y.Z-N`, latest release |
| `termux-preview` | preview | upstream previews `preview-*`, plus everything on `termux` | `termux-preview-…-N`, pre-release |
| `master` | | upstream `master` as of the last fork sync; unused by the port | |

- Both channel branches take upstream by **real merges** (`merge-upstream.sh`), so upstream's history is kept, GitHub's ahead/behind counts are honest, and `git log --no-merges <upstream tag>..` is exactly the port. Which upstream build a branch is on is derived from history (`upstream-base.sh`); nothing is stored in a file.
- Port fixes land on `termux` and flow into `termux-preview` with the next sync. A fix needed only by newer upstream code (new linux-only gates, say) is committed on `termux-preview` and reaches `termux` when upstream releases it.
- Upstream tags are fetched into `refs/upstream-tags/` (`fetch-upstream.sh`), never pushed here; this repo's tags are only its own releases.
- This fork owns `.github/`: its own CI, issue templates and README. Merges drop upstream's `.github`, which also keeps the merged tree's workflows unchanged, so GitHub's built-in token may push it and no extra token is needed.
- `termux.yml` runs on every push and PR to either branch: `check-cfg.sh`, rustfmt, the cross-build, and the binary check. A push whose upstream base has no release yet publishes `termux-<base>-1`. Re-release port fixes on stable by pushing the next tag, e.g. `termux-v0.9.5-2`.
- `termux-sync.yml` runs daily, once per channel (`termux-channel.yml`): merge onto `sync/<channel>/<label>`, build it, then
  - green: fast-forward the channel branch and publish its release (stable as latest, preview as pre-release), with no review step;
  - conflicts or a red build: a draft PR on the sync branch, with any conflict markers committed there. This is the only case that needs a human.
- To do the same by hand on the phone (it also rebuilds and installs), check out the channel branch and run:

```bash
scripts/termux/sync.sh --push
```

`check-cfg.sh` fails if upstream adds a `target_os = "linux"` gate that doesn't also cover Android. Widen it, or add it to `cfg-allowlist.txt` if it really must stay Linux-only.
