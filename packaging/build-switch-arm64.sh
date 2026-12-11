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
NOBLE_DEB_CACHE="${POLE_ARM64_NOBLE_DEBS:-/tmp/arm64-noble-debs}"
NOBLE_LIB_DIR="${POLE_ARM64_RUNTIME_LIBS:-/tmp/arm64-noble-libs}"
BUILD_DIR="/tmp/pole-meson-arm64"
STAGE_DIR="/tmp/pole-arm64-stage"
DEB_WORK_DIR="/tmp/pole-arm64-deb-work"
TAR_WORK_DIR="/tmp/pole-arm64-tar-work"
RPM_TOPDIR="/tmp/pole-arm64-rpm-topdir"
RPM_BUILDROOT="/tmp/pole-arm64-rpm-buildroot"
APPIMAGE_WORK_DIR="/tmp/pole-arm64-appimage-build"
SNAP_WORK_DIR="/tmp/pole-arm64-snap-build"

echo "============================================================"
echo " Building Pole $VERSION for ARM64 (Nintendo Switch Linux)"
echo "============================================================"

for tool in meson ninja cargo rustup zig cargo-zigbuild llvm-ar llvm-strip llvm-readelf; do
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

# Helper: prepare Ubuntu 24.04 (Noble, glibc 2.39 / core24 compatible) ARM64 runtime libs
# for self-contained AppImage & Snap bundles, and resolve transitive DT_NEEDED libs.
prepare_noble_arm64_runtime_libs() {
    if [ ! -f "$NOBLE_LIB_DIR/libadwaita-1.so.0" ] || [ ! -f "$NOBLE_LIB_DIR/libgtk-4.so.1" ]; then
        echo "==> Fetching Ubuntu 24.04 (noble) arm64 GTK4/Libadwaita runtime libraries (core24 ABI)..."
        mkdir -p "$NOBLE_DEB_CACHE" "$NOBLE_LIB_DIR"
        python3 - "$NOBLE_DEB_CACHE" "$NOBLE_LIB_DIR" << 'PYEOF'
import sys, os, re, lzma, urllib.request, subprocess, shutil, tempfile

deb_cache, out_dir = sys.argv[1], sys.argv[2]
base_url = "http://ports.ubuntu.com/ubuntu-ports"
idx_file = os.path.join(deb_cache, "noble-arm64-Packages.xz")
if not os.path.exists(idx_file):
    urllib.request.urlretrieve(f"{base_url}/dists/noble/main/binary-arm64/Packages.xz", idx_file)

with lzma.open(idx_file, "rt", encoding="utf-8", errors="replace") as f:
    text = f.read()

pkgs = {}
for block in text.strip().split("\n\n"):
    pkg = {}
    for line in block.splitlines():
        if ":" in line and not line.startswith(" "):
            k, v = line.split(":", 1)
            pkg[k] = v.strip()
    if "Package" in pkg:
        pkgs[pkg["Package"]] = pkg

skip = {
    "libc6", "libstdc++6", "libgcc-s1", "zlib1g", "libexpat1", "libfontconfig1",
    "libfreetype6", "libdbus-1-3", "libsystemd0", "libwayland-client0",
    "libwayland-egl1", "libwayland-cursor0", "libx11-6", "libxau6", "libxdmcp6",
    "libxcb1", "libxcb-render0", "libxcb-shm0", "libxext6", "libxi6",
    "libxrender1", "libxfixes3", "libxcursor1", "libxdamage1", "libxrandr2",
    "libxinerama1", "libgl1", "libegl1", "libgles2", "libvulkan1", "libdrm2",
    "libgbm1", "libmount1", "libblkid1", "libselinux1", "libgmp10", "libgpg-error0",
    "adwaita-icon-theme", "hicolor-icon-theme", "shared-mime-info",
    "libgtk-4-common", "libgtk-4-bin", "iso-codes", "librsvg2-common",
    "libgtk-4-media-gstreamer", "xdg-desktop-portal", "gsettings-desktop-schemas",
    "dconf-gsettings-backend", "sensible-utils", "tzdata", "gcc-14-base",
    "fontconfig", "fontconfig-config", "fonts-dejavu-core", "fonts-dejavu-mono",
    "xkb-data", "libgdk-pixbuf2.0-common", "libthai-data", "libavahi-common-data",
}

queue = ["libadwaita-1-0", "libgtk-4-1"]
seen = set()
selected = []
while queue:
    p = queue.pop(0)
    if p in seen or p in skip or p not in pkgs:
        continue
    seen.add(p)
    selected.append((p, pkgs[p]["Filename"]))
    for item in pkgs[p].get("Depends", "").split(","):
        alt = item.split("|")[0].strip()
        name = re.split(r"[\s(:]", alt)[0]
        if name and name not in seen and name not in skip:
            queue.append(name)

for name, rel_url in selected:
    deb_path = os.path.join(deb_cache, os.path.basename(rel_url))
    if not os.path.exists(deb_path):
        urllib.request.urlretrieve(f"{base_url}/{rel_url}", deb_path)
    with tempfile.TemporaryDirectory() as tmpd:
        subprocess.run(["ar", "x", deb_path], cwd=tmpd, check=True)
        for cand in os.listdir(tmpd):
            if cand.startswith("data.tar"):
                subprocess.run(["tar", "-xf", cand, "-C", tmpd], cwd=tmpd, check=True)
                for sub in ["usr/lib/aarch64-linux-gnu", "lib/aarch64-linux-gnu", "usr/lib"]:
                    libdir = os.path.join(tmpd, sub)
                    if os.path.isdir(libdir):
                        for fn in os.listdir(libdir):
                            if ".so" in fn:
                                src = os.path.join(libdir, fn)
                                if os.path.isfile(src) or os.path.islink(src):
                                    # Dereference symlink targets cleanly or keep link
                                    dst = os.path.join(out_dir, fn)
                                    if os.path.lexists(dst):
                                        os.unlink(dst)
                                    if os.path.islink(src):
                                        os.symlink(os.readlink(src), dst)
                                    else:
                                        shutil.copy2(src, dst)
                break
PYEOF
    fi
}

