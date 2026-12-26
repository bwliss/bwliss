#!/usr/bin/env bash
set -euo pipefail

script_dir="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
root_dir="$(cd "${script_dir}/.." && pwd)"
workspace_manifest="${root_dir}/Cargo.toml"
kit_manifest="${root_dir}/kit/Cargo.toml"
preload_manifest="${root_dir}/kit/preload/kit-gtk-nocsd/Cargo.toml"

if [[ -n "${CARGO_TARGET_DIR:-}" ]]; then
    CARGO_TARGET_DIR="$(realpath -m "${CARGO_TARGET_DIR}")"
fi
target_dir="${CARGO_TARGET_DIR:-${root_dir}/target}"
kit_target_dir="${CARGO_TARGET_DIR:-${root_dir}/kit/target}"
preload_target_dir="${CARGO_TARGET_DIR:-${root_dir}/kit/preload/kit-gtk-nocsd/target}"

prefix="${PREFIX:-${HOME}/.local}"
bin_dir="${XDG_BIN_HOME:-${prefix}/bin}"
lib_dir="${prefix}/lib/bwliss"
include_dir="${prefix}/include/bwliss"
pkgconfig_dir="${prefix}/lib/pkgconfig"
log_file="${XDG_CACHE_HOME:-${HOME}/.cache}/bwliss-shell.log"

profile="release"
cargo_flags=(--release)
restart_shell=1
restart_only=0
build_all=0
selected_root=()
build_kit=0
build_preload=0

usage() {
    cat <<EOF
Usage: $(basename "$0") [--debug] [--all] [--no-restart | --restart-only] [--only <pkg>]

Rebuilds and installs Bwliss (and optionally KitWM + preload) from the shared
Cargo workspaces, installs headers and pkg-config files for shared libraries,
and (re)starts bwliss-shell detached.

Options:
  --debug         Build debug profile instead of release
  --all           Build/install full stack (root workspace + kit + kit-gtk-nocsd)
  --no-restart    Rebuild and install without restarting bwliss-shell
  --restart-only  Restart the already-installed bwliss-shell without building
  --only <pkg>    Build/install only <pkg> (atomical, glint, systematics,
                  configure-system, bwliss-screenshot, bwliss-files,
                  bwliss-shell, kit, preload); repeatable
  -h, --help      Show this help
EOF
}

while [[ $# -gt 0 ]]; do
    case "$1" in
        --debug)
            profile="debug"
            cargo_flags=()
            shift
            ;;
        --all)
            build_all=1
            shift
            ;;
        --no-restart)
            restart_shell=0
            shift
            ;;
        --restart-only)
            restart_only=1
            shift
            ;;
        --only)
            if [[ $# -lt 2 ]]; then
                echo "--only requires a package name" >&2
                exit 1
            fi
            case "$2" in
                libatomical|atomical)
                    selected_root+=("atomical")
                    ;;
                libglint|glint)
                    selected_root+=("glint")
                    ;;
                libsystematics|systematics)
                    selected_root+=("systematics")
                    ;;
                configure-system|bwliss-screenshot|bwliss-files)
                    selected_root+=("$2")
                    ;;
                Bwliss-Shell|bwliss-shell)
                    selected_root+=("bwliss-shell")
                    ;;
                kit|kitwm|talkit|kit-picker)
                    build_kit=1
                    ;;
                preload|kit-gtk-nocsd)
                    build_preload=1
                    ;;
                *)
                    echo "unknown package: $2" >&2
                    usage >&2
                    exit 1
                    ;;
            esac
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

if [[ "${restart_only}" -eq 1 && "${restart_shell}" -eq 0 ]]; then
    echo "--restart-only and --no-restart cannot be used together" >&2
    exit 1
fi

if [[ "${build_all}" -eq 1 ]]; then
    packages=(atomical glint systematics configure-system bwliss-screenshot bwliss-files bwliss-shell)
    build_kit=1
    build_preload=1
