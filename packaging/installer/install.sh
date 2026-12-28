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

selected_tag="${3:-}"
if [[ -n "${selected_tag}" && "${selected_tag}" != "latest" ]]; then
    if [[ ! "${selected_tag}" =~ ^v[0-9]+\.[0-9]+\.[0-9]+(-[a-z0-9]+([.][a-z0-9]+)*)?$ ]]; then
        printf 'Invalid release version tag: %s\n' "${selected_tag}" >&2
        exit 1
    fi
fi

resolve_latest_tag() {
    local api="$1" json tag
    json="$(curl --proto '=https' --proto-redir '=https' -fsSL --max-time 10 -H 'Accept: application/json' "${api}" 2>/dev/null)" || return 1
    if command -v python3 >/dev/null; then
        tag="$(printf '%s' "${json}" | python3 -c '
import json, re, sys
pat = re.compile(r"^v[0-9]+\.[0-9]+\.[0-9]+(-[a-z0-9]+(\.[a-z0-9]+)*)?$")
want = sys.argv[1]
for rel in json.load(sys.stdin):
    if rel.get("draft"):
        continue
    name = rel.get("tag_name", "")
    assets = {a.get("name", "") for a in rel.get("assets", [])}
    if pat.match(name) and "SHA256SUMS.txt" in assets and (want in assets or "bwliss-repositories.tar.xz" in assets):
        print(name)
        break
' "bwliss-repo-${platform}-${arch}.tar" 2>/dev/null)" || return 1
    else
        tag="$(printf '%s' "${json}" | grep -oE '"tag_name"[[:space:]]*:[[:space:]]*"v[0-9]+\.[0-9]+\.[0-9]+(-[a-z0-9]+(\.[a-z0-9]+)*)?"' | head -n 1 | sed -E 's/.*"(v[^"]+)"$/\1/')" || return 1
    fi
    [[ "${tag}" =~ ^v[0-9]+\.[0-9]+\.[0-9]+(-[a-z0-9]+([.][a-z0-9]+)*)?$ ]] || return 1
    printf '%s\n' "${tag}"
}

download_release_pair() {
    local asset="$1" manifest="$2" tag="$3" base resolved
    local -a hosts=(
        'https://github.com/bwliss/bwliss'
        'https://git.buwryy.net/bwliss/bwliss'
    )
    local -a apis=(
        'https://api.github.com/repos/bwliss/bwliss/releases?per_page=15'
        'https://git.buwryy.net/api/v1/repos/bwliss/bwliss/releases?limit=15'
    )
    local i
    for i in "${!hosts[@]}"; do
        base="${hosts[$i]}"
        rm -f "${workspace}/${asset}" "${workspace}/${manifest}"
        if [[ -n "${tag}" && "${tag}" != "latest" ]]; then
            if curl --proto '=https' --proto-redir '=https' -fsSL --retry 2 "${base}/releases/download/${tag}/${asset}" -o "${workspace}/${asset}" &&
                curl --proto '=https' --proto-redir '=https' -fsSL --retry 2 "${base}/releases/download/${tag}/${manifest}" -o "${workspace}/${manifest}" &&
                (cd "${workspace}" && grep -F "  ${asset}" "${manifest}" | sha256sum -c -); then
                return 0
            fi
        else
            if curl --proto '=https' --proto-redir '=https' -fsSL --retry 2 "${base}/releases/latest/download/${asset}" -o "${workspace}/${asset}" &&
                curl --proto '=https' --proto-redir '=https' -fsSL --retry 2 "${base}/releases/latest/download/${manifest}" -o "${workspace}/${manifest}" &&
                (cd "${workspace}" && grep -F "  ${asset}" "${manifest}" | sha256sum -c -); then
                return 0
            fi
            if resolved="$(resolve_latest_tag "${apis[$i]}")"; then
                rm -f "${workspace}/${asset}" "${workspace}/${manifest}"
                if curl --proto '=https' --proto-redir '=https' -fsSL --retry 2 "${base}/releases/download/${resolved}/${asset}" -o "${workspace}/${asset}" &&
                    curl --proto '=https' --proto-redir '=https' -fsSL --retry 2 "${base}/releases/download/${resolved}/${manifest}" -o "${workspace}/${manifest}" &&
                    (cd "${workspace}" && grep -F "  ${asset}" "${manifest}" | sha256sum -c -); then
                    return 0
                fi
            fi
        fi
    done
    printf 'Could not download or verify %s from either release host.\n' "${asset}" >&2
    return 1
}
printf 'BWLISS_STAGE:downloading\n'
repo_archive="bwliss-repo-${platform}-${arch}.tar"
if ! download_release_pair "${repo_archive}" SHA256SUMS.txt "${selected_tag}"; then
    repo_archive="bwliss-repositories.tar.xz"
    if [[ "${platform}" == nix ]]; then
        repo_archive="bwliss-repositories-nix.tar.xz"
    fi
    download_release_pair "${repo_archive}" SHA256SUMS.txt "${selected_tag}"
fi
printf 'BWLISS_STAGE:verifying\n'
install -d -m 0755 /var/lib/bwliss
mkdir -m 0755 "${workspace}/snapshot"
tar -C "${workspace}/snapshot" -xf "${workspace}/${repo_archive}"
test -f "${workspace}/snapshot/repos/repo-key.asc"
# Keep the previous snapshot if a later step fails; downloads are never unpacked over it.
rm -rf /var/lib/bwliss/repositories.old
if [[ -d /var/lib/bwliss/repositories ]]; then mv /var/lib/bwliss/repositories /var/lib/bwliss/repositories.old; fi
mv "${workspace}/snapshot" /var/lib/bwliss/repositories
rm -rf /var/lib/bwliss/repositories.old

printf 'BWLISS_STAGE:installing\n'
packages=(bwliss)
with_xwayland="${2:-false}"
case "${platform}" in
    arch)
        rm -f /var/cache/pacman/pkg/bwliss-*.pkg.tar.zst /var/cache/pacman/pkg/bwliss-*.pkg.tar.zst.sig
        pkg="$(find /var/lib/bwliss/repositories/repos/arch/"${arch}" -maxdepth 1 -name 'bwliss-*.pkg.tar.zst' -print -quit)"
        if [[ -z "${pkg}" || ! -f "${pkg}" ]]; then
            printf 'Could not find Bwliss Arch package in /var/lib/bwliss/repositories/repos/arch/%s.\n' "${arch}" >&2
            exit 1
        fi
        if [[ "${with_xwayland}" == true ]]; then
            pacman -Sy --needed --noconfirm xorg-xwayland
        fi
        # pacman rejects a package whose adjacent .sig uses a key it does not know. The release
        # checksum already covers this file, so install a copy without the signature beside it.
        cp "${pkg}" "${workspace}/"
        pacman -U --needed --noconfirm "${workspace}/${pkg##*/}"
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
