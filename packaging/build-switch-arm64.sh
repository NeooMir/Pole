#!/usr/bin/env bash

set -e

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
ROOT_DIR="$(cd "$SCRIPT_DIR/.." && pwd)"
DIST_DIR="$ROOT_DIR/dist"

PACKAGE_NAME="pole"
VERSION="1.4.0"
RUST_BASE_TARGET="aarch64-unknown-linux-gnu"

SYSROOT="${POLE_ARM64_SYSROOT:-/tmp/arm64-sysroot}"
RPM_CACHE_DIR="${POLE_ARM64_RPM_CACHE:-/tmp/arm64-rpms}"
DNF_CACHE_DIR="${POLE_ARM64_DNF_CACHE:-/tmp/dnf-arm64-cache}"
BUILD_DIR="/tmp/pole-meson-arm64"
STAGE_DIR="/tmp/pole-arm64-stage"
DEB_WORK_DIR="/tmp/pole-arm64-deb-work"
TAR_WORK_DIR="/tmp/pole-arm64-tar-work"
RPM_TOPDIR="/tmp/pole-arm64-rpm-topdir"
RPM_BUILDROOT="/tmp/pole-arm64-rpm-buildroot"

echo "============================================================"
echo " Building Pole $VERSION for ARM64 (Nintendo Switch Linux)"
echo "============================================================"

for tool in meson ninja cargo rustup zig cargo-zigbuild llvm-ar llvm-strip; do
    if ! command -v "$tool" &>/dev/null; then
        echo "Error: required tool '$tool' not found in PATH." >&2
        exit 1
    fi
done

if ! rustup target list --installed | grep -qx "$RUST_BASE_TARGET"; then
    echo "==> Installing Rust target $RUST_BASE_TARGET..."
    rustup target add "$RUST_BASE_TARGET"
fi

