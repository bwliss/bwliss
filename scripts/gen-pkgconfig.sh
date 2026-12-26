#!/usr/bin/env bash
set -euo pipefail

script_dir="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
root_dir="$(cd "${script_dir}/.." && pwd)"

prefix="${PREFIX:-${HOME}/.local}"
libdir=""
includedir=""
out_dir=""

usage() {
    cat <<EOF
Usage: $(basename "$0") [--prefix <dir>] [--libdir <dir>] [--includedir <dir>] [--out <dir>]

Generates pkg-config (.pc) files for libatomical, libglint, and libsystematics
using crate versions read directly from each crate's Cargo.toml.
EOF
}

while [[ $# -gt 0 ]]; do
    case "$1" in
        --prefix)
            prefix="$2"
            shift 2
            ;;
        --libdir)
            libdir="$2"
            shift 2
            ;;
        --includedir)
            includedir="$2"
            shift 2
            ;;
        --out)
            out_dir="$2"
            shift 2
            ;;
        -h|--help)
            usage
            exit 0
            ;;
        *)
            echo "unknown option: $1" >&2
            usage >&2
            exit 1
            ;;
    esac
done

libdir="${libdir:-${prefix}/lib/bwliss}"
includedir="${includedir:-${prefix}/include/bwliss}"
out_dir="${out_dir:-${prefix}/lib/pkgconfig}"

mkdir -p "${out_dir}"

crate_version() {
    local manifest="$1"
    awk -F'"' '/^version[[:space:]]*=/ { print $2; exit }' "${manifest}"
}

emit_pc() {
    local pc_name="$1"
    local display_name="$2"
    local description="$3"
    local lib_flag="$4"
    local manifest="$5"
    local version
    version="$(crate_version "${manifest}")"
    if [[ -z "${version}" ]]; then
        echo "failed to read version from ${manifest}" >&2
        exit 1
    fi

    local target="${out_dir}/${pc_name}.pc"
    local tmp="${target}.new"
    cat > "${tmp}" <<EOF
prefix=${prefix}
exec_prefix=\${prefix}
libdir=${libdir}
includedir=${includedir}

Name: ${display_name}
Description: ${description}
Version: ${version}
Libs: -L\${libdir} -l${lib_flag} -Wl,-rpath,\${libdir}
Cflags: -I\${includedir}
EOF
    mv -f "${tmp}" "${target}"
    echo "generated ${target} (${version})"
}

emit_pc \
    "libatomical" \
    "libatomical" \
    "Lock-free state, thread pool, timer engine, logging, and SHM IPC for Bwliss and KitWM" \
    "atomical" \
    "${root_dir}/libatomical/Cargo.toml"

emit_pc \
    "libglint" \
    "libglint" \
    "Material 3 Expressive GPU UI and graphics library for Bwliss and KitWM" \
    "glint" \
    "${root_dir}/libglint/Cargo.toml"

emit_pc \
    "libsystematics" \
    "libsystematics" \
    "System interaction library for Bwliss" \
    "systematics" \
    "${root_dir}/libsystematics/Cargo.toml"
