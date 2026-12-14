#!/usr/bin/env bash

set -e

SOURCE_ROOT="$1"
BUILD_ROOT="$2"
OUTPUT="$3"
BUILDTYPE="$4"
APP_BIN="$5"
CARGO_TARGET="${6:-}"
USE_ZIGBUILD="${7:-false}"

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

export PYO3_USE_ABI3_FORWARD_COMPATIBILITY=1

export PYO3_USE_ABI3_FORWARD_COMPATIBILITY=1

TARGET_SUBDIR=""
if [ -n "$CARGO_TARGET" ]; then
    CARGO_ARGS+=(--target "$CARGO_TARGET")
    # cargo-zigbuild supports glibc suffixes like aarch64-unknown-linux-gnu.2.35,
    # while Cargo writes output artifacts into target/<triple-without-glibc-suffix>/
    TARGET_SUBDIR="${CARGO_TARGET%%.[0-9]*}/"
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

CARGO_CMD="build"
if [ "$USE_ZIGBUILD" = "true" ] || [[ "$CARGO_TARGET" == *.[0-9]* ]]; then
    if ! command -v cargo-zigbuild &>/dev/null; then
        echo "Error: cargo-zigbuild is required for target '$CARGO_TARGET' (install with: cargo install cargo-zigbuild)" >&2
        exit 1
    fi
    CARGO_CMD="zigbuild"
fi

cargo "$CARGO_CMD" "${CARGO_ARGS[@]}"

if [ -f "$CARGO_TARGET_DIR/${TARGET_SUBDIR}$BIN_DIR/${APP_BIN}.exe" ]; then
    SRC_BIN="$CARGO_TARGET_DIR/${TARGET_SUBDIR}$BIN_DIR/${APP_BIN}.exe"
else
    SRC_BIN="$CARGO_TARGET_DIR/${TARGET_SUBDIR}$BIN_DIR/$APP_BIN"
fi

if ! cmp -s "$SRC_BIN" "$OUTPUT"; then
    cp "$SRC_BIN" "$OUTPUT"
fi
