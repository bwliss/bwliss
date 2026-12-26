<p align="center"><img src="https://git.buwryy.net/bwliss/Bwliss-Shell/raw/branch/main/assets/branding/bwliss-icon.svg" width="128" alt=""></p>
<h1 align="center">Bwliss</h1>
<p align="center">A Wayland desktop built around KitWM.</p>

<p align="center">
  <a href="https://github.com/bwliss/bwliss/blob/main/VERSION">
    <picture>
      <source media="(prefers-color-scheme: dark)" srcset="https://shieldcn.dev/badge/version-v0.1.0.svg?variant=secondary&size=sm&mode=dark&logo=git">
      <img alt="Version" src="https://shieldcn.dev/badge/version-v0.1.0.svg?variant=secondary&size=sm&mode=light&logo=git">
    </picture>
  </a>
  <a href="https://github.com/bwliss/bwliss/actions/workflows/ci.yml">
    <picture>
      <source media="(prefers-color-scheme: dark)" srcset="https://shieldcn.dev/badge/CI-GitHub%20Actions.svg?variant=secondary&size=sm&mode=dark&logo=githubactions">
      <img alt="CI" src="https://shieldcn.dev/badge/CI-GitHub%20Actions.svg?variant=secondary&size=sm&mode=light&logo=githubactions">
    </picture>
  </a>
  <a href="#licenses">
    <picture>
      <source media="(prefers-color-scheme: dark)" srcset="https://shieldcn.dev/badge/license-Multiple.svg?variant=secondary&size=sm&mode=dark&logo=lu:scale">
      <img alt="License" src="https://shieldcn.dev/badge/license-Multiple.svg?variant=secondary&size=sm&mode=light&logo=lu:scale">
    </picture>
  </a>
</p>

## Install

```bash
curl -fsSL https://bwliss.buwryy.net/setup | bash
```

Run it from an X11 or Wayland desktop. Setup installs Bwliss and KitWM through your package manager. Sign out, pick **Bwliss (KitWM)** at the login screen, and finish setup on your first run.

Packages are built for x86_64 and AArch64 on Arch Linux, Arch Linux ARM, Fedora, openSUSE Tumbleweed, Debian 13, and Ubuntu 26.04. The Nix binary cache installs into the system profile. On NixOS, use the flake module to add the session to your display manager.

Bwliss needs hardware Vulkan. The desktop uses Allo Variable for the interface, Figtree for documents, and Google Sans Code for monospace text.

## Build

```bash
bash packaging/scripts/checkout-workspace.sh --source github
make check
make install
```

Use Rust 1.100 or later. See [packaging](packaging/README.md) for system dependencies, staging an install, and cutting a release.

## Licenses

Bwliss ships components under MPL-2.0, GPL-3.0-or-later, Apache-2.0, MIT, and BSD-3-Clause. The [package notes](packaging/README.md) link to the component licenses.

for inquiries, contact hello@buwryy.net

<p align="center">made with ♡ by <a href="https://github.com/buwryme">buwryme</a></p>
