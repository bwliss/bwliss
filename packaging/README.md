# packaging

Distro packaging and release automation for the full Bwliss + KitWM stack.

## source tarball

`packaging/scripts/make-source-tarball.sh VERSION [OUTDIR]` bundles the umbrella
workspace, all nine component repositories, and vendored Cargo crates (for the
root workspace, `kit/`, and `kit/preload/kit-gtk-nocsd/`) into a single
offline-buildable `bwliss-VERSION.tar.xz`.

Pass `--no-vendor` to emit a lightweight source archive without Cargo vendor
directories.

## supported distributions

- **Arch Linux** (`packaging/arch/PKGBUILD`): `x86_64` and `aarch64`, built with
  `makepkg` in clean Arch / ArchLinuxARM environments.
- **Fedora & openSUSE Tumbleweed** (`packaging/rpm/bwliss.spec`): `x86_64` and
  `aarch64`, using `pkgconfig(...)` virtual BuildRequires and `%if 0%{?suse_version}`
  conditionals.
- **Debian & Ubuntu** (`packaging/debian/`): `amd64` and `arm64`, built with
  `dpkg-buildpackage` and multiarch `/usr/lib/<multiarch>/bwliss`.
- **Nix / NixOS** (`packaging/nix/flake.nix`, symlinked at `/flake.nix`):
  `x86_64-linux` and `aarch64-linux`, exposing `packages.default`, `devShells.default`,
  `overlays.default`, and `nixosModules.default`.

## release workflow

`.github/workflows/release.yml` follows the VKIntox release layout:

1. Validate the commit SHA, `VERSION`, and `docs/releases/<version>.md`.
2. Build one shared vendored `bwliss-<version>.tar.xz` tarball.
3. Build Arch (`x86_64`, native `aarch64`), Fedora & openSUSE RPMs (`x86_64`,
   `aarch64`), Debian/Ubuntu `.deb` (`amd64`, native `arm64`), and Nix archives
   (`x86_64`, `aarch64`).
4. Verify every expected asset, publish the GitHub Release, and mirror the
   release and all assets to Forgejo (`git.buwryy.net/bwliss/bwliss`) when
   `FORGEJO_TOKEN` is set.