# Prepare ARM64 GTK4 + Libadwaita sysroot if not already present
if [ ! -f "$SYSROOT/usr/lib64/pkgconfig/gtk4.pc" ] && [ ! -f "$SYSROOT/usr/lib/aarch64-linux-gnu/pkgconfig/gtk4.pc" ]; then
    if ! command -v dnf5 &>/dev/null; then
        echo "Error: ARM64 sysroot not found at '$SYSROOT' and dnf5 is unavailable." >&2
        echo "Set POLE_ARM64_SYSROOT to an existing aarch64 sysroot with GTK4 & Libadwaita headers." >&2
        exit 1
    fi

    echo "==> Preparing ARM64 GTK4/Libadwaita sysroot at $SYSROOT..."
    mkdir -p "$SYSROOT/usr"/{bin,lib,lib64,include,share} "$RPM_CACHE_DIR" "$DNF_CACHE_DIR"
    ln -sfn usr/bin "$SYSROOT/bin"
    ln -sfn usr/lib "$SYSROOT/lib"
    ln -sfn usr/lib64 "$SYSROOT/lib64"

    dnf5 download \
        --forcearch=aarch64 \
        --resolve \
        --destdir="$RPM_CACHE_DIR" \
        --installroot="$SYSROOT" \
        --use-host-config \
        --disablerepo='*' \
        --enablerepo=fedora \
        --enablerepo=updates \
        --setopt=cachedir="$DNF_CACHE_DIR" \
        --setopt=gpgcheck=0 \
        gtk4-devel libadwaita-devel

    echo "==> Extracting ARM64 sysroot RPMs..."
    shopt -s nullglob
    for rpm_pkg in "$RPM_CACHE_DIR"/*.rpm; do
        case "$(basename "$rpm_pkg")" in
            filesystem-*) continue ;;
        esac
        rpm2cpio "$rpm_pkg" | (cd "$SYSROOT" && cpio -idmu --no-absolute-filenames --quiet) || true
        chmod -R u+w "$SYSROOT"
    done
    shopt -u nullglob
fi

PKG_LIBDIR=""
RUST_LIB_FLAGS=""
for dir in "$SYSROOT/usr/lib64/pkgconfig" "$SYSROOT/usr/lib/aarch64-linux-gnu/pkgconfig" "$SYSROOT/usr/lib/pkgconfig" "$SYSROOT/usr/share/pkgconfig"; do
    if [ -d "$dir" ]; then
        PKG_LIBDIR="${PKG_LIBDIR:+$PKG_LIBDIR:}$dir"
    fi
done
for dir in "$SYSROOT/usr/lib64" "$SYSROOT/usr/lib/aarch64-linux-gnu" "$SYSROOT/usr/lib"; do
    if [ -d "$dir" ]; then
        RUST_LIB_FLAGS="${RUST_LIB_FLAGS:+$RUST_LIB_FLAGS }-L $dir"
    fi
done

export PKG_CONFIG_ALLOW_CROSS=1
export PKG_CONFIG_SYSROOT_DIR="$SYSROOT"
export PKG_CONFIG_LIBDIR="$PKG_LIBDIR"
export RUSTFLAGS="${RUSTFLAGS:+$RUSTFLAGS }$RUST_LIB_FLAGS"

echo "==> Configuring Meson ARM64 cross-build (Nintendo Switch Cortex-A57)..."
rm -rf "$BUILD_DIR" "$STAGE_DIR"
meson setup "$BUILD_DIR" \
    --cross-file "$SCRIPT_DIR/cross-aarch64-switch.meson" \
    --prefix=/usr \
    --buildtype=release

echo "==> Compiling Pole for aarch64..."
meson compile -C "$BUILD_DIR"

echo "==> Running cross-build validation tests..."
meson test -C "$BUILD_DIR"

echo "==> Installing staged root to $STAGE_DIR..."
DESTDIR="$STAGE_DIR" meson install -C "$BUILD_DIR" --no-rebuild

POLE_ARM64_BIN="$STAGE_DIR/usr/bin/pole"
echo "==> Inspecting target binary:"
FILE_INFO="$(file "$POLE_ARM64_BIN")"
echo "    $FILE_INFO"
if ! echo "$FILE_INFO" | grep -q "ARM aarch64"; then
    echo "Error: expected ARM aarch64 ELF binary, got: $FILE_INFO" >&2
    exit 1
fi

mkdir -p "$DIST_DIR"

# 1. Build ARM64 DEB package (Switchroot L4T Ubuntu 22.04/24.04 & Debian ARM64)
echo "==> Packaging ARM64 DEB (Switchroot L4T Ubuntu / Debian ARM64)..."
rm -rf "$DEB_WORK_DIR"
mkdir -p "$DEB_WORK_DIR/pkg/DEBIAN"
cp -a "$STAGE_DIR/usr" "$DEB_WORK_DIR/pkg/"
mkdir -p "$DEB_WORK_DIR/pkg/usr/share/doc/pole"
install -m 644 "$ROOT_DIR/LICENSE" "$DEB_WORK_DIR/pkg/usr/share/doc/pole/copyright"

INSTALLED_SIZE=$(du -sk "$DEB_WORK_DIR/pkg/usr" | cut -f1)
cat << EOF > "$DEB_WORK_DIR/pkg/DEBIAN/control"
Package: ${PACKAGE_NAME}
Version: ${VERSION}
Section: education
Priority: optional
Architecture: arm64
Installed-Size: ${INSTALLED_SIZE}
Maintainer: NeoMir Team <https://github.com/NeooMir/Pole>
Depends: libc6 (>= 2.34), libgtk-4-1 (>= 4.10), libadwaita-1-0 (>= 1.5), python3
Homepage: https://github.com/NeooMir/Pole
Description: Educational programming environment for KuMir with Robot performer (ARM64 / Switchroot)
 Pole (NeoMir) is a modern KuMir-compatible educational IDE written in Rust with GTK4 and Libadwaita.
 Built for ARM64 Linux including Nintendo Switch (Switchroot L4T Ubuntu/Fedora/Arch ARM).
EOF

echo "2.0" > "$DEB_WORK_DIR/debian-binary"
tar -czf "$DEB_WORK_DIR/control.tar.gz" -C "$DEB_WORK_DIR/pkg/DEBIAN" .
tar -czf "$DEB_WORK_DIR/data.tar.gz" -C "$DEB_WORK_DIR/pkg" --exclude='./DEBIAN' .

DEB_FILE="$DIST_DIR/${PACKAGE_NAME}_${VERSION}_arm64.deb"
rm -f "$DEB_FILE"
ar rcs "$DEB_FILE" "$DEB_WORK_DIR/debian-binary" "$DEB_WORK_DIR/control.tar.gz" "$DEB_WORK_DIR/data.tar.gz"

# 2. Build Portable ARM64 Switch Linux tar.gz bundle
echo "==> Packaging portable Nintendo Switch ARM64 tarball..."
rm -rf "$TAR_WORK_DIR"
BUNDLE_ROOT="$TAR_WORK_DIR/pole-${VERSION}-linux-aarch64"
mkdir -p "$BUNDLE_ROOT"
cp -a "$STAGE_DIR/usr" "$BUNDLE_ROOT/"
cp "$ROOT_DIR/LICENSE" "$BUNDLE_ROOT/"

cat << 'EOF' > "$BUNDLE_ROOT/pole-switch.sh"
#!/usr/bin/env bash
set -e
HERE="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
export XDG_DATA_DIRS="$HERE/usr/share:${XDG_DATA_DIRS:-/usr/local/share:/usr/share}"
export POLE_PYTHON_PATH="$HERE/usr/share/pole/python"
# Prefer OpenGL GSK renderer on Tegra X1 if user has not overridden GSK_RENDERER
export GSK_RENDERER="${GSK_RENDERER:-gl}"
exec "$HERE/usr/bin/pole" "$@"
EOF
chmod +x "$BUNDLE_ROOT/pole-switch.sh"

cat << 'EOF' > "$BUNDLE_ROOT/install-switch.sh"
#!/usr/bin/env bash
set -e
HERE="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
PREFIX="${1:-/usr}"
if [ "$PREFIX" = "/usr" ] && [ "$(id -u)" -ne 0 ]; then
    echo "Installing to /usr requires sudo (or pass ~/.local as prefix: ./install-switch.sh ~/.local)"
    exec sudo cp -a "$HERE/usr/"* /usr/
fi
mkdir -p "$PREFIX"
cp -a "$HERE/usr/"* "$PREFIX/"
command -v gtk4-update-icon-cache &>/dev/null && gtk4-update-icon-cache -q -t -f "$PREFIX/share/icons/hicolor" || true
command -v update-desktop-database &>/dev/null && update-desktop-database -q "$PREFIX/share/applications" || true
echo "Pole installed to $PREFIX!"
EOF
chmod +x "$BUNDLE_ROOT/install-switch.sh"

cat << 'EOF' > "$BUNDLE_ROOT/README-SWITCH.txt"
Pole 1.4.0 — ARM64 Linux / Nintendo Switch (Switchroot L4T)
============================================================

Requirements on Nintendo Switch (Switchroot Ubuntu L4T / Fedora ARM64 / Arch ARM):
  - GTK 4 (>= 4.10)
  - Libadwaita (>= 1.5)
  - Python 3 (optional, for Python & Jupyter scripts)

Quick run without installing:
  ./pole-switch.sh

Install system-wide:
  ./install-switch.sh

Install for current user only:
  ./install-switch.sh ~/.local

Ubuntu L4T dependencies (if installing from tarball):
  sudo apt update && sudo apt install -y libgtk-4-1 libadwaita-1-0 python3

Tip for Tegra X1 GPU (Switch):
  If GTK4 shows rendering glitches under Wayland/X11, run with:
    GSK_RENDERER=gl pole
EOF

TAR_FILE="$DIST_DIR/${PACKAGE_NAME}-${VERSION}-linux-aarch64.tar.gz"
rm -f "$TAR_FILE"
tar -czf "$TAR_FILE" -C "$TAR_WORK_DIR" "pole-${VERSION}-linux-aarch64"

# 3. Build aarch64 RPM package (Switchroot Fedora ARM64 / RHEL ARM64)
if command -v rpmbuild &>/dev/null; then
    echo "==> Packaging ARM64 RPM (Fedora ARM64)..."
    rm -rf "$RPM_TOPDIR" "$RPM_BUILDROOT"
    mkdir -p "$RPM_TOPDIR"/{BUILD,RPMS,SOURCES,SPECS,SRPMS}
    cp "$SCRIPT_DIR/pole.spec" "$RPM_TOPDIR/SPECS/pole.spec"
    rpmbuild --target aarch64 \
        --define "_topdir $RPM_TOPDIR" \
        --define "_project_root $ROOT_DIR" \
        --define "_pole_bin $POLE_ARM64_BIN" \
        --define "__strip llvm-strip" \
        --buildroot "$RPM_BUILDROOT" \
        --nodeps \
        -bb "$RPM_TOPDIR/SPECS/pole.spec"
    ARM_RPM_FILE=$(find "$RPM_TOPDIR/RPMS" -name "*.rpm" | head -n 1)
    if [ -n "$ARM_RPM_FILE" ]; then
        cp "$ARM_RPM_FILE" "$DIST_DIR/"
    fi
fi

echo ""
echo "============================================================"
echo " ARM64 / Nintendo Switch build complete! Artifacts in dist/:"
echo "============================================================"
ls -lh "$DEB_FILE" "$TAR_FILE" "$DIST_DIR"/*aarch64*.rpm 2>/dev/null || ls -lh "$DEB_FILE" "$TAR_FILE"
