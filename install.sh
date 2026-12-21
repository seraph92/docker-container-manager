#!/bin/sh
set -eu

REPO="seraph92/docker-container-manager"

usage() {
    printf 'Usage: %s [--prefix PATH] [--no-build | --download [TAG]] [--skip-compose]\n' "$0"
    printf '\n'
    printf 'When piped via curl (or run outside the source tree), --download is enabled automatically.\n'
    printf 'If the docker CLI is present without the docker compose plugin, the latest official\n'
    printf 'docker compose CLI plugin is installed into ~/.docker/cli-plugins/docker-compose.\n'
    printf 'Environment variables:\n'
    printf '  DCM_INSTALL_PREFIX   Install prefix (default: $HOME/.local)\n'
    printf '  DCM_VERSION          Release tag to download (default: latest)\n'
    printf '  DCM_COMPOSE_VERSION  docker/compose tag to install if missing (default: latest)\n'
}

detect_target() {
    os=$(uname -s)
    arch=$(uname -m)
    case "${os}:${arch}" in
        Linux:x86_64) printf '%s\n' "x86_64-unknown-linux-musl" ;;
        Linux:aarch64|Linux:arm64) printf '%s\n' "aarch64-unknown-linux-musl" ;;
        Darwin:arm64) printf '%s\n' "aarch64-apple-darwin" ;;
        Darwin:x86_64) printf '%s\n' "x86_64-apple-darwin" ;;
        *)
            printf 'Unsupported platform: %s %s\n' "$os" "$arch" >&2
            exit 1
            ;;
    esac
}

verify_checksum() {
    archive=$1
    sums=$2
    if command -v sha256sum >/dev/null 2>&1; then
        (cd "$(dirname -- "$archive")" && sha256sum -c --ignore-missing "$(basename -- "$sums")")
    elif command -v shasum >/dev/null 2>&1; then
        expected=$(awk -v f="$(basename -- "$archive")" '$2 == f { print $1 }' "$sums")
        [ -n "$expected" ] || {
            printf 'Checksum entry not found for %s\n' "$(basename -- "$archive")" >&2
            return 1
        }
        actual=$(shasum -a 256 "$archive" | awk '{ print $1 }')
        [ "$expected" = "$actual" ] || {
            printf 'Checksum mismatch for %s\n' "$(basename -- "$archive")" >&2
            return 1
        }
    else
        printf 'sha256sum or shasum is required to verify the download.\n' >&2
        return 1
    fi
}

verify_sha256() {
    file=$1
    expected=$2
    if command -v sha256sum >/dev/null 2>&1; then
        actual=$(sha256sum "$file" | awk '{ print $1 }')
    elif command -v shasum >/dev/null 2>&1; then
        actual=$(shasum -a 256 "$file" | awk '{ print $1 }')
    else
        printf 'sha256sum or shasum is required to verify the download.\n' >&2
        return 1
    fi
    [ -n "$expected" ] && [ "$expected" = "$actual" ] || {
        printf 'Checksum mismatch for %s\n' "$(basename -- "$file")" >&2
        return 1
    }
}

ensure_docker_compose() {
    command -v docker >/dev/null 2>&1 || return 0
    if docker compose version >/dev/null 2>&1; then
        return 0
    fi
    if ! command -v curl >/dev/null 2>&1; then
        printf 'Warning: docker compose plugin is missing and curl is unavailable; skipping auto-install.\n' >&2
        return 0
    fi

    os=$(uname -s)
    arch=$(uname -m)
    case "${os}:${arch}" in
        Linux:x86_64) compose_asset="docker-compose-linux-x86_64" ;;
        Linux:aarch64|Linux:arm64) compose_asset="docker-compose-linux-aarch64" ;;
        Darwin:arm64) compose_asset="docker-compose-darwin-aarch64" ;;
        Darwin:x86_64) compose_asset="docker-compose-darwin-x86_64" ;;
        *)
            printf 'Warning: docker compose plugin is missing (unsupported platform: %s %s).\n' "$os" "$arch" >&2
            return 0
            ;;
    esac

    compose_tag=${DCM_COMPOSE_VERSION:-""}
    if [ -z "$compose_tag" ]; then
        compose_tag=$(curl -fsSL "https://api.github.com/repos/docker/compose/releases/latest" \
            | sed -n 's/.*"tag_name"[[:space:]]*:[[:space:]]*"\([^"]*\)".*/\1/p' \
            | head -n 1 || true)
    fi
    if [ -z "$compose_tag" ]; then
        printf 'Warning: failed to determine latest docker compose release tag; skipping auto-install.\n' >&2
        return 0
    fi

    plugin_dir="${DOCKER_CONFIG:-"$HOME/.docker"}/cli-plugins"
    mkdir -p "$plugin_dir"
    compose_tmp=$(mktemp -d)
    trap 'rm -rf "$compose_tmp"' EXIT HUP INT TERM

    printf 'docker compose plugin not found. Installing docker compose %s (%s)...\n' "$compose_tag" "$compose_asset"
    compose_base="https://github.com/docker/compose/releases/download/${compose_tag}"
    if ! curl -fsSL "${compose_base}/${compose_asset}" -o "${compose_tmp}/${compose_asset}" \
        || ! curl -fsSL "${compose_base}/${compose_asset}.sha256" -o "${compose_tmp}/${compose_asset}.sha256"; then
        printf 'Warning: failed to download docker compose %s.\n' "$compose_tag" >&2
        rm -rf "$compose_tmp"
        trap - EXIT HUP INT TERM
        return 0
    fi

    expected=$(awk '{ print $1; exit }' "${compose_tmp}/${compose_asset}.sha256")
    if ! verify_sha256 "${compose_tmp}/${compose_asset}" "$expected"; then
        rm -rf "$compose_tmp"
        trap - EXIT HUP INT TERM
        return 0
    fi

    install -m 0755 "${compose_tmp}/${compose_asset}" "${plugin_dir}/docker-compose"
    rm -rf "$compose_tmp"
    trap - EXIT HUP INT TERM
    if docker compose version >/dev/null 2>&1; then
        printf 'Installed docker compose plugin to %s\n' "${plugin_dir}/docker-compose"
    else
        printf 'Warning: installed %s but docker compose version still failed.\n' "${plugin_dir}/docker-compose" >&2
    fi
}

