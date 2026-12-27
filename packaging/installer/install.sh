#!/usr/bin/env bash
set -euo pipefail

repo="file:///var/lib/bwliss/repositories/repos"
export PATH='/usr/sbin:/usr/bin:/sbin:/bin:/run/current-system/sw/bin:/nix/var/nix/profiles/default/bin'

detect() {
    local ID='' VERSION_ID='' ID_LIKE=''
    source /etc/os-release
    if [[ "${ID}" == fedora && ! "${VERSION_ID}" =~ ^[0-9]+$ ]]; then
        printf "Unsupported Fedora version.\n" >&2
        return 1
    fi
    case "${ID}:${VERSION_ID}" in
        arch:*|archarm:*) printf 'arch\n' ;;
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

fetch() {
    cp "${1#file://}" "$2"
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

exec </dev/null
printf 'BWLISS_INSTALL_STARTED\n'
workspace="$(mktemp -d)"
trap 'rm -rf "${workspace}"' EXIT
arch="$(uname -m)"
case "${arch}" in
    x86_64|aarch64) ;;
    *) printf 'Unsupported architecture %s\n' "${arch}" >&2; exit 1 ;;
esac

download_release_pair() {
    local asset="$1" manifest="$2" base
    for base in 'https://github.com/bwliss/bwliss/releases/latest/download' \
        'https://git.buwryy.net/bwliss/bwliss/releases/latest/download'; do
        rm -f "${workspace}/${asset}" "${workspace}/${manifest}"
        if curl --proto '=https' --proto-redir '=https' -fsSL --retry 2 "${base}/${asset}" -o "${workspace}/${asset}" &&
            curl --proto '=https' --proto-redir '=https' -fsSL --retry 2 "${base}/${manifest}" -o "${workspace}/${manifest}" &&
            (cd "${workspace}" && grep -F "  ${asset}" "${manifest}" | sha256sum -c -); then
            return 0
        fi
    done
    printf 'Could not download or verify %s from either release host.\n' "${asset}" >&2
    return 1
}
download_release_pair bwliss-repositories.tar.xz SHA256SUMS.txt
install -d -m 0755 /var/lib/bwliss
mkdir -m 0755 "${workspace}/snapshot"
tar -C "${workspace}/snapshot" -xf "${workspace}/bwliss-repositories.tar.xz"
test -f "${workspace}/snapshot/repos/repo-key.asc"
# Keep the previous snapshot if a later step fails; downloads are never unpacked over it.
rm -rf /var/lib/bwliss/repositories.old
if [[ -d /var/lib/bwliss/repositories ]]; then mv /var/lib/bwliss/repositories /var/lib/bwliss/repositories.old; fi
mv "${workspace}/snapshot" /var/lib/bwliss/repositories
rm -rf /var/lib/bwliss/repositories.old

packages=(bwliss)
with_xwayland="${2:-false}"
case "${platform}" in
    arch)
        fetch "${repo}/repo-key.asc" "${workspace}/repo-key.asc"
        fingerprint="$(gpg --batch --with-colons --show-keys "${workspace}/repo-key.asc"             | awk -F: '$1 == "fpr" && !seen++ { print $10 }')"
        [[ "${fingerprint}" =~ ^[A-F0-9]{40}$ ]]
        pacman-key --add "${workspace}/repo-key.asc"
        pacman-key --lsign-key "${fingerprint}"
        install -d -m 0755 /etc/pacman.d
        write_config /etc/pacman.d/bwliss.conf 0644 <<CONFIG
[bwliss]
Server = ${repo}/arch/\$arch
SigLevel = Required
CONFIG
        if ! grep -Fxq 'Include = /etc/pacman.d/bwliss.conf' /etc/pacman.conf; then
            printf '\nInclude = /etc/pacman.d/bwliss.conf\n' >> /etc/pacman.conf
        fi
        if [[ "${with_xwayland}" == true ]]; then packages+=(xorg-xwayland); fi
        pacman -Syu --needed --noconfirm "${packages[@]}"
        ;;
    fedora|opensuse)
        case "${platform}" in
            fedora)
                repo_dir=/etc/yum.repos.d
                source /etc/os-release
                rpm_path="fedora/${VERSION_ID}/${arch}"
                if [[ "${with_xwayland}" == true ]]; then packages+=(xorg-x11-server-Xwayland); fi
                ;;
            opensuse)
                repo_dir=/etc/zypp/repos.d
                rpm_path="opensuse/${arch}"
                if [[ "${with_xwayland}" == true ]]; then packages+=(xwayland); fi
                ;;
        esac
        fetch "${repo}/rpm/${rpm_path}/repodata/repomd.xml" "${workspace}/repomd.xml"
        fetch "${repo}/repo-key.asc" "${workspace}/repo-key.asc"
        rpm --import "${workspace}/repo-key.asc"
        install -d -m 0755 "${repo_dir}"
        write_config "${repo_dir}/bwliss.repo" 0644 <<CONFIG
[bwliss]
name=Bwliss
baseurl=${repo}/rpm/${rpm_path}
enabled=1
gpgcheck=1
repo_gpgcheck=1
gpgkey=${repo}/repo-key.asc
CONFIG
        if [[ "${platform}" == fedora ]]; then
            dnf -y --refresh install "${packages[@]}"
        else
            zypper --non-interactive --gpg-auto-import-keys refresh bwliss
            zypper --non-interactive install "${packages[@]}"
        fi
        ;;
    debian|ubuntu)
        fetch "${repo}/repo-key.asc" "${workspace}/repo-key.asc"
        install -d -m 0755 /etc/apt/keyrings
        write_config /etc/apt/keyrings/bwliss.asc 0644 < "${workspace}/repo-key.asc"
        write_config /etc/apt/sources.list.d/bwliss.sources 0644 <<CONFIG
Types: deb
URIs: ${repo}/apt/${platform}
Suites: stable
Components: main
Architectures: $(dpkg --print-architecture)
Signed-By: /etc/apt/keyrings/bwliss.asc
CONFIG
        if [[ "${with_xwayland}" == true ]]; then packages+=(xwayland); fi
        export DEBIAN_FRONTEND=noninteractive
        apt-get update
        apt-get install -y "${packages[@]}"
        ;;
    nix)
        fetch "${repo}/nix/${arch}.path" "${workspace}/store-path"
        fetch "${repo}/nix/cache.pub" "${workspace}/cache.pub"
        store_path="$(cat "${workspace}/store-path")"
        cache_key="$(cat "${workspace}/cache.pub")"
        [[ "${store_path}" =~ ^/nix/store/[a-z0-9]{32}-bwliss-[a-zA-Z0-9._+-]+$ ]]
        [[ "${cache_key}" =~ ^bwliss[.]buwryy[.]net-[0-9]+:[A-Za-z0-9+/=]+$ ]]
        nix --extra-experimental-features nix-command \
            --option trusted-public-keys "${cache_key}" \
            --option require-sigs true \
            copy --from "${repo}/nix" "${store_path}"
        nix-env --profile /nix/var/nix/profiles/default --install "${store_path}"
        ;;
esac
