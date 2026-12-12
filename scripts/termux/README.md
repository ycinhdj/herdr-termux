# herdr on Termux (Android, aarch64)

Unofficial port of [herdrdev/herdr](https://github.com/herdrdev/herdr). It is not supported upstream, so please don't report port issues there.

## Install a release

```bash
curl -fsSL https://raw.githubusercontent.com/ycinhdj/herdr-termux/termux/scripts/termux/install.sh | sh
```

Release binaries are cross-built by [`termux.yml`](../../.github/workflows/termux.yml) with the Android NDK (API 29, aarch64). CI checks that they link only bionic system libraries and publishes a `.sha256` alongside each one; `install.sh` verifies it. `herdr update` is disabled on Android; reinstall from Releases instead.

## Build on the device

```bash
pkg install rust curl python patch clang
scripts/termux/build.sh --install     # -> $PREFIX/bin/herdr
```

First run: about 10–15 min on a recent phone. Later runs are incremental.

## What the port changes

| Change | Why |
|---|---|
| `crates/ghostty-vt/build.rs`: map `*-linux-android` → Zig target | upstream panics on any target not in its table |
| `target_os = "linux"` → `any(linux, android)` across `src/` | Rust treats Android as its own OS; without this herdr falls back to `platform/fallback.rs`, which stubs out `/proc` foreground-process, cwd, and session detection (that is, agent detection) |
| `platform/linux.rs`: logind shutdown hook stays `linux`-only | Android has no system D-Bus; `platform/mod.rs`'s no-op is used instead |
| `update.rs`: Android reports OS `android` | stops `herdr update` from replacing this build with the glibc `linux-aarch64` release |
| `platform/linux.rs`: ppid-scan fallback for child processes | Android kernels lack `CONFIG_PROC_CHILDREN` (no `/proc/<pid>/task/<tid>/children`), so agents behind wrappers were invisible |
| `platform/unix_common.rs`: SSH control sockets in `$HOME/.h` | no root-owned sticky `/tmp` on Android, and Termux paths overflow the 103-byte socket path budget |

## Known test noise on Android

Around 40 upstream tests fail on-device for environmental reasons, not behaviour: they hardcode `/tmp` or `/var/tmp` (absent on Android), use `exec -a codex sleep` (Termux's multicall coreutils rejects an unknown `argv[0]`), or are timing-sensitive under full parallel load.

## Toolchain workarounds (build.sh)

- **Zig 0.16.0**: herdr requires it exactly. Termux ships 0.17.x, and its `zig build` crashes (SIGILL) even on an empty `build.zig`. The script fetches the official static tarball and checks its sha256 against ziglang.org's `index.json`.
- **`zig-0.16.0-android-no-tmpfile.patch`**: Zig's build runner writes cache files with an `O_TMPFILE` fd plus `linkat()`. Android's SELinux denies hard links from app data (`AccessDenied`), so on Android it uses the named-temp + `renameat2(RENAME_NOREPLACE)` path instead.
- **`ndk-shim.sh`**: libghostty-vt's `pkg/android-ndk` wants an NDK layout. This builds one out of symlinks into Termux's own sysroot (`ndk-sysroot`, `libc++`, `/system/lib64` link-time libs). No 1.5 GB NDK download is needed.
- **Dependency prefetch**: static Zig cannot resolve DNS on Android (it reads `/etc/resolv.conf`, which doesn't exist). The script downloads each package URL with curl and imports it with `zig fetch`.

## Branches, CI, and upstream sync

- `termux` (the default branch) carries the port, based on the upstream release in `UPSTREAM_BASE`. `master` is upstream's master as of the last fork sync, and the port doesn't use it. The repo keeps only these two branches, upstream's `v*` release tags, and this fork's `termux-v*` tags.
- This fork owns `.github/`: its own CI, issue templates and README. Upstream's CI, dependabot and contributor-governance files are removed.
- `termux.yml` runs on every push and PR to `termux`: it checks the cfg gates (`check-cfg.sh`), runs rustfmt, cross-builds, and verifies the binary. Pushing a `termux-vX.Y.Z-N` tag publishes a GitHub Release.
- `termux-sync.yml` runs weekly. When upstream tags a newer stable release, `import-upstream.sh` applies `git diff <old> <new>` onto a `sync/vX.Y.Z` branch as one commit, with a 3-way fallback, and opens a PR into `termux`. Upstream's `.github` is left out because this fork owns it, and that also means GitHub's built-in token can push the result (it may not touch workflow files), so no extra token is needed. If there are real conflicts, the markers are committed and the PR opens as a draft listing the files to resolve.
- To do the same by hand on the phone (it also rebuilds and installs):

```bash
scripts/termux/sync.sh --push
git tag termux-vX.Y.Z-1 && git push origin termux-vX.Y.Z-1
```

`check-cfg.sh` fails if upstream adds a `target_os = "linux"` gate that doesn't also cover Android. Widen it, or add it to `cfg-allowlist.txt` if it really must stay Linux-only.