prefix=${DCM_INSTALL_PREFIX:-"${HOME:?HOME must be set}/.local"}
build=1
no_build=0
download=0
explicit_download=0
skip_compose=0
tag=${DCM_VERSION:-""}

while [ "$#" -gt 0 ]; do
    case "$1" in
        --prefix)
            [ "$#" -ge 2 ] || { usage >&2; exit 2; }
            prefix=$2
            shift 2
            ;;
        --no-build)
            build=0
            no_build=1
            shift
            ;;
        --skip-compose)
            skip_compose=1
            shift
            ;;
        --download)
            download=1
            explicit_download=1
            build=0
            shift
            if [ "$#" -gt 0 ]; then
                case "$1" in
                    -*) ;;
                    *)
                        tag=$1
                        shift
                        ;;
                esac
            fi
            ;;
        -h|--help)
            usage
            exit 0
            ;;
        *)
            usage >&2
            exit 2
            ;;
    esac
done

if [ "$explicit_download" -eq 1 ] && [ "$no_build" -eq 1 ]; then
    printf '%s: --download cannot be combined with --no-build.\n' "$0" >&2
    exit 2
fi

project_dir=""
if [ -f "$0" ]; then
    candidate_dir=$(CDPATH='' cd -- "$(dirname -- "$0")" && pwd)
    if [ -f "$candidate_dir/Cargo.toml" ]; then
        project_dir=$candidate_dir
    fi
fi

if [ "$explicit_download" -eq 0 ] && [ "$no_build" -eq 0 ] && [ -z "$project_dir" ]; then
    download=1
    build=0
fi

install_dir=$prefix/bin
mkdir -p "$install_dir"

if [ "$download" -eq 1 ]; then
    command -v curl >/dev/null 2>&1 || {
        printf 'curl is required for --download.\n' >&2
        exit 1
    }
    target=$(detect_target)
    if [ -z "$tag" ]; then
        tag=$(curl -fsSL "https://api.github.com/repos/${REPO}/releases/latest" \
            | sed -n 's/.*"tag_name"[[:space:]]*:[[:space:]]*"\([^"]*\)".*/\1/p' \
            | head -n 1)
        [ -n "$tag" ] || {
            printf 'Failed to determine latest release tag.\n' >&2
            exit 1
        }
    fi
    printf 'Downloading dcm %s (%s)...\n' "$tag" "$target"
    tmp=$(mktemp -d)
    trap 'rm -rf "$tmp"' EXIT HUP INT TERM
    archive_name="dcm-${tag}-${target}.tar.gz"
    base_url="https://github.com/${REPO}/releases/download/${tag}"
    curl -fsSL "${base_url}/${archive_name}" -o "${tmp}/${archive_name}"
    curl -fsSL "${base_url}/SHA256SUMS.txt" -o "${tmp}/SHA256SUMS.txt"
    verify_checksum "${tmp}/${archive_name}" "${tmp}/SHA256SUMS.txt"
    tar -xzf "${tmp}/${archive_name}" -C "$tmp"
    binary="${tmp}/dcm-${tag}-${target}/dcm"
    [ -f "$binary" ] || {
        printf 'Downloaded archive did not contain dcm binary.\n' >&2
        exit 1
    }
    install -m 0755 "$binary" "$install_dir/dcm"
    rm -rf "$tmp"
    trap - EXIT HUP INT TERM
else
    [ -n "$project_dir" ] || {
        printf 'Cargo.toml not found. Run from the source tree or use --download.\n' >&2
        exit 1
    }
    binary=$project_dir/target/release/dcm
    if [ "$build" -eq 1 ]; then
        command -v cargo >/dev/null 2>&1 || {
            printf 'cargo is required to build dcm.\n' >&2
            exit 1
        }
        cargo build --release --locked --manifest-path "$project_dir/Cargo.toml"
    fi
    [ -f "$binary" ] || {
        printf 'Release binary not found at %s. Run without --no-build.\n' "$binary" >&2
        exit 1
    }
    install -m 0755 "$binary" "$install_dir/dcm"
fi

printf 'Installed dcm to %s\n' "$install_dir/dcm"
if [ "$skip_compose" -eq 0 ]; then
    ensure_docker_compose
fi
case ":${PATH}:" in
    *:"$install_dir":*) ;;
    *) printf 'Add this directory to PATH to run dcm directly: %s\n' "$install_dir" ;;
esac
