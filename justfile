# Unified task runner for Bwliss + KitWM + shared libraries + GTK preload shim.

set shell := ["bash", "-euo", "pipefail", "-c"]

profile := env_var_or_default("PROFILE", "release")
prefix := env_var_or_default("PREFIX", env_var("HOME") + "/.local")

default:
    @just --list

# Build root workspace, kit workspace, GTK preload shim, and pkg-config files
build:
    make PROFILE={{profile}} PREFIX={{prefix}} build

# Build everything with debug profile
build-debug:
    make PROFILE=debug PREFIX={{prefix}} build

# Build shared libraries (atomical, glint, systematics)
libs:
    make PROFILE={{profile}} PREFIX={{prefix}} build-libs

# Build shell apps (glint, configure-system, screenshot, files, shell)
shell:
    make PROFILE={{profile}} PREFIX={{prefix}} build-shell

# Build kit workspace (kitwm, kit-picker, talkit)
kit:
    make PROFILE={{profile}} PREFIX={{prefix}} build-kit

# Build kit-gtk-nocsd LD_PRELOAD shim
preload:
    make PROFILE={{profile}} PREFIX={{prefix}} build-preload

# Type-check all three Cargo trees
check:
    make check

# Run unit and integration tests across all three Cargo trees
test:
    make test

# Run tests for a single root workspace package
test-pkg pkg *args:
    cargo test --manifest-path Cargo.toml -p {{pkg}} {{args}}

# Run tests for a single kit workspace package
test-kit-pkg pkg *args:
    cargo test --manifest-path kit/Cargo.toml -p {{pkg}} {{args}}

# Run clippy across all three Cargo trees
clippy:
    make clippy

# Generate .pc files into target/pkgconfig
pkgconfig:
    make PREFIX={{prefix}} pkgconfig

# Build vendored source tarball into dist/
dist:
    make dist

# Build and install everything into PREFIX
install:
    make PROFILE={{profile}} PREFIX={{prefix}} install

# Install shared libraries, C headers, and pkg-config files
install-libs:
    make PROFILE={{profile}} PREFIX={{prefix}} install-libs

# Install shell apps and shared libraries
install-shell:
    make PROFILE={{profile}} PREFIX={{prefix}} install-shell

# Install kitwm, kit-picker, talkit, and kit-gtk-nocsd.so
install-kit:
    make PROFILE={{profile}} PREFIX={{prefix}} install-kit

# Register bwliss-files as the XDG FileChooser portal backend
install-portal:
    make PROFILE={{profile}} PREFIX={{prefix}} install-portal

# Remove bwliss-files XDG FileChooser portal registration
uninstall-portal:
    make PREFIX={{prefix}} uninstall-portal

# Rebuild and restart bwliss-shell (forwards extra flags to rebuild-and-restart.sh)
restart *args:
    bash scripts/rebuild-and-restart.sh {{args}}

# Show short git status across root and every nested repository
status:
    make status

# Clean build artifacts across all three Cargo trees
clean:
    make clean