bundle_arm64_deps_into() {
    local dest_libdir="$1"
    mkdir -p "$dest_libdir"
    python3 - "$POLE_ARM64_BIN" "$NOBLE_LIB_DIR" "$dest_libdir" << 'PYEOF'
import sys, os, re, shutil, subprocess

bin_path, src_libdir, dest_libdir = sys.argv[1], sys.argv[2], sys.argv[3]

excluded_prefixes = (
    "ld-linux", "libc.so", "libm.so", "libdl.so", "librt.so", "libpthread.so",
    "libresolv.so", "libutil.so", "libstdc++.so", "libgcc_s.so",
    "libGL", "libEGL", "libGLES", "libvulkan.so", "libdrm", "libgbm.so",
    "libwayland-", "libX11", "libXau.so", "libXdmcp.so", "libxcb",
    "libXext.so", "libXi.so", "libXrender.so", "libXfixes.so", "libXcursor.so",
    "libXdamage.so", "libXrandr.so", "libXinerama.so",
    "libexpat.so", "libfontconfig.so", "libfreetype.so", "libdbus-1.so",
    "libsystemd.so", "libgmp.so", "libgpg-error.so", "libz.so",
    "libselinux.so", "libmount.so", "libblkid.so",
)

def dt_needed(elf_path):
    res = subprocess.run(["llvm-readelf", "-d", elf_path], capture_output=True, text=True)
    return re.findall(r"\(NEEDED\)\s+Shared library:\s+\[([^\]]+)\]", res.stdout)

queue = dt_needed(bin_path)
seen = set()
copied = 0
while queue:
    soname = queue.pop(0)
    if soname in seen:
        continue
    seen.add(soname)
    if soname.startswith(excluded_prefixes):
        continue
    cand = os.path.join(src_libdir, soname)
    if not os.path.exists(cand):
        continue
    real_cand = os.path.realpath(cand)
    shutil.copy2(real_cand, os.path.join(dest_libdir, soname))
    copied += 1
    queue.extend(dt_needed(real_cand))

print(f"    Bundled {copied} aarch64 runtime libraries into {dest_libdir}")
PYEOF
}

prepare_noble_arm64_runtime_libs

# 4. Build ARM64 AppImage (Pole-1.4.0-aarch64.AppImage)
echo "==> Packaging ARM64 AppImage (Nintendo Switch Linux)..."
rm -rf "$APPIMAGE_WORK_DIR"
APPDIR="$APPIMAGE_WORK_DIR/Pole.AppDir"
mkdir -p "$APPDIR/usr/lib"
cp -a "$STAGE_DIR/usr/"* "$APPDIR/usr/"
install -m 644 "$ROOT_DIR/data/io.github.NeooMir.Pole.desktop.in" "$APPDIR/io.github.NeooMir.Pole.desktop"
install -m 644 "$ROOT_DIR/data/icons/hicolor/scalable/apps/io.github.NeooMir.Pole.svg" "$APPDIR/io.github.NeooMir.Pole.svg"
install -m 644 "$ROOT_DIR/data/icons/hicolor/scalable/apps/io.github.NeooMir.Pole.svg" "$APPDIR/.DirIcon"

bundle_arm64_deps_into "$APPDIR/usr/lib"

cat << 'EOF' > "$APPDIR/AppRun"
#!/usr/bin/env bash
HERE="$(dirname "$(readlink -f "${0}")")"
export PATH="${HERE}/usr/bin:${PATH}"
export LD_LIBRARY_PATH="${HERE}/usr/lib:${LD_LIBRARY_PATH:-}"
export XDG_DATA_DIRS="${HERE}/usr/share:${XDG_DATA_DIRS:-/usr/local/share:/usr/share}"
export PYTHONPATH="${HERE}/usr/share/pole/python:${PYTHONPATH:-}"
export GSK_RENDERER="${GSK_RENDERER:-gl}"
exec "${HERE}/usr/bin/pole" "$@"
EOF
chmod 755 "$APPDIR/AppRun"

