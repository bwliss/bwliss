#!/usr/bin/env bash
# Check out all 11 component repositories into the Bwliss umbrella workspace.
set -euo pipefail

script_dir="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
root_dir="$(cd "${script_dir}/../.." && pwd)"

source_host="github"
org="bwliss"
depth="1"
token_env=""

usage() {
    cat <<EOF
Usage: $(basename "$0") [--source github|forgejo] [--org <name>] [--depth <n>] [--token-env <VAR>]

Clones missing Bwliss component repositories into the umbrella workspace.
EOF
}

while [[ $# -gt 0 ]]; do
    case "$1" in
        --source)
            source_host="$2"
            shift 2
            ;;
        --org)
            org="$2"
            shift 2
            ;;
        --depth)
            depth="$2"
            shift 2
            ;;
        --token-env)
            token_env="$2"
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

case "${source_host}" in
    github)
        base_host="github.com"
        ;;
    forgejo)
        base_host="git.buwryy.net"
        ;;
    *)
        echo "unsupported source: ${source_host} (expected github or forgejo)" >&2
        exit 1
        ;;
esac

# repo_name:local_dir:default_branch
repos=(
    "libatomical:libatomical:main"
    "libglint:libglint:main"
    "bwliss-core:bwliss-core:main"
    "libsystematics:libsystematics:main"
    "configure-system:configure-system:main"
    "bwliss-screenshot:bwliss-screenshot:main"
    "bwliss-files:bwliss-files:main"
    "bwliss-greeter:bwliss-greeter:main"
    "bwliss-wallpaper:bwliss-wallpaper:main"
    "bwliss-shell:Bwliss-Shell:main"
    "kitwm:kit:main"
)

if [[ -n "${token_env}" ]]; then
    if [[ -z "${!token_env:-}" ]]; then
        printf 'Set %s to a read-only token for the Bwliss component repositories.\n' "${token_env}" >&2
        exit 1
    fi
    case "${source_host}" in
        github) auth="basic $(printf 'x-access-token:%s' "${!token_env}" | base64 -w0)" ;;
        forgejo) auth="token ${!token_env}" ;;
    esac
    export GIT_CONFIG_COUNT=1
    export GIT_CONFIG_KEY_0="http.https://${base_host}/.extraheader"
    export GIT_CONFIG_VALUE_0="AUTHORIZATION: ${auth}"
fi

clone_flags=()
if [[ "${depth}" -gt 0 ]]; then
    clone_flags+=(--depth "${depth}")
fi

for entry in "${repos[@]}"; do
    IFS=':' read -r repo dir branch <<< "${entry}"
    url="https://${base_host}/${org}/${repo}.git"
    target="${root_dir}/${dir}"

    if [[ -e "${target}/.git" ]]; then
        echo "==> keeping existing checkout ${dir}"
        continue
    fi
    if [[ -e "${target}" || -L "${target}" ]]; then
        printf 'Cannot clone %s: %s already exists.\n' "${repo}" "${target}" >&2
        exit 1
    fi
    echo "==> cloning ${org}/${repo} -> ${dir}"
    git clone "${clone_flags[@]}" --branch "${branch}" "${url}" "${target}"
done
