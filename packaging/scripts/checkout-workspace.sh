#!/usr/bin/env bash
# Check out all 9 component repositories into the Bwliss umbrella workspace.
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

Clones or updates all Bwliss component repositories into the umbrella workspace.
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
    "bwliss-shell:Bwliss-Shell:main"
    "kitwm:kit:master"
)

git_auth_args=()
if [[ -n "${token_env}" && -n "${!token_env:-}" ]]; then
    token_val="${!token_env}"
    if [[ "${source_host}" == "github" ]]; then
        basic="$(printf 'x-access-token:%s' "${token_val}" | base64 -w0)"
        git_auth_args=(-c "http.https://${base_host}/.extraheader=AUTHORIZATION: basic ${basic}")
    else
        git_auth_args=(-c "http.https://${base_host}/.extraheader=AUTHORIZATION: token ${token_val}")
    fi
fi

clone_flags=()
if [[ "${depth}" -gt 0 ]]; then
    clone_flags+=(--depth "${depth}")
fi

for entry in "${repos[@]}"; do
    IFS=':' read -r repo dir branch <<< "${entry}"
    url="https://${base_host}/${org}/${repo}.git"
    target="${root_dir}/${dir}"

    if [[ -d "${target}/.git" ]]; then
        echo "==> updating ${dir} (${repo})"
        git "${git_auth_args[@]}" -C "${target}" fetch origin "${branch}" "${clone_flags[@]}"
        git -C "${target}" checkout -B "${branch}" FETCH_HEAD
    else
        rm -rf "${target}"
        echo "==> cloning ${org}/${repo} -> ${dir}"
        git "${git_auth_args[@]}" clone "${clone_flags[@]}" --branch "${branch}" "${url}" "${target}"
    fi
done
