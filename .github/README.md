# herdr for Termux

<p align="center">
  <img src="../assets/logo.png" alt="herdr" width="100" />
</p>

<p align="center">
  <a href="https://github.com/ycinhdj/herdr-termux/releases/latest"><img src="https://img.shields.io/github/v/release/ycinhdj/herdr-termux?label=release&labelColor=333333&color=666666" alt="latest release" /></a>
  <a href="https://github.com/ycinhdj/herdr-termux/actions/workflows/termux.yml"><img src="https://img.shields.io/github/actions/workflow/status/ycinhdj/herdr-termux/termux.yml?branch=termux&label=build&labelColor=333333" alt="build status" /></a>
  <a href="https://github.com/herdrdev/herdr"><img src="https://img.shields.io/badge/upstream-herdrdev%2Fherdr-666666?labelColor=333333" alt="upstream" /></a>
  <a href="../LICENSE"><img src="https://img.shields.io/badge/license-Apache--2.0-666666?labelColor=333333" alt="Apache 2.0 license" /></a>
</p>

[herdr](https://github.com/herdrdev/herdr), the terminal runtime your coding agents live on, running natively on Android in [Termux](https://termux.dev). No proot, no glibc shim: it's a real bionic binary with herdr's full `/proc`-based agent detection, built for every architecture Termux supports.

> Unofficial port, not affiliated with or supported by herdr upstream. Please report problems here, not upstream.

## install

```bash
curl -fsSL https://raw.githubusercontent.com/ycinhdj/herdr-termux/termux/scripts/termux/install.sh | sh
```

The installer checks it's running in Termux, picks the build for your device's architecture, downloads the latest stable [release](https://github.com/ycinhdj/herdr-termux/releases), verifies its SHA-256, and installs it as a regular dpkg package (`herdr` in `pkg list-installed`, binary at `$PREFIX/bin/herdr`). Re-run it to update. Pin a version with `HERDR_TERMUX_VERSION=termux-v0.9.5-1`. Prefer doing it by hand? Each [release](https://github.com/ycinhdj/herdr-termux/releases) has a `.deb` per architecture (`apt install ./herdr_<version>_<arch>.deb`), a `.tar.xz` with the bare binary, and a `SHA256SUMS`.

Want upstream's newest work before it's released? The preview channel tracks upstream's preview builds and is published as pre-releases:

```bash
curl -fsSL https://raw.githubusercontent.com/ycinhdj/herdr-termux/termux/scripts/termux/install.sh | HERDR_TERMUX_CHANNEL=preview sh
```

Then start it where the work lives:

```bash
herdr
```

Everything else works as upstream documents: [quick start](https://herdr.dev/docs/quick-start/) · [concepts](https://herdr.dev/docs/concepts/) · [supported agents](https://herdr.dev/docs/agents/) · [keyboard](https://herdr.dev/docs/keyboard/) · [configuration](https://herdr.dev/docs/configuration/) · [socket api](https://herdr.dev/docs/socket-api/)

## what's different on Termux

- **Updating:** `herdr update` is disabled on Android, because the upstream release is a glibc binary that can't run here. Re-run the install command instead.
- **Remote machines:** the phone can attach to herdr on your other machines over SSH: `herdr --remote user@host`, or save one with `herdr machine add user@host` so it shows in the sidebar next to Local. Needs `pkg install openssh`. When the remote has no matching herdr yet, herdr offers to install upstream's release for that host (Linux, macOS or Windows). It never copies the phone's own Android build, which can't run there. SSH control sockets live in `~/.h`, because Android has no shared `/tmp` and Termux paths are too long for socket names.
- **Host shutdown and sleep hooks:** upstream listens to logind (D-Bus) to save session state before the machine shuts down or sleeps. Android has no D-Bus, so those hooks are left out; everything else about session state is unchanged.
- **Requirements:** Android 10+ (API 29) on any Termux architecture: `aarch64` (nearly every phone), `arm` (older 32-bit phones), `x86_64` and `i686` (Chromebooks, emulators). Only `aarch64` is tested on real hardware; the others are built and link-checked by CI.

## how it's built

Release binaries are cross-built by GitHub Actions with the Android NDK ([`termux.yml`](workflows/termux.yml)) and checked to link only bionic system libraries. You can also build on the phone itself with [`scripts/termux/build.sh`](../scripts/termux/build.sh). [`scripts/termux/README.md`](../scripts/termux/README.md) explains every patch and toolchain workaround (Zig 0.16 on Android, SELinux, the missing `/proc` children file, and so on).

`termux` (stable) follows upstream releases and `termux-preview` follows upstream previews, both by real merges, so the history is upstream's plus the port. A daily workflow merges new upstream builds: both channels publish automatically once they build green. Found a Termux-specific bug? [Open an issue](https://github.com/ycinhdj/herdr-termux/issues/new/choose).

## uninstall

```bash
pkg uninstall herdr            # the package
rm -rf ~/.config/herdr ~/.h    # config, sessions, ssh control sockets
```
