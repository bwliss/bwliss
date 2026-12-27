#!/usr/bin/env bash
set -euo pipefail

root="$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)"
arch="$(uname -m)"
case "${arch}" in
    x86_64|aarch64) ;;
    *) printf 'Unsupported AppImage architecture %s\n' "${arch}" >&2; exit 1 ;;
esac

cd "${root}"
output="$(realpath -m "${1:-dist}")"
stage="$(mktemp -d)"
mkdir -p "${output}"
artifact_stage=''
trap 'rm -rf "${stage}" "${artifact_stage}"' EXIT
artifact_stage="$(mktemp -d "${output}/.bwliss-appimage.XXXXXXXX")"
export CARGO_TARGET_DIR="$(realpath -m "${CARGO_TARGET_DIR:-target}")"
SDL_AUDIO=OFF SDL_JOYSTICK=OFF SDL_HAPTIC=OFF SDL_SENSOR=OFF SDL_CAMERA=OFF \
    cargo build --locked --release -p bwliss-setup --features bundled-sdl
appdir="${stage}/BwlissSetup.AppDir"
install -D -m 0755 "${CARGO_TARGET_DIR}/release/bwliss-setup" "${appdir}/AppRun"
rsvg-convert -w 256 -h 256 Bwliss-Shell/assets/branding/bwliss-icon.svg -o "${appdir}/bwliss-setup.png"
ln -s bwliss-setup.png "${appdir}/.DirIcon"
install -d "${appdir}/licenses" "${appdir}/share/fonts/bwliss"
install -m 0644 libglint/LICENSE libglint/assets/fonts/{OFL-*,MaterialSymbols-LICENSE.txt} "${appdir}/licenses/"
install -m 0644 libglint/assets/fonts/MaterialSymbolsRounded.ttf "${appdir}/share/fonts/bwliss/"
cat > "${appdir}/bwliss-setup.desktop" <<'DESKTOP'
[Desktop Entry]
Type=Application
Name=Bwliss Setup
Exec=bwliss-setup
Icon=bwliss-setup
Categories=System;
DESKTOP

tool="${stage}/appimagetool.AppImage"
asset="appimagetool-${arch}.AppImage"
if [[ -n "${APPIMAGETOOL:-}" ]]; then
    tool="$(realpath "${APPIMAGETOOL}")"
else
    gh release download --repo AppImage/appimagetool continuous --pattern "${asset}" --output "${tool}"
    digest="$(gh api repos/AppImage/appimagetool/releases/tags/continuous \
        --jq ".assets[] | select(.name == \"${asset}\") | .digest")"
    [[ "${digest}" =~ ^sha256:[a-f0-9]{64}$ ]]
    printf '%s  %s\n' "${digest#sha256:}" "${tool}" | sha256sum --check
    chmod 0755 "${tool}"
fi
image="Bwliss-Setup-${arch}.AppImage"
ARCH="${arch}" APPIMAGE_EXTRACT_AND_RUN=1 "${tool}" --no-appstream "${appdir}" "${artifact_stage}/${image}"
mv -fT "${artifact_stage}/${image}" "${output}/${image}"
