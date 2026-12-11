# Pole

A modern, high-performance educational IDE and virtual machine. Built as a fast, native Rust alternative to the legacy KuMir environment.

Designed for algorithmic training without the bloat, featuring a custom scripting engine, integrated robot simulation, and advanced keyboard-driven workflows.

## Install 

### Fedora
```bash
sudo dnf copr enable vptrlol/pole
sudo dnf install pole
```

## Key Features

* **Native & Fast:** Written entirely in Rust. Zero heavy web-framework overhead.
* **Custom VM & Language:** Implements a bespoke scripting language with its own lexer, parser, AST, and Virtual Machine (`src/lang/`).
* **Robot & Turtle Performers:** Built-in algorithmic robot execution environment and integrated turtle performer.
* **Marginalia & Real-time Debugging:** Live gutter values for variables, conditions, and statements during step-by-step and continuous execution.
* **Python & Jupyter Support:** Execute Python scripts and extract/run `.ipynb` Jupyter Notebook code cells seamlessly.
* **Customizable & Plugin Keybindings:** Built-in command snippet shortcuts (no `Alt` required by default) plus full plugin keybinding registration via `plugin.json` and IPC.
* **Vim Mode:** Native Vim keybindings for mouse-free, high-speed editing (`src/ui/vim_mode.rs`).
* **IPC Plugins & SDKs:** Extensible architecture using Unix Domain Socket IPC (`src/plugins/ipc.rs`) with official Rust (`crates/pole-plugin-api`) and Python ([PyPole](https://github.com/NeooMir/PyPole)) SDKs.
* **Cross-Distro Packaging:** Primary Meson build system with automated packaging for RPM, DEB, Flatpak, Snap, AppImage, and ARM64 / Nintendo Switch (`packaging/`).

## Plugin Development & SDKs

See **[docs/PLUGIN_DEVELOPMENT.md](docs/PLUGIN_DEVELOPMENT.md)** for the full English guide on writing Python and Rust plugins, creating `.plug` bundles, and registering plugin keybindings.

- **Python SDK (`neoomir-pypole`)**: https://github.com/NeooMir/PyPole
- **Python Example Plugin**: https://github.com/NeooMir/example-plugin
- **Rust Example Plugin**: https://github.com/NeooMir/rust-example-plugin

## Build from Source

### Primary Build System (Meson & Ninja)

Requirements: `meson` (>= 0.59), `ninja`, `rustc`, `cargo`, `gtk4-devel`, `libadwaita-devel`.

```bash
# Setup build directory
meson setup _build --buildtype=release

# Compile binary and resources
meson compile -C _build

# Run validation tests
meson test -C _build

# Run binary
./_build/src/pole

# Install to system (optional)
sudo meson install -C _build
```

### Direct Cargo Build

```bash
cargo build --release
cargo run --release
```

### ARM64 / Nintendo Switch (Switchroot L4T Linux)

Pole is a GTK4 + Libadwaita application and runs on Nintendo Switch under **Switchroot L4T Linux** (Ubuntu L4T, Fedora ARM64, or Arch Linux ARM — not stock Horizon OS `.nro`).

Cross-compilation via Meson & `cargo-zigbuild` (`aarch64-unknown-linux-gnu.2.35`, tuned for Tegra X1 `cortex-a57`):

```bash
# Automated cross-compile and packaging (.deb, .tar.gz, .rpm, .AppImage, .snap in dist/)
./packaging/build-switch-arm64.sh
```

Or invoke Meson directly with `packaging/cross-aarch64-switch.meson`:

```bash
PKG_CONFIG_ALLOW_CROSS=1 \
PKG_CONFIG_SYSROOT_DIR=/path/to/arm64-sysroot \
PKG_CONFIG_LIBDIR=/path/to/arm64-sysroot/usr/lib64/pkgconfig:/path/to/arm64-sysroot/usr/share/pkgconfig \
RUSTFLAGS="-L /path/to/arm64-sysroot/usr/lib64" \
meson setup _build_arm64 --cross-file packaging/cross-aarch64-switch.meson --prefix=/usr --buildtype=release

meson compile -C _build_arm64
```
ARM64 Linux:
```bash
# Ubuntu / Debian ARM64:
sudo apt install ./pole_1.4.0_arm64.deb

# Portable AppImage:
chmod +x Pole-1.4.0-aarch64.AppImage && ./Pole-1.4.0-aarch64.AppImage

# Snap (core24 arm64):
sudo snap install --dangerous ./pole_1.4.0_arm64.snap

# Or run with Tegra OpenGL renderer hint ONLY SWITCH Mariko or V1, and other device on Nvidia Tegra CPU:
GSK_RENDERER=gl pole
```

### Windows Build (Clang / LLVM)

The project is configured to always build and link for Windows targets using **Clang** and **LLD** (`.cargo/config.toml` & `packaging/cross-windows-clang.meson`).

```bash
# Cross-compile or native build for Windows via Cargo
cargo build --release --target x86_64-pc-windows-gnu

# Or run the automated packaging script (builds .exe & creates zip)
./packaging/build-windows.sh
```

## System Packages

Ready-to-use build scripts are available in the `packaging/` directory for building **RPM** (`.rpm`), **Debian/Ubuntu** (`.deb`), **Flatpak** (`.flatpak`), **Snap** (`.snap`), **AppImage** (`.AppImage`), **ARM64 / Nintendo Switch** (`_arm64.deb`, `-linux-aarch64.tar.gz`, `.aarch64.rpm`, `-aarch64.AppImage`, `_arm64.snap`), and **Windows** (`.zip`) packages.
