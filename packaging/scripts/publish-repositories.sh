#!/usr/bin/env bash
set -euo pipefail

assets="$(realpath "$1")"
version="$2"
[[ "${version}" =~ ^[0-9]+\.[0-9]+\.[0-9]+(-[a-z0-9.]+)?$ ]]
: "${REPOSITORY_GPG_KEY:?}"
: "${NIX_CACHE_KEY:?}"

stage="$(mktemp -d)"
trap 'rm -rf "${stage}"' EXIT
export GNUPGHOME="${stage}/gnupg"
install -d -m 0700 "${GNUPGHOME}"
printf '%s' "${REPOSITORY_GPG_KEY}" | gpg --batch --import
unset REPOSITORY_GPG_KEY
fingerprint="$(gpg --batch --with-colons --list-secret-keys | awk -F: '$1 == "fpr" && !seen++ { print $10 }')"
[[ "${fingerprint}" =~ ^[A-F0-9]{40}$ ]]

install -d "${stage}/repos"
gpg --batch --armor --export "${fingerprint}" > "${stage}/repos/repo-key.asc"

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
                local link="${db%.tar.gz}"
                ln -sf "${db}.sig" "${link}.sig"
            done
        )
    fi
}

for arch in x86_64 aarch64; do
    arch_repo="${stage}/repos/arch/${arch}"
    install -d "${arch_repo}"
    cp "${assets}/"bwliss-*-"$arch".pkg.tar.zst "${arch_repo}/"
    (
        cd "${arch_repo}"
        packages=(bwliss-*.pkg.tar.zst)
        for package in "${packages[@]}"; do sign "${package}"; done
        run_repo_add "${arch_repo}" "${packages[@]}"
    )

    for distro in fedora opensuse; do
        if [[ "${distro}" == fedora ]]; then
            packages=("${assets}/"bwliss-*.fc*."${arch}".rpm)
            suffix="$(basename "${packages[0]}" | sed -E 's/.*\.fc([0-9]+)\..*/\1/')"
            [[ "${suffix}" =~ ^[0-9]+$ ]]
            rpm_repo="${stage}/repos/rpm/fedora/${suffix}/${arch}"
        else
            packages=("${assets}/"bwliss-*.opensuse."${arch}".rpm)
            rpm_repo="${stage}/repos/rpm/opensuse/${arch}"
        fi
        install -d "${rpm_repo}"
        cp "${packages[@]}" "${rpm_repo}/"
        rpmsign --addsign --define "_openpgp_sign gpg" --define "_openpgp_sign_id ${fingerprint}" \
            --define "_gpg_name ${fingerprint}" "${rpm_repo}/"*.rpm
        createrepo_c "${rpm_repo}"
        gpg --batch --yes --armor --local-user "${fingerprint}" --detach-sign "${rpm_repo}/repodata/repomd.xml"
    done

    install_path="${stage}/install/${version}"
    install -d "${install_path}"
    install -m 0644 "${assets}/Bwliss-Setup-${arch}.AppImage" "${install_path}/"
    (cd "${install_path}" && sha256sum "Bwliss-Setup-${arch}.AppImage" > "Bwliss-Setup-${arch}.AppImage.sha256")

    install -d "${stage}/repos/nix"
    tar -C "${stage}/repos/nix" -xf "${assets}/bwliss-${version}-${arch}-nix.tar.xz"
    test -s "${stage}/repos/nix/${arch}.path"
done

for distro in debian ubuntu; do
    apt_repo="${stage}/repos/apt/${distro}"
    install -d "${apt_repo}/pool/main/b/bwliss"
    cp "${assets}/${distro}-"bwliss_*.deb "${apt_repo}/pool/main/b/bwliss/"
    (
        cd "${apt_repo}"
        for arch in amd64 arm64; do
            index="dists/stable/main/binary-${arch}"
            install -d "${index}"
            apt-ftparchive --arch "${arch}" packages pool > "${index}/Packages"
            test -s "${index}/Packages"
            gzip -n -c "${index}/Packages" > "${index}/Packages.gz"
        done
        apt-ftparchive -o APT::FTPArchive::Release::Origin=Bwliss \
            -o APT::FTPArchive::Release::Label=Bwliss \
            -o APT::FTPArchive::Release::Suite=stable \
            -o APT::FTPArchive::Release::Codename=stable \
            -o 'APT::FTPArchive::Release::Architectures=amd64 arm64' \
            -o APT::FTPArchive::Release::Components=main \
            release dists/stable > Release
        mv Release dists/stable/Release
        gpg --batch --yes --local-user "${fingerprint}" --clearsign \
            -o dists/stable/InRelease dists/stable/Release
    )
done

nix_key="${stage}/nix-key"
(umask 077; printf '%s' "${NIX_CACHE_KEY}" > "${nix_key}")
unset NIX_CACHE_KEY
nix key convert-secret-to-public < "${nix_key}" > "${stage}/repos/nix/cache.pub"
for arch in x86_64 aarch64; do
    nix store sign --store "file://${stage}/repos/nix" --recursive --key-file "${nix_key}" \
        "$(cat "${stage}/repos/nix/${arch}.path")"
done
rm -f "${nix_key}"
# Keep each snapshot archive under GitHub's 2 GiB per-asset limit.
XZ_OPT=-1 tar -C "${stage}" --exclude='repos/nix' -cJf "${assets}/bwliss-repositories.tar.xz" repos
XZ_OPT=-1 tar -C "${stage}" -cJf "${assets}/bwliss-repositories-nix.tar.xz" repos/repo-key.asc repos/nix
ls -lh "${assets}/bwliss-repositories"*.tar.xz
