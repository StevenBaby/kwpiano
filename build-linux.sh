#!/usr/bin/env bash
# Build a Linux release binary into dist/kwpiano-v<version> and dist/kwpiano-latest.
# Use --fast for local iteration: builds the fast profile and only updates dist/kwpiano-latest.
set -euo pipefail

cd "$(dirname "$0")"

fast=0
for arg in "$@"; do
    case "$arg" in
        --fast) fast=1 ;;
        -h|--help)
            echo "Usage: ./build-linux.sh [--fast]"
            exit 0
            ;;
        *)
            echo "unknown option: $arg" >&2
            echo "Usage: ./build-linux.sh [--fast]" >&2
            exit 2
            ;;
    esac
done

version="$(awk -F'"' '/^[[:space:]]*version = "/ { print $2; exit }' Cargo.toml)"
if [ -z "$version" ]; then
    echo "cannot read kwpiano version from Cargo.toml" >&2
    exit 1
fi

cargo_bin="${CARGO:-cargo}"

if [ "$fast" -eq 1 ]; then
    "$cargo_bin" build --profile fast
    mkdir -p dist
    cp target/fast/kwpiano dist/kwpiano-latest
    chmod +x dist/kwpiano-latest
    echo "fast-built dist/kwpiano-latest (v$version; profile fast; versioned binary untouched)"
    exit 0
fi

"$cargo_bin" build --release
mkdir -p dist
cp target/release/kwpiano "dist/kwpiano-v$version"
cp target/release/kwpiano dist/kwpiano-latest
chmod +x "dist/kwpiano-v$version" dist/kwpiano-latest
echo "built dist/kwpiano-v$version and dist/kwpiano-latest"
