#!/usr/bin/env bash
set -e

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
ROOT_DIR="$(cd "$SCRIPT_DIR/.." && pwd)"
DIST_DIR="$ROOT_DIR/dist"
VERSION="1.4.0"
ARCH="x86_64"
APPDIR="/tmp/pole-appimage-build/Pole.AppDir"
OUT_APPIMAGE="$DIST_DIR/Pole-${VERSION}-${ARCH}.AppImage"

mkdir -p "$DIST_DIR"

echo "============================================="
echo " Building Pole AppImage ($VERSION)"
echo "============================================="

echo "==> Building Pole release binary..."
cargo build --release --manifest-path "$ROOT_DIR/Cargo.toml"
BIN_PATH="$ROOT_DIR/target/release/pole"

rm -rf "/tmp/pole-appimage-build"
mkdir -p "$APPDIR/usr/bin"
mkdir -p "$APPDIR/usr/lib"
mkdir -p "$APPDIR/usr/share/applications"
mkdir -p "$APPDIR/usr/share/metainfo"
mkdir -p "$APPDIR/usr/share/icons/hicolor/scalable/apps"
mkdir -p "$APPDIR/usr/share/icons/hicolor/symbolic/apps"
mkdir -p "$APPDIR/usr/share/pole/python"
mkdir -p "$APPDIR/usr/share/neomir/plugins/turtle"
mkdir -p "$APPDIR/usr/share/licenses/pole"

install -m 755 "$BIN_PATH" "$APPDIR/usr/bin/pole"
install -m 644 "$ROOT_DIR/data/io.github.NeooMir.Pole.desktop.in" "$APPDIR/io.github.NeooMir.Pole.desktop"
install -m 644 "$ROOT_DIR/data/io.github.NeooMir.Pole.desktop.in" "$APPDIR/usr/share/applications/io.github.NeooMir.Pole.desktop"
install -m 644 "$ROOT_DIR/data/io.github.NeooMir.Pole.metainfo.xml.in" "$APPDIR/usr/share/metainfo/io.github.NeooMir.Pole.metainfo.xml"
install -m 644 "$ROOT_DIR/data/icons/hicolor/scalable/apps/io.github.NeooMir.Pole.svg" "$APPDIR/io.github.NeooMir.Pole.svg"
install -m 644 "$ROOT_DIR/data/icons/hicolor/scalable/apps/io.github.NeooMir.Pole.svg" "$APPDIR/.DirIcon"
install -m 644 "$ROOT_DIR/data/icons/hicolor/scalable/apps/io.github.NeooMir.Pole.svg" "$APPDIR/usr/share/icons/hicolor/scalable/apps/"
install -m 644 "$ROOT_DIR/data/icons/hicolor/symbolic/apps/io.github.NeooMir.Pole-symbolic.svg" "$APPDIR/usr/share/icons/hicolor/symbolic/apps/"
install -m 644 "$ROOT_DIR/LICENSE" "$APPDIR/usr/share/licenses/pole/LICENSE"

if [ -d "$ROOT_DIR/python/pypole" ]; then
    cp -r "$ROOT_DIR/python/pypole" "$APPDIR/usr/share/pole/python/pypole"
    cp -r "$ROOT_DIR/python/pypole" "$APPDIR/usr/share/pole/python/pole"
fi
if [ -f "$ROOT_DIR/plugins/turtle/plugin.json" ]; then
    install -m 644 "$ROOT_DIR/plugins/turtle/plugin.json" "$APPDIR/usr/share/neomir/plugins/turtle/plugin.json"
fi

# Bundle non-core GTK4/Adwaita shared libraries for portability across distros
is_excluded_lib() {
    case "$1" in
        ld-linux*|libc.so*|libm.so*|libdl.so*|librt.so*|libpthread.so*|libresolv.so*|libutil.so*|\
        libstdc++.so*|libgcc_s.so*|libGL*.so*|libEGL*.so*|libGLES*.so*|libvulkan.so*|libdrm*.so*|\
        libgbm.so*|libwayland-*.so*|libX11*.so*|libXau.so*|libXdmcp.so*|libxcb*.so*|libXext.so*|\
        libXi.so*|libXrender.so*|libXfixes.so*|libXcursor.so*|libXdamage.so*|libXrandr.so*|\
        libXinerama.so*|libexpat.so*|libfontconfig.so*|libfreetype.so*|libdbus-1.so*|libsystemd.so*|\
        libgmp.so*|libgpg-error.so*|libz.so*|libselinux.so*|libmount.so*|libblkid.so*)
            return 0
            ;;
        *)
            return 1
            ;;
    esac
}

echo "==> Bundling GTK4 / Libadwaita runtime shared libraries..."
ldd "$BIN_PATH" | awk '/=> \// {print $3}' | while read -r lib; do
    base=$(basename "$lib")
    if ! is_excluded_lib "$base"; then
        cp -Ln "$lib" "$APPDIR/usr/lib/" 2>/dev/null || true
    fi
done

cat << 'EOF' > "$APPDIR/AppRun"
#!/usr/bin/env bash
HERE="$(dirname "$(readlink -f "${0}")")"
export PATH="${HERE}/usr/bin:${PATH}"
export LD_LIBRARY_PATH="${HERE}/usr/lib:${LD_LIBRARY_PATH:-}"
export XDG_DATA_DIRS="${HERE}/usr/share:${XDG_DATA_DIRS:-/usr/local/share:/usr/share}"
export PYTHONPATH="${HERE}/usr/share/pole/python:${PYTHONPATH:-}"
exec "${HERE}/usr/bin/pole" "$@"
EOF
chmod 755 "$APPDIR/AppRun"

rm -f "$OUT_APPIMAGE"

if command -v appimagetool &>/dev/null; then
    ARCH="$ARCH" appimagetool --no-appstream "$APPDIR" "$OUT_APPIMAGE"
else
    APPIMAGETOOL_BIN="/tmp/appimagetool-x86_64.AppImage"
    if [ ! -x "$APPIMAGETOOL_BIN" ]; then
        echo "==> Downloading appimagetool..."
        curl -fL "https://github.com/AppImage/appimagetool/releases/download/continuous/appimagetool-x86_64.AppImage" -o "$APPIMAGETOOL_BIN"
        chmod +x "$APPIMAGETOOL_BIN"
    fi
    ARCH="$ARCH" APPIMAGE_EXTRACT_AND_RUN=1 "$APPIMAGETOOL_BIN" --no-appstream "$APPDIR" "$OUT_APPIMAGE"
fi

chmod +x "$OUT_APPIMAGE"
echo "==> AppImage created successfully:"
ls -lh "$OUT_APPIMAGE"
