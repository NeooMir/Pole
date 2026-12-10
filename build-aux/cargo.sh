#!/usr/bin/env bash

set -e

SOURCE_ROOT="$1"
BUILD_ROOT="$2"
OUTPUT="$3"
BUILDTYPE="$4"
APP_BIN="$5"

export CARGO_TARGET_DIR="$BUILD_ROOT/target"

CARGO_ARGS=(--manifest-path "$SOURCE_ROOT/Cargo.toml" --target-dir "$CARGO_TARGET_DIR")

# If Flatpak cargo vendor directory exists, use offline vendored builds
if [ -f "$SOURCE_ROOT/cargo/config.toml" ]; then
    export CARGO_HOME="$SOURCE_ROOT/cargo"
    CARGO_ARGS+=(--offline)
elif [ -d "$SOURCE_ROOT/cargo-home" ]; then
    export CARGO_HOME="$SOURCE_ROOT/cargo-home"
elif [ -n "$CARGO_HOME" ]; then
    export CARGO_HOME="$CARGO_HOME"
fi

case "$BUILDTYPE" in
    release|debugoptimized|minsize)
        CARGO_ARGS+=(--release)
        BIN_DIR="release"
        ;;
    *)
        BIN_DIR="debug"
        ;;
esac

cargo build "${CARGO_ARGS[@]}"

if [ -f "$CARGO_TARGET_DIR/$BIN_DIR/${APP_BIN}.exe" ]; then
    SRC_BIN="$CARGO_TARGET_DIR/$BIN_DIR/${APP_BIN}.exe"
else
    SRC_BIN="$CARGO_TARGET_DIR/$BIN_DIR/$APP_BIN"
fi

if ! cmp -s "$SRC_BIN" "$OUTPUT"; then
    cp "$SRC_BIN" "$OUTPUT"
fi