APPIMAGETOOL_BIN="/tmp/appimagetool-x86_64.AppImage"
if [ ! -x "$APPIMAGETOOL_BIN" ]; then
    echo "==> Downloading appimagetool..."
    curl -fL "https://github.com/AppImage/appimagetool/releases/download/continuous/appimagetool-x86_64.AppImage" -o "$APPIMAGETOOL_BIN"
    chmod +x "$APPIMAGETOOL_BIN"
fi
RUNTIME_AARCH64="/tmp/runtime-aarch64"
if [ ! -f "$RUNTIME_AARCH64" ]; then
    echo "==> Downloading AppImage aarch64 type2 runtime..."
    curl -fL "https://github.com/AppImage/type2-runtime/releases/download/continuous/runtime-aarch64" -o "$RUNTIME_AARCH64"
fi

OUT_APPIMAGE="$DIST_DIR/Pole-${VERSION}-aarch64.AppImage"
rm -f "$OUT_APPIMAGE"
ARCH=aarch64 APPIMAGE_EXTRACT_AND_RUN=1 "$APPIMAGETOOL_BIN" \
    --no-appstream \
    --runtime-file "$RUNTIME_AARCH64" \
    "$APPDIR" "$OUT_APPIMAGE"
chmod +x "$OUT_APPIMAGE"

# 5. Build ARM64 Snap package (pole_1.4.0_arm64.snap)
if command -v snap &>/dev/null; then
    echo "==> Packaging ARM64 Snap (Nintendo Switch / core24)..."
    rm -rf "$SNAP_WORK_DIR"
    mkdir -p "$SNAP_WORK_DIR/meta/gui" "$SNAP_WORK_DIR/bin" "$SNAP_WORK_DIR/usr/lib"
    cp -a "$STAGE_DIR/usr/"* "$SNAP_WORK_DIR/usr/"
    install -m 644 "$ROOT_DIR/data/io.github.NeooMir.Pole.desktop.in" "$SNAP_WORK_DIR/meta/gui/io.github.NeooMir.Pole.desktop"
    install -m 644 "$ROOT_DIR/data/icons/hicolor/scalable/apps/io.github.NeooMir.Pole.svg" "$SNAP_WORK_DIR/meta/gui/icon.svg"
    sed -i 's|^Icon=.*|Icon=${SNAP}/meta/gui/icon.svg|' "$SNAP_WORK_DIR/meta/gui/io.github.NeooMir.Pole.desktop"

    bundle_arm64_deps_into "$SNAP_WORK_DIR/usr/lib"

    cat << 'EOF' > "$SNAP_WORK_DIR/bin/pole-launch"
#!/usr/bin/env bash
export LD_LIBRARY_PATH="${SNAP}/usr/lib:${LD_LIBRARY_PATH:-}"
export XDG_DATA_DIRS="${SNAP}/usr/share:${XDG_DATA_DIRS:-/usr/local/share:/usr/share}"
export PYTHONPATH="${SNAP}/usr/share/pole/python:${PYTHONPATH:-}"
export GSK_RENDERER="${GSK_RENDERER:-gl}"
exec "${SNAP}/usr/bin/pole" "$@"
EOF
    chmod 755 "$SNAP_WORK_DIR/bin/pole-launch"

    cat << EOF > "$SNAP_WORK_DIR/meta/snap.yaml"
name: pole
version: '${VERSION}'
summary: Educational programming environment for KuMir with Robot and Turtle performers
description: |
  Pole (NeoMir) is a modern educational programming environment compatible with
  KuMir and Python / Jupyter, featuring Robot and Turtle performers, visual blocks,
  and plugin keybindings, built with Rust, GTK4, and Libadwaita (ARM64 / Switchroot).
architectures:
  - arm64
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

    OUT_SNAP="$DIST_DIR/${PACKAGE_NAME}_${VERSION}_arm64.snap"
    rm -f "$OUT_SNAP"
    snap pack --filename="$(basename "$OUT_SNAP")" "$SNAP_WORK_DIR" "$DIST_DIR"
else
    echo "Skipping ARM64 Snap build ('snap' command not found)."
fi

echo ""
echo "============================================================"
echo " ARM64 / Nintendo Switch build complete! Artifacts in dist/:"
echo "============================================================"
ls -lh "$DEB_FILE" "$TAR_FILE" "$OUT_APPIMAGE" "$DIST_DIR"/*aarch64*.rpm "$DIST_DIR"/*arm64*.snap 2>/dev/null || ls -lh "$DEB_FILE" "$TAR_FILE" "$OUT_APPIMAGE"
