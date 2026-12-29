#!/usr/bin/env bash
set -euo pipefail

# Build signed per-channel package repositories backed by GitHub Releases
# (binary assets) and GitHub Pages (tiny signed metadata indexes).
#
# Usage:
#   publish-github-repos.sh --assets <dir> --pages <dir> --channel <stable|alpha|nightly> \
#       --version <ver> --display <label> [--repo <owner/name>] [--pages-url <url>]

assets=""
pages=""
channel=""
version=""
display=""
repo="${GITHUB_REPOSITORY:-bwliss/bwliss}"
pages_url=""
keep_versions="${KEEP_VERSIONS:-3}"

while [[ $# -gt 0 ]]; do
    case "$1" in
        --assets) assets="$(realpath "$2")"; shift 2 ;;
        --pages) pages="$2"; shift 2 ;;
        --channel) channel="$2"; shift 2 ;;
        --version) version="$2"; shift 2 ;;
        --display) display="$2"; shift 2 ;;
        --repo) repo="$2"; shift 2 ;;
        --pages-url) pages_url="${2%/}"; shift 2 ;;
        --keep) keep_versions="$2"; shift 2 ;;
        *) printf 'unknown option: %s\n' "$1" >&2; exit 1 ;;
    esac
done

[[ -n "${assets}" && -n "${pages}" && -n "${channel}" && -n "${version}" && -n "${display}" ]]
[[ "${channel}" =~ ^(stable|alpha|nightly)$ ]]
[[ "${version}" =~ ^[0-9]+\.[0-9]+\.[0-9]+([._+-][a-zA-Z0-9._+-]+)?$ ]]

owner="${repo%%/*}"
name="${repo##*/}"
pages_url="${pages_url:-https://${owner}.github.io/${name}}"
dl_base="https://github.com/${repo}/releases/download"

: "${REPOSITORY_GPG_KEY:?}"
stage="$(mktemp -d)"
trap 'rm -rf "${stage}"' EXIT
export GNUPGHOME="${stage}/gnupg"
install -d -m 0700 "${GNUPGHOME}"
printf '%s' "${REPOSITORY_GPG_KEY}" | gpg --batch --import
unset REPOSITORY_GPG_KEY
fingerprint="$(gpg --batch --with-colons --list-secret-keys | awk -F: '$1 == "fpr" && !seen++ { print $10 }')"
[[ "${fingerprint}" =~ ^[A-F0-9]{40}$ ]]

mkdir -p "${pages}/${channel}" "${stage}/out"
gpg --batch --armor --export "${fingerprint}" > "${pages}/repo-key.asc"

sign() {
    gpg --batch --yes --local-user "${fingerprint}" --detach-sign "$1"
}

run_repo_add() {
    local repo_dir="$1"
    shift
    if [[ -r /usr/share/makepkg/util/parseopts.sh ]]; then
        (cd "${repo_dir}" && repo-add --sign --key "${fingerprint}" bwliss.db.tar.gz "$@")
    else
        docker run --rm --user "$(id -u):$(id -g)" -v "${repo_dir}:/repo" -w /repo \
            archlinux:latest repo-add bwliss.db.tar.gz "$@"
        (
            cd "${repo_dir}"
            for db in bwliss.db.tar.gz bwliss.files.tar.gz; do
                [[ -e "${db}" ]] || continue
                sign "${db}"
                rm -f "${db%.tar.gz}" "${db%.tar.gz}.sig"
                cp -f "${db}" "${db%.tar.gz}"
                cp -f "${db}.sig" "${db%.tar.gz}.sig"
            done
        )
    fi
}

