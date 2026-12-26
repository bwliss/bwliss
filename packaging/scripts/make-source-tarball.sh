#!/usr/bin/env bash
# Build a self-contained (and optionally Cargo-vendored) source tarball for
# Arch, Fedora, openSUSE, Debian/Ubuntu, and Nix packaging.
set -euo pipefail

usage() {
    echo "usage: $0 [--no-vendor] VERSION [OUTPUT_DIR]" >&2
    exit 2
}

vendor=1
while [[ $# -gt 0 ]]; do
    case "$1" in
        --no-vendor)
            vendor=0
            shift
            ;;
        -h|--help)
            usage
            ;;
        *)
            break
            ;;
    esac
done

[[ $# -ge 1 && $# -le 2 ]] || usage

version="${1#v}"
outdir="${2:-dist}"
repo_root="$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)"
prefix="bwliss-${version}"

[[ "${version}" =~ ^[0-9]+\.[0-9]+\.[0-9]+([-_][a-z0-9.]+)?$ ]] || {
    echo "version must look like 0.1.0 or 0.1.0-preview.1, got: ${version}" >&2
    exit 2
}

required_dirs=(
    libatomical
    libglint
    bwliss-core
    libsystematics
    configure-system
    bwliss-screenshot
    bwliss-files
    Bwliss-Shell
    kit
)
for d in "${required_dirs[@]}"; do
    if [[ ! -f "${repo_root}/${d}/Cargo.toml" ]]; then
        echo "missing component workspace member: ${repo_root}/${d}/Cargo.toml" >&2
        exit 1
    fi
done

stage="$(mktemp -d)"
trap 'rm -rf "${stage}"' EXIT

dest="${stage}/${prefix}"
mkdir -p "${dest}"

tar -C "${repo_root}" -cf - \
    --exclude='./.git' \
    --exclude='./*/.git' \
    --exclude='./kit/*/.git' \
    --exclude='./target' \
    --exclude='./*/target' \
    --exclude='./kit/target' \
    --exclude='./kit/preload/kit-gtk-nocsd/target' \
    --exclude='./kit/kit' \
    --exclude='./assets' \
    --exclude='./dist' \
    --exclude='./build' \
    --exclude='./.bwliss-work' \
    --exclude='./.openchamber' \
    --exclude='./references' \
    --exclude='./kwin' \
    --exclude='./plasma-workspace' \
    --exclude='./scenefx' \
    --exclude='./mangofx-hyprlandish-fork' \
    --exclude='./node_modules' \
    --exclude='./*.log' \
    --exclude='./shot3.png' \
    --exclude='__pycache__' \
    . | tar -C "${dest}" -xf -

vendor_tree() {
    local tree="$1"
    echo "==> vendoring Cargo dependencies for ${tree#${dest}/}"
    mkdir -p "${tree}/.cargo"
    (
        cd "${tree}"
        cargo vendor --locked vendor > .cargo/config.toml
    )
}

if [[ "${vendor}" -eq 1 ]]; then
    vendor_tree "${dest}"
    vendor_tree "${dest}/kit"
    vendor_tree "${dest}/kit/preload/kit-gtk-nocsd"
fi

mkdir -p "${outdir}"
tarball="${outdir}/${prefix}.tar.xz"
tar -C "${stage}" -cJf "${tarball}" "${prefix}"
sha256sum "${tarball}"
