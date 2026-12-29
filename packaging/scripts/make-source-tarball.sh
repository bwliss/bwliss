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

[[ "${version}" =~ ^[0-9]+\.[0-9]+\.[0-9]+([._-][a-z0-9]+([.][a-z0-9]+)*)?$ ]] || {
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
    bwliss-greeter
    bwliss-wallpaper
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

copy_tracked_tree() {
    local src="$1" dst="$2"
    mkdir -p "${dst}"
    git -C "${src}" ls-files -z --cached \
        | tar -C "${src}" -cf - --null --verbatim-files-from --no-recursion -T - \
        | tar -C "${dst}" -xf -
}

copy_tracked_tree "${repo_root}" "${dest}"
for d in "${required_dirs[@]}"; do
    copy_tracked_tree "${repo_root}/${d}" "${dest}/${d}"
done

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

    mactahoe_rev="839848b9a8a38a92a6936e30c4abe35cc6f2546d"
    echo "==> bundling Bwliss-MacTahoe-dark icon theme (${mactahoe_rev:0:12})"
    mkdir -p "${stage}/mactahoe" "${stage}/shim" "${dest}/packaging/share/icons"
    cat > "${stage}/shim/gtk-update-icon-cache" <<'SHIM'
#!/usr/bin/env bash
exit 0
SHIM
    chmod 0755 "${stage}/shim/gtk-update-icon-cache"
    curl --proto '=https' --proto-redir '=https' -fsSL --retry 3 \
        "https://github.com/vinceliuice/MacTahoe-icon-theme/archive/${mactahoe_rev}.tar.gz" \
        -o "${stage}/mactahoe.tar.gz"
    tar -C "${stage}/mactahoe" --strip-components=1 -xzf "${stage}/mactahoe.tar.gz"
    PATH="${stage}/shim:${PATH}" bash "${stage}/mactahoe/install.sh" \
        -d "${dest}/packaging/share/icons" -n Bwliss-MacTahoe -t default
    rm -rf \
        "${dest}/packaging/share/icons/Bwliss-MacTahoe-light" \
        "${dest}/packaging/share/icons"/Bwliss-MacTahoe*/cursors* \
        "${dest}/packaging/share/icons"/Bwliss-MacTahoe*/icon-theme.cache
fi

mkdir -p "${outdir}"
tarball="${outdir}/${prefix}.tar.xz"
archive="$(mktemp "${tarball}.XXXXXXXX")"
trap 'rm -rf "${stage}"; rm -f "${archive}"' EXIT
XZ_OPT="${XZ_OPT:--T0}" tar -C "${stage}" -cJf "${archive}" "${prefix}"
chmod 0644 "${archive}"
mv -fT "${archive}" "${tarball}"
sha256sum "${tarball}"
