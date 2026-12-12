# herdr on Termux (Android, aarch64)

Unofficial port. Builds a native bionic binary on the device itself.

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

## Updating to a new upstream release

```bash
git fetch upstream --tags
git rebase --onto vX.Y.Z vOLD termux   # re-run the cfg sed if new linux gates appear
grep -rn 'target_os = "linux"' src | grep -v android   # should list only intentional ones
scripts/termux/build.sh --install
```
