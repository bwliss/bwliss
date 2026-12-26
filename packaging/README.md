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

The [Release workflow](../.github/workflows/release.yml) uses `VERSION` and `docs/releases/<version>.md`. The [Publish repositories workflow](../.github/workflows/repositories.yml) signs the native repositories, uploads the Nix cache and AppImages, and updates the setup download pointer after the uploads finish.

For the public package host, the workflow uses `R2_ACCOUNT_ID` as a repository variable and `R2_ACCESS_KEY_ID`, `R2_SECRET_ACCESS_KEY`, `REPOSITORY_GPG_KEY`, and `NIX_CACHE_KEY` as secrets. Scope R2 credentials to the `bwliss-distribution` bucket. Store an ASCII-armoured GPG signing key and a Nix cache signing key named `bwliss.buwryy.net-1`. Deploy the bucket binding with `wrangler deploy --config packaging/cloudflare/wrangler.toml --env live` after creating the bucket.

On NixOS, import the package flake’s `nixosModules.default` and set `programs.bwliss.enable = true` to register the login session and fonts. Use a complete source archive that includes the component repos.

## Licenses

The package installs component licenses and the bundled font notices under `share/licenses/bwliss`. The component repositories carry the full license terms.
