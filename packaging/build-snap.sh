#!/usr/bin/env bash
set -e

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
ROOT_DIR="$(cd "$SCRIPT_DIR/.." && pwd)"
DIST_DIR="$ROOT_DIR/dist"
VERSION="1.4.0"
ARCH="amd64"
OUT_SNAP="$DIST_DIR/pole_${VERSION}_${ARCH}.snap"

mkdir -p "$DIST_DIR"

echo "============================================="
echo " Building Pole Snap package ($VERSION)"
echo "============================================="

if command -v snapcraft &>/dev/null; then
    echo "==> snapcraft found, running snapcraft pack..."
    (cd "$ROOT_DIR" && snapcraft pack --output "$OUT_SNAP")
    ls -lh "$OUT_SNAP"
    exit 0
fi

if ! command -v snap &>/dev/null; then
    echo "Error: neither snapcraft nor snap is installed."
    exit 1
fi

echo "==> snapcraft not installed; staging Snap package with 'snap pack'..."
echo "==> Building Pole release binary..."
cargo build --release --manifest-path "$ROOT_DIR/Cargo.toml"

WORK_DIR="/tmp/pole-snap-build"
rm -rf "$WORK_DIR"
mkdir -p "$WORK_DIR/meta/gui"
mkdir -p "$WORK_DIR/bin"
mkdir -p "$WORK_DIR/usr/bin"
mkdir -p "$WORK_DIR/usr/lib"
mkdir -p "$WORK_DIR/usr/share/applications"
mkdir -p "$WORK_DIR/usr/share/metainfo"
mkdir -p "$WORK_DIR/usr/share/icons/hicolor/scalable/apps"
mkdir -p "$WORK_DIR/usr/share/icons/hicolor/symbolic/apps"
mkdir -p "$WORK_DIR/usr/share/pole/python"
mkdir -p "$WORK_DIR/usr/share/neomir/plugins/turtle"
mkdir -p "$WORK_DIR/usr/share/licenses/pole"

install -m 755 "$ROOT_DIR/target/release/pole" "$WORK_DIR/usr/bin/pole"
install -m 644 "$ROOT_DIR/data/io.github.NeooMir.Pole.desktop.in" "$WORK_DIR/meta/gui/io.github.NeooMir.Pole.desktop"
install -m 644 "$ROOT_DIR/data/io.github.NeooMir.Pole.desktop.in" "$WORK_DIR/usr/share/applications/io.github.NeooMir.Pole.desktop"
install -m 644 "$ROOT_DIR/data/io.github.NeooMir.Pole.metainfo.xml.in" "$WORK_DIR/usr/share/metainfo/io.github.NeooMir.Pole.metainfo.xml"
install -m 644 "$ROOT_DIR/data/icons/hicolor/scalable/apps/io.github.NeooMir.Pole.svg" "$WORK_DIR/meta/gui/icon.svg"
install -m 644 "$ROOT_DIR/data/icons/hicolor/scalable/apps/io.github.NeooMir.Pole.svg" "$WORK_DIR/usr/share/icons/hicolor/scalable/apps/"
install -m 644 "$ROOT_DIR/data/icons/hicolor/symbolic/apps/io.github.NeooMir.Pole-symbolic.svg" "$WORK_DIR/usr/share/icons/hicolor/symbolic/apps/"
install -m 644 "$ROOT_DIR/LICENSE" "$WORK_DIR/usr/share/licenses/pole/LICENSE"

ldd "$ROOT_DIR/target/release/pole" | awk '/=> \// {print $3}' | while read -r lib; do
    base=$(basename "$lib")
    case "$base" in
        ld-linux*|libc.so*|libm.so*|libdl.so*|librt.so*|libpthread.so*|libresolv.so*|libutil.so*|\
        libstdc++.so*|libgcc_s.so*|libGL*.so*|libEGL*.so*|libGLES*.so*|libvulkan.so*|libdrm*.so*)
            ;;
        *)
            cp -Ln "$lib" "$WORK_DIR/usr/lib/" 2>/dev/null || true
            ;;
    esac
done

if [ -d "$ROOT_DIR/python/pypole" ]; then
    cp -r "$ROOT_DIR/python/pypole" "$WORK_DIR/usr/share/pole/python/pypole"
    cp -r "$ROOT_DIR/python/pypole" "$WORK_DIR/usr/share/pole/python/pole"
fi
if [ -f "$ROOT_DIR/plugins/turtle/plugin.json" ]; then
    install -m 644 "$ROOT_DIR/plugins/turtle/plugin.json" "$WORK_DIR/usr/share/neomir/plugins/turtle/plugin.json"
fi

sed -i 's|^Icon=.*|Icon=${SNAP}/meta/gui/icon.svg|' "$WORK_DIR/meta/gui/io.github.NeooMir.Pole.desktop"

cat << 'EOF' > "$WORK_DIR/bin/pole-launch"
#!/usr/bin/env bash
export LD_LIBRARY_PATH="${SNAP}/usr/lib:${LD_LIBRARY_PATH:-}"
export XDG_DATA_DIRS="${SNAP}/usr/share:${XDG_DATA_DIRS:-/usr/local/share:/usr/share}"
export PYTHONPATH="${SNAP}/usr/share/pole/python:${PYTHONPATH:-}"
exec "${SNAP}/usr/bin/pole" "$@"
EOF
chmod 755 "$WORK_DIR/bin/pole-launch"

cat << EOF > "$WORK_DIR/meta/snap.yaml"
name: pole
version: '${VERSION}'
summary: Educational programming environment for KuMir with Robot and Turtle performers
description: |
  Pole (NeoMir) is a modern educational programming environment compatible with
  KuMir and Python / Jupyter, featuring Robot and Turtle performers, visual blocks,
  and plugin keybindings, built with Rust, GTK4, and Libadwaita.
architectures:
  - ${ARCH}
base: core24
grade: stable
confinement: strict
apps:
  pole:
    command: bin/pole-launch
    plugs:
      - home
      - network
      - desktop
      - desktop-legacy
      - wayland
      - x11
      - opengl
EOF

echo "==> Packing Snap archive..."
rm -f "$OUT_SNAP"
snap pack --filename="$(basename "$OUT_SNAP")" "$WORK_DIR" "$DIST_DIR"

echo "==> Snap package created successfully:"
ls -lh "$OUT_SNAP"
