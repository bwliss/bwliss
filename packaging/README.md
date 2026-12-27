# Packaging

The `bwliss` package installs KitWM, Bwliss Shell, Files, Screenshot, Configure System, and the three shared libraries. The Wayland session starts KitWM on DRM and opens Bwliss onboarding on first login.

## Build

Use Rust 1.100 or newer and the development packages for Wayland, wayland-protocols, xkbcommon, PAM, GBM, DRM, libinput, libseat, libudev, SDL3, and Vulkan. See [CI](../.github/workflows/ci.yml) for the Ubuntu dependency names.

```bash
make check
make test
make DESTDIR="$PWD/stage" PREFIX=/usr install
```

`make dist` archives the tracked workspace files and vendors Cargo dependencies. Build in the extracted source tree with `make CARGO_OFFLINE=1`. Each Cargo workspace uses its own lockfile and vendor config.

## Release

GitHub Actions builds native x86_64 and AArch64 packages for Arch, Fedora, openSUSE Tumbleweed, Debian 13, and Ubuntu 26.04. It also builds both Setup AppImages and both Nix cache archives. Fedora packages target the Fedora version selected by the release container.

The [Release workflow](../.github/workflows/release.yml) signs a package repository snapshot and publishes it alongside the installer on GitHub, then mirrors the assets to Forgejo. Setup downloads from GitHub first and falls back to Forgejo. The installed package manager uses the local snapshot; run setup again to refresh it.

The workflow uses `REPOSITORY_GPG_KEY` and `NIX_CACHE_KEY` as secrets. The short setup URL is served by the Cloudflare Worker, which stores no binaries.