elif [[ ${#selected_root[@]} -eq 0 && "${build_kit}" -eq 0 && "${build_preload}" -eq 0 ]]; then
    packages=(atomical glint systematics configure-system bwliss-screenshot bwliss-files bwliss-shell)
else
    packages=("${selected_root[@]}")
fi

has_package() {
    local needle="$1"
    local pkg
    for pkg in "${packages[@]}"; do
        if [[ "${pkg}" == "${needle}" ]]; then
            return 0
        fi
    done
    return 1
}

install_atomic() {
    local src="$1"
    local dst="$2"
    local mode="${3:-0755}"
    if [[ -f "${dst}" ]] && cmp -s "${src}" "${dst}"; then
        return 0
    fi
    local tmp="${dst}.new"
    install -d "$(dirname "${dst}")"
    install -m "${mode}" "${src}" "${tmp}"
    mv -f "${tmp}" "${dst}"
}

mkdir -p "${bin_dir}" "${lib_dir}" "${include_dir}" "${pkgconfig_dir}" "$(dirname "${log_file}")"

if [[ "${restart_only}" -eq 0 ]]; then
    if [[ ${#packages[@]} -gt 0 ]]; then
        if [[ ! -f "${workspace_manifest}" ]]; then
            echo "missing workspace manifest: ${workspace_manifest}" >&2
            exit 1
        fi

        build_args=()
        for pkg in "${packages[@]}"; do
            build_args+=(-p "${pkg}")
        done

        echo "==> building ${packages[*]} (${profile}, target: ${target_dir})"
        (cd "${root_dir}" && CARGO_TARGET_DIR="${target_dir}" cargo build --locked \
            --manifest-path "${workspace_manifest}" \
            "${cargo_flags[@]}" \
            "${build_args[@]}")

        out_dir="${target_dir}/${profile}"
        echo "==> installing changed root artifacts to ${bin_dir}, ${lib_dir}, ${include_dir}"
        installed_libs=0
        if has_package "atomical" && [[ -f "${out_dir}/libatomical.so" ]]; then
            install_atomic "${out_dir}/libatomical.so" "${lib_dir}/libatomical.so" 0755
            install_atomic "${root_dir}/libatomical/include/atomical.h" "${include_dir}/atomical.h" 0644
            installed_libs=1
        fi
        if has_package "glint" && [[ -f "${out_dir}/libglint.so" ]]; then
            install_atomic "${out_dir}/libglint.so" "${lib_dir}/libglint.so" 0755
            install_atomic "${root_dir}/libglint/include/glint.h" "${include_dir}/glint.h" 0644
            installed_libs=1
        fi
        if has_package "systematics" && [[ -f "${out_dir}/libsystematics.so" ]]; then
            install_atomic "${out_dir}/libsystematics.so" "${lib_dir}/libsystematics.so" 0755
            install_atomic "${root_dir}/libsystematics/include/systematics.h" "${include_dir}/systematics.h" 0644
            installed_libs=1
        fi
        if [[ "${installed_libs}" -eq 1 && -x "${script_dir}/gen-pkgconfig.sh" ]]; then
            "${script_dir}/gen-pkgconfig.sh" \
                --prefix "${prefix}" \
                --libdir "${lib_dir}" \
                --includedir "${include_dir}" \
                --out "${pkgconfig_dir}"
        fi
        if has_package "configure-system"; then
            install_atomic "${out_dir}/configure-system" "${bin_dir}/configure-system" 0755
        fi
        if has_package "bwliss-screenshot"; then
            install_atomic "${out_dir}/bwliss-screenshot" "${bin_dir}/bwliss-screenshot" 0755
        fi
        if has_package "bwliss-files"; then
            install_atomic "${out_dir}/bwliss-files" "${bin_dir}/bwliss-files" 0755
        fi
        if has_package "bwliss-shell"; then
            install_atomic "${out_dir}/bwliss-shell" "${bin_dir}/bwliss-shell" 0755
            install_atomic "${out_dir}/bwlissctl" "${bin_dir}/bwlissctl" 0755
        fi
    fi

    if [[ "${build_kit}" -eq 1 ]]; then
        echo "==> building kit workspace (${profile})"
        (cd "${root_dir}/kit" && CARGO_TARGET_DIR="${kit_target_dir}" cargo build --locked --workspace "${cargo_flags[@]}")
        kit_out="${kit_target_dir}/${profile}"
        install_atomic "${kit_out}/kitwm" "${bin_dir}/kitwm" 0755
        install_atomic "${kit_out}/kit-picker" "${bin_dir}/kit-picker" 0755
        install_atomic "${kit_out}/talkit" "${bin_dir}/talkit" 0755
    fi

    if [[ "${build_preload}" -eq 1 ]]; then
        echo "==> building kit-gtk-nocsd (${profile})"
        (cd "${root_dir}/kit/preload/kit-gtk-nocsd" && CARGO_TARGET_DIR="${preload_target_dir}" cargo build --locked "${cargo_flags[@]}")
        preload_so="${preload_target_dir}/${profile}/libkit_gtk_nocsd.so"
        install_atomic "${preload_so}" "${root_dir}/kit/preload/kit-gtk-nocsd.so" 0755
        install_atomic "${preload_so}" "${lib_dir}/kit-gtk-nocsd.so" 0755
    fi
fi

if [[ "${restart_shell}" -eq 0 ]]; then
    echo "==> done (skipped restart)"
    exit 0
fi

if [[ ! -x "${bin_dir}/bwliss-shell" ]]; then
    echo "missing executable: ${bin_dir}/bwliss-shell" >&2
    exit 1
fi

if pgrep -x bwliss-shell >/dev/null 2>&1; then
    echo "==> stopping running bwliss-shell"
    pkill -TERM -x bwliss-shell || true
    for _ in $(seq 1 30); do
        if ! pgrep -x bwliss-shell >/dev/null 2>&1; then
            break
        fi
        sleep 0.1
    done
    if pgrep -x bwliss-shell >/dev/null 2>&1; then
        echo "==> forcing bwliss-shell stop"
        pkill -KILL -x bwliss-shell || true
        sleep 0.2
    fi
fi

glint_lib="${BWLISS_GLINT_LIBRARY:-${lib_dir}/libglint.so}"
if [[ ! -f "${glint_lib}" ]]; then
    echo "missing libglint library: ${glint_lib}" >&2
    exit 1
fi

echo "==> starting ${bin_dir}/bwliss-shell (log: ${log_file})"
nohup setsid env "BWLISS_GLINT_LIBRARY=${glint_lib}" \
    "${bin_dir}/bwliss-shell" >>"${log_file}" 2>&1 </dev/null &
shell_pid=$!

sleep 0.4
if kill -0 "${shell_pid}" 2>/dev/null; then
    echo "==> bwliss-shell running (pid ${shell_pid})"
else
    echo "bwliss-shell exited early; check ${log_file}" >&2
    exit 1
fi
