#!/usr/bin/env bash
set -euo pipefail

export PATH='/usr/sbin:/usr/bin:/sbin:/bin:/run/current-system/sw/bin:/nix/var/nix/profiles/default/bin'

DEFAULT_CHANNEL="${BWLISS_CHANNEL:-nightly}"
DEFAULT_PACKAGES=(kitwm bwliss-shell bwliss-files bwliss-screenshot bwliss-wallpaper bwliss-greeter configure-system)
REPO="bwliss/bwliss"
PAGES_URL="${BWLISS_PAGES_URL:-https://bwliss.github.io/bwliss}"
DL_BASE="https://github.com/${REPO}/releases/download"

detect() {
    local ID='' VERSION_ID='' ID_LIKE=''
    source /etc/os-release
    if [[ "${ID}" == fedora && ! "${VERSION_ID}" =~ ^[0-9]+$ ]]; then
        printf "Unsupported Fedora version.\n" >&2
        return 1
    fi
    # CachyOS, EndeavourOS and other Arch derivatives use pacman, even when Nix is also installed.
    if [[ " ${ID} ${ID_LIKE} " == *' arch '* ]]; then
        printf 'arch\n'
        return
    fi
    case "${ID}:${VERSION_ID}" in
        archarm:*) printf 'arch\n' ;;
        fedora:*) printf 'fedora\n' ;;
        opensuse-tumbleweed:*) printf 'opensuse\n' ;;
        debian:13|debian:13.*) printf 'debian\n' ;;
        ubuntu:26.04) printf 'ubuntu\n' ;;
        nixos:*) printf 'nix\n' ;;
        *)
            if command -v nix >/dev/null && command -v nix-env >/dev/null; then
                printf 'nix\n'
            else
                printf 'Bwliss packages are unavailable for %s %s.\n' "${ID}" "${VERSION_ID}" >&2
                return 1
            fi
            ;;
    esac
}

write_config() {
    local file="$1" mode="$2" temp
    temp="$(mktemp "${file}.XXXXXX")"
    if cat > "${temp}" && chmod "${mode}" "${temp}" && mv -fT "${temp}" "${file}"; then
        return
    fi
    rm -f "${temp}"
    return 1
}

platform="$(detect)"
if [[ "${1:-}" == --detect ]]; then
    printf '%s\n' "${platform}"
    exit 0
fi
if [[ "${EUID}" != 0 || "${1:-}" != "${platform}" ]]; then
    printf 'Run Bwliss Setup as your desktop user to authorise the install.\n' >&2
    exit 1
fi

with_xwayland="${2:-false}"
channel="${3:-${DEFAULT_CHANNEL}}"
case "${channel}" in
    stable|alpha|nightly) ;;
    latest|'') channel="${DEFAULT_CHANNEL}" ;;
    v*) channel="${DEFAULT_CHANNEL}" ;;
    *) printf 'Invalid channel: %s (expected stable, alpha, or nightly)\n' "${channel}" >&2; exit 1 ;;
esac

exec </dev/null
printf 'BWLISS_INSTALL_STARTED\n'
workspace="$(mktemp -d)"
trap 'rm -rf "${workspace}"' EXIT
arch="$(uname -m)"
case "${arch}" in
    x86_64|aarch64) ;;
    *) printf 'Unsupported architecture %s\n' "${arch}" >&2; exit 1 ;;
esac

printf 'BWLISS_STAGE:downloading\n'
curl --proto '=https' --proto-redir '=https' -fsSL --retry 2 \
    "${PAGES_URL}/repo-key.asc" -o "${workspace}/repo-key.asc"

printf 'BWLISS_STAGE:verifying\n'
key_fpr="$(gpg --batch --show-keys --with-colons "${workspace}/repo-key.asc" 2>/dev/null | awk -F: '$1 == "fpr" && !seen++ { print $10 }' || true)"

printf 'BWLISS_STAGE:installing\n'
packages=("${DEFAULT_PACKAGES[@]}")

