#!/bin/sh
set -eu

usage() {
    printf 'Usage: %s [--prefix PATH] [--no-build]\n' "$0"
}

prefix=${DCM_INSTALL_PREFIX:-"${HOME:?HOME must be set}/.local"}
build=1

while [ "$#" -gt 0 ]; do
    case "$1" in
        --prefix)
            [ "$#" -ge 2 ] || { usage >&2; exit 2; }
            prefix=$2
            shift 2
            ;;
        --no-build)
            build=0
            shift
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

project_dir=$(CDPATH= cd -- "$(dirname -- "$0")" && pwd)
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

install_dir=$prefix/bin
mkdir -p "$install_dir"
install -m 0755 "$binary" "$install_dir/dcm"
printf 'Installed dcm to %s\n' "$install_dir/dcm"
case ":${PATH}:" in
    *:"$install_dir":*) ;;
    *) printf 'Add this directory to PATH to run dcm directly: %s\n' "$install_dir" ;;
esac