upload_dir_to_release() {
    local tag="$1" title="$2" dir="$3"
    shift 3
    local -a files=("$@")
    [[ ${#files[@]} -gt 0 ]] || return 0
    if ! gh release view "${tag}" --repo "${repo}" >/dev/null 2>&1; then
        local -a pre=()
        if [[ "${channel}" != "stable" ]]; then
            pre=(--prerelease)
        fi
        gh release create "${tag}" \
            --repo "${repo}" \
            --title "${title}" \
            --notes "Rolling ${channel} repository assets for ${display}. Updated $(date -u '+%-d %b %Y %-I:%M:%S %p UTC')." \
            "${pre[@]}"
    else
        gh release edit "${tag}" --repo "${repo}" \
            --title "${title}" \
            --notes "Rolling ${channel} repository assets for ${display}. Updated $(date -u '+%-d %b %Y %-I:%M:%S %p UTC')."
    fi
    (
        cd "${dir}"
        gh release upload "${tag}" --repo "${repo}" --clobber "${files[@]}"
    )
}

prune_old_pkgs() {
    local dir="$1" suffix="$2"
    python3 - "${dir}" "${suffix}" "${keep_versions}" <<'PYTHON'
import os, re, sys
directory, suffix, keep = sys.argv[1], sys.argv[2], int(sys.argv[3])
groups = {}
for name in os.listdir(directory):
    if not name.endswith(suffix):
        continue
    # Group by package name before -<digit> version segment (Arch/RPM) or _<digit> (DEB).
    m = re.match(r'^([a-zA-Z0-9][a-zA-Z0-9.+_-]*?)[-_]\d', name)
    if not m:
        continue
    groups.setdefault(m.group(1), []).append(name)
for pkg, files in groups.items():
    files.sort(key=lambda n: os.path.getmtime(os.path.join(directory, n)), reverse=True)
    for stale in files[keep:]:
        os.remove(os.path.join(directory, stale))
        sig = os.path.join(directory, stale + ".sig")
        if os.path.exists(sig):
            os.remove(sig)
PYTHON
}

# --- Arch Linux (flat GitHub Release repo, index mirrored to Pages) ---
for arch in x86_64 aarch64; do
    shopt -s nullglob
    new_pkgs=("${assets}/"*-"${arch}.pkg.tar.zst")
    shopt -u nullglob
    [[ ${#new_pkgs[@]} -gt 0 ]] || continue

    tag="repo-${channel}-arch-${arch}"
    work="${stage}/arch-${arch}"
    install -d "${work}"
    gh release download "${tag}" --repo "${repo}" --pattern '*.pkg.tar.zst' --dir "${work}" 2>/dev/null || true
    cp -f "${new_pkgs[@]}" "${work}/"
    prune_old_pkgs "${work}" "-${arch}.pkg.tar.zst"

    (
        cd "${work}"
        pkgs=(*-"${arch}.pkg.tar.zst")
        for p in "${pkgs[@]}"; do sign "${p}"; done
        run_repo_add "${work}" "${pkgs[@]}"
        # Replace symlinks with plain files because GitHub Releases cannot upload symlinks.
        for link in bwliss.db bwliss.db.sig bwliss.files bwliss.files.sig; do
            if [[ -L "${link}" ]]; then
                target="$(readlink -f "${link}")"
                rm -f "${link}"
                cp -f "${target}" "${link}"
            fi
        done
    )

    shopt -s nullglob
    upload_files=()
    for f in "${work}"/*.pkg.tar.zst "${work}"/*.pkg.tar.zst.sig \
             "${work}"/bwliss.db "${work}"/bwliss.db.sig \
             "${work}"/bwliss.db.tar.gz "${work}"/bwliss.db.tar.gz.sig \
             "${work}"/bwliss.files "${work}"/bwliss.files.sig \
             "${work}"/bwliss.files.tar.gz "${work}"/bwliss.files.tar.gz.sig; do
        upload_files+=("$(basename "${f}")")
    done
    shopt -u nullglob
    upload_dir_to_release "${tag}" "Bwliss ${channel} Arch (${arch})" "${work}" "${upload_files[@]}"

    pages_arch="${pages}/${channel}/arch/${arch}"
    install -d "${pages_arch}"
    cp -f "${work}"/bwliss.db "${work}"/bwliss.db.sig "${work}"/bwliss.db.tar.gz "${work}"/bwliss.db.tar.gz.sig "${pages_arch}/"
done

# --- RPM: Fedora & openSUSE (binaries on GitHub Releases, repodata on Pages with --baseurl) ---
for arch in x86_64 aarch64; do
    for distro in fedora opensuse; do
        shopt -s nullglob
        if [[ "${distro}" == fedora ]]; then
            new_pkgs=("${assets}/"*.fc*."${arch}".rpm)
        else
            new_pkgs=("${assets}/"*.opensuse."${arch}".rpm)
        fi
        shopt -u nullglob
        [[ ${#new_pkgs[@]} -gt 0 ]] || continue

        tag="repo-${channel}-rpm-${distro}-${arch}"
        work="${stage}/rpm-${distro}-${arch}"
        install -d "${work}"
        gh release download "${tag}" --repo "${repo}" --pattern '*.rpm' --dir "${work}" 2>/dev/null || true
        cp -f "${new_pkgs[@]}" "${work}/"
        prune_old_pkgs "${work}" ".rpm"

        if [[ "${distro}" == fedora ]]; then
            fc_ver="$(basename "${new_pkgs[0]}" | sed -E 's/.*\.fc([0-9]+)\..*/\1/')"
            [[ "${fc_ver}" =~ ^[0-9]+$ ]]
            pages_rpm="${pages}/${channel}/rpm/fedora/${fc_ver}/${arch}"
        else
            pages_rpm="${pages}/${channel}/rpm/opensuse/${arch}"
        fi

        rpmsign --addsign --define "_openpgp_sign gpg" --define "_openpgp_sign_id ${fingerprint}" \
            --define "_gpg_name ${fingerprint}" "${work}/"*.rpm

        # Point repodata xml:base directly to the GitHub Release asset URL.
        createrepo_c --baseurl="${dl_base}/${tag}/" "${work}"
        gpg --batch --yes --armor --local-user "${fingerprint}" --detach-sign "${work}/repodata/repomd.xml"

        install -d "${pages_rpm}"
        rm -rf "${pages_rpm}/repodata"
        cp -a "${work}/repodata" "${pages_rpm}/repodata"

        shopt -s nullglob
        rpm_files=()
        for f in "${work}"/*.rpm; do rpm_files+=("$(basename "${f}")"); done
        shopt -u nullglob
        upload_dir_to_release "${tag}" "Bwliss ${channel} ${distro} RPM (${arch})" "${work}" "${rpm_files[@]}"
    done
done

# --- APT: Debian & Ubuntu (flat repo directly on GitHub Releases, metadata mirrored to Pages) ---
for distro in debian ubuntu; do
    for deb_arch in amd64 arm64; do
        out_arch="x86_64"
        [[ "${deb_arch}" == arm64 ]] && out_arch="aarch64"
        shopt -s nullglob
        new_pkgs=("${assets}/${distro}-"*_"${deb_arch}.deb")
        shopt -u nullglob
        [[ ${#new_pkgs[@]} -gt 0 ]] || continue

        tag="repo-${channel}-apt-${distro}-${out_arch}"
        work="${stage}/apt-${distro}-${deb_arch}"
        install -d "${work}"
        gh release download "${tag}" --repo "${repo}" --pattern '*.deb' --dir "${work}" 2>/dev/null || true
        for p in "${new_pkgs[@]}"; do
            base="$(basename "${p}")"
            cp -f "${p}" "${work}/${base#${distro}-}"
        done
        prune_old_pkgs "${work}" "_${deb_arch}.deb"

        (
            cd "${work}"
            apt-ftparchive packages . > Packages
            gzip -n -c Packages > Packages.gz
            apt-ftparchive \
                -o APT::FTPArchive::Release::Origin=Bwliss \
                -o APT::FTPArchive::Release::Label="Bwliss ${channel}" \
                -o APT::FTPArchive::Release::Suite="${channel}" \
                -o APT::FTPArchive::Release::Codename="${channel}" \
                -o "APT::FTPArchive::Release::Architectures=${deb_arch}" \
                -o APT::FTPArchive::Release::Components=. \
                release . > Release
            gpg --batch --yes --local-user "${fingerprint}" --clearsign -o InRelease Release
            gpg --batch --yes --local-user "${fingerprint}" --armor --detach-sign -o Release.gpg Release
        )

        shopt -s nullglob
        apt_files=()
        for f in "${work}"/*.deb "${work}/Packages" "${work}/Packages.gz" \
                 "${work}/Release" "${work}/InRelease" "${work}/Release.gpg"; do
            apt_files+=("$(basename "${f}")")
        done
        shopt -u nullglob
        upload_dir_to_release "${tag}" "Bwliss ${channel} ${distro} APT (${out_arch})" "${work}" "${apt_files[@]}"

        pages_apt="${pages}/${channel}/apt/${distro}/${out_arch}"
        install -d "${pages_apt}"
        cp -f "${work}/Packages" "${work}/Packages.gz" "${work}/Release" "${work}/InRelease" "${work}/Release.gpg" "${pages_apt}/"
    done
done

# --- Write channel metadata & minimal Pages landing page ---
built_utc="$(date -u '+%-d %b %Y %-I:%M:%S %p build')"
cat > "${pages}/${channel}/meta.json" <<JSON
{
  "channel": "${channel}",
  "version": "${version}",
  "display": "${display}",
  "built": "${built_utc}"
}
JSON

cat > "${pages}/index.html" <<HTML
<!doctype html>
<html lang="en">
<head>
  <meta charset="utf-8">
  <title>Bwliss Package Repositories</title>
  <style>
    body { font-family: system-ui, sans-serif; max-width: 760px; margin: 3rem auto; padding: 0 1.2rem; background: #141218; color: #e6e1e5; }
    code, pre { background: #211f26; border-radius: 8px; padding: 0.2rem 0.45rem; }
    pre { padding: 1rem; overflow-x: auto; }
    a { color: #d0bcff; }
  </style>
</head>
<body>
  <h1>Bwliss Package Repositories</h1>
  <p>Metadata is served from GitHub Pages; signed packages live on GitHub Releases.</p>
  <p>Public key: <a href="repo-key.asc">repo-key.asc</a></p>
  <p>Active channel: <code>nightly</code> (latest build: <strong>${display}</strong>)</p>
  <p>Default packages: <code>kitwm bwliss-shell bwliss-files bwliss-screenshot configure-system</code></p>
  <h2>Arch Linux</h2>
  <pre>[bwliss]
Server = ${dl_base}/repo-nightly-arch-\$arch</pre>
  <h2>Fedora</h2>
  <pre>[bwliss]
name=Bwliss (nightly)
baseurl=${pages_url}/nightly/rpm/fedora/\$releasever/\$basearch/
enabled=1
gpgcheck=1
repo_gpgcheck=1
gpgkey=${pages_url}/repo-key.asc</pre>
  <h2>Debian / Ubuntu</h2>
  <pre>deb [signed-by=/etc/apt/keyrings/bwliss.asc] ${dl_base}/repo-nightly-apt-ubuntu-x86_64/ ./</pre>
</body>
</html>
HTML