case "${platform}" in
    arch)
        if [[ -n "${key_fpr}" ]]; then
            pacman-key --init >/dev/null 2>&1 || true
            pacman-key --add "${workspace}/repo-key.asc"
            pacman-key --lsign-key "${key_fpr}"
        fi
        install -d -m 0755 /etc/pacman.d/bwliss.conf.d
        write_config /etc/pacman.d/bwliss.conf 0644 <<CONFIG
[bwliss]
SigLevel = Required DatabaseOptional
Server = ${DL_BASE}/repo-${channel}-arch-\$arch
CONFIG
        if ! grep -q '/etc/pacman.d/bwliss.conf' /etc/pacman.conf; then
            printf '\nInclude = /etc/pacman.d/bwliss.conf\n' >> /etc/pacman.conf
        fi
        if [[ "${with_xwayland}" == true ]]; then packages+=(xorg-xwayland); fi
        pacman -Sy --needed --noconfirm "${packages[@]}"
        ;;
    fedora|opensuse)
        case "${platform}" in
            fedora)
                repo_dir=/etc/yum.repos.d
                source /etc/os-release
                rpm_url="${PAGES_URL}/${channel}/rpm/fedora/${VERSION_ID}/${arch}/"
                if [[ "${with_xwayland}" == true ]]; then packages+=(xorg-x11-server-Xwayland); fi
                ;;
            opensuse)
                repo_dir=/etc/zypp/repos.d
                rpm_url="${PAGES_URL}/${channel}/rpm/opensuse/${arch}/"
                if [[ "${with_xwayland}" == true ]]; then packages+=(xwayland); fi
                ;;
        esac
        rpm --import "${workspace}/repo-key.asc"
        install -d -m 0755 "${repo_dir}"
        write_config "${repo_dir}/bwliss.repo" 0644 <<CONFIG
[bwliss]
name=Bwliss (${channel})
baseurl=${rpm_url}
enabled=1
gpgcheck=1
repo_gpgcheck=1
gpgkey=${PAGES_URL}/repo-key.asc
CONFIG
        if [[ "${platform}" == fedora ]]; then
            dnf -y --refresh install "${packages[@]}"
        else
            zypper --non-interactive --gpg-auto-import-keys refresh bwliss
            zypper --non-interactive install "${packages[@]}"
        fi
        ;;
    debian|ubuntu)
        install -d -m 0755 /etc/apt/keyrings
        write_config /etc/apt/keyrings/bwliss.asc 0644 < "${workspace}/repo-key.asc"
        write_config /etc/apt/sources.list.d/bwliss.sources 0644 <<CONFIG
Types: deb
URIs: ${DL_BASE}/repo-${channel}-apt-${platform}-${arch}/
Suites: ./
Signed-By: /etc/apt/keyrings/bwliss.asc
CONFIG
        if [[ "${with_xwayland}" == true ]]; then packages+=(xwayland); fi
        export DEBIAN_FRONTEND=noninteractive
        apt-get update
        apt-get install -y "${packages[@]}"
        ;;
    nix)
        nix_tag="repo-${channel}-nix-${arch}"
        curl --proto '=https' --proto-redir '=https' -fsSL --retry 2 \
            "${DL_BASE}/${nix_tag}/bwliss-${arch}-nix.tar.xz" -o "${workspace}/nix.tar.xz"
        install -d -m 0755 "${workspace}/nix"
        tar -C "${workspace}/nix" -xf "${workspace}/nix.tar.xz"
        store_path="$(cat "${workspace}/nix/${arch}.path")"
        cache_key="$(cat "${workspace}/nix/cache.pub")"
        [[ "${store_path}" =~ ^/nix/store/[a-z0-9]{32}-bwliss-[a-zA-Z0-9._+-]+$ ]]
        [[ "${cache_key}" =~ ^bwliss[.]buwryy[.]net-[0-9]+:[A-Za-z0-9+/=]+$ ]]
        nix --extra-experimental-features nix-command \
            --option trusted-public-keys "${cache_key}" \
            --option require-sigs true \
            copy --from "file://${workspace}/nix" "${store_path}"
        nix-env --profile /nix/var/nix/profiles/default --install "${store_path}"
        ;;
esac
