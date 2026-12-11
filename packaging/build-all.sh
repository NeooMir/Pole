#!/usr/bin/env bash
set -e

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"

echo "============================================="
echo " Building Pole release packages"
echo "============================================="

if command -v rpmbuild &>/dev/null; then
    "$SCRIPT_DIR/build-rpm.sh"
    echo ""
fi

"$SCRIPT_DIR/build-deb.sh"
echo ""

if [ -f "$SCRIPT_DIR/build-appimage.sh" ]; then
    "$SCRIPT_DIR/build-appimage.sh" || echo "AppImage build skipped"
    echo ""
fi

if [ -f "$SCRIPT_DIR/build-snap.sh" ]; then
    "$SCRIPT_DIR/build-snap.sh" || echo "Snap build skipped"
    echo ""
fi

if [ -f "$SCRIPT_DIR/build-windows.sh" ]; then
    "$SCRIPT_DIR/build-windows.sh" || echo "Windows build skipped"
    echo ""
fi

if [ -f "$SCRIPT_DIR/build-switch-arm64.sh" ] && command -v cargo-zigbuild &>/dev/null && command -v zig &>/dev/null; then
    "$SCRIPT_DIR/build-switch-arm64.sh" || echo "ARM64 Switch build skipped"
    echo ""
fi

if command -v flatpak-builder &>/dev/null; then
    "$SCRIPT_DIR/build-flatpak.sh" || echo "Flatpak build skipped"
else
    echo "Flatpak build skipped (install flatpak-builder)"
fi

echo ""
echo "============================================="
echo " Built packages in dist/:"
echo "============================================="
ls -lh "$SCRIPT_DIR/../dist"
