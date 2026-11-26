# Build Instructions

## Prerequisites

### Rust Toolchain
```bash
# Install Rust 1.85+
rustup install 1.85
rustup default 1.85

# Add targets for cross-compilation
rustup target add x86_64-pc-windows-msvc      # Windows
rustup target add x86_64-apple-darwin         # macOS
rustup target add x86_64-unknown-linux-gnu    # Linux
```

### Platform Dependencies

#### Windows
- Visual Studio 2022 with C++ workload
- Windows 10 SDK
- WebView2 Runtime (Evergreen) - for runtime

#### macOS
- Xcode 15+
- Command Line Tools
- macOS 10.15+ SDK

#### Linux
```bash
# Ubuntu/Debian
sudo apt update && sudo apt install -y \
    libwebkit2gtk-4.1-dev \
    libgtk-4-dev \
    libayatana-appindicator3-dev \
    librsvg2-dev \
    pkg-config \
    build-essential \
    libssl-dev \
    libsqlite3-dev

# Fedora
sudo dnf install -y \
    webkit2gtk4.1-devel \
    gtk4-devel \
    librsvg2-devel \
    pkgconfig \
    gcc \
    openssl-devel \
    sqlite-devel

# Arch
sudo pacman -S \
    webkit2gtk-4.1 \
    gtk4 \
    librsvg \
    pkgconf \
    base-devel \
    openssl \
    sqlite
```

## Build Commands

### Development Build
```bash
cargo build
```

### Release Build
```bash
cargo build --release
```

### Run
```bash
# Debug
cargo run

# Release
cargo run --release
```

### Cross-Compilation

#### Windows (from Linux/macOS)
```bash
# Install cross
cargo install cross

# Build
cross build --release --target x86_64-pc-windows-msvc
```

#### macOS (from Linux - requires osxcross)
```bash
# Install osxcross (see https://github.com/tpoechtrager/osxcross)
# Then:
export MACOSX_DEPLOYMENT_TARGET=10.15
cargo build --release --target x86_64-apple-darwin
```

### Cargo Features
```bash
# Default build
cargo build --release

# Include WebView devtools (F12 inspector)
cargo build --release --features devtools
```

## Build Output

### Debug
```
target/debug/neu-browser          # Linux/macOS
target/debug/neu-browser.exe      # Windows
```

### Release
```
target/release/neu-browser        # Linux/macOS
target/release/neu-browser.exe    # Windows
```

## Packaging

### Linux (AppImage)
```bash
cargo install cargo-appimage
cargo appimage --release
```

### Linux (Flatpak)
```bash
flatpak-builder build-dir flatpak-manifest.yml --force-clean
```

### Windows (MSI)
```bash
cargo install cargo-wix
cargo wix --release
```

### macOS (DMG)
```bash
cargo install cargo-bundle
cargo bundle --release --format dmg
```

## CI/CD

### GitHub Actions
```yaml
# .github/workflows/build.yml
name: Build

on: [push, pull_request]

jobs:
  build:
    runs-on: ${{ matrix.os }}
    strategy:
      matrix:
        os: [ubuntu-latest, windows-latest, macos-latest]
    steps:
      - uses: actions/checkout@v4
      - uses: dtolnay/rust-toolchain@stable
      - name: Install dependencies
        run: |
          # Platform-specific deps
      - name: Build
        run: cargo build --release
      - name: Test
        run: cargo test
```

## Troubleshooting

### WebView2 Not Found (Windows)
```bash
# Install WebView2 Evergreen Runtime
# https://developer.microsoft.com/en-us/microsoft-edge/webview2/
```

### WebKitGTK Not Found (Linux)
```bash
# Ubuntu 22.04+
sudo apt install libwebkit2gtk-4.1-dev

# Check version
pkg-config --modversion webkit2gtk-4.1
```

### Linking Errors (macOS)
```bash
# Ensure Xcode command line tools
xcode-select --install

# Set deployment target
export MACOSX_DEPLOYMENT_TARGET=10.15
```

### OpenSSL Errors
```bash
# Linux
sudo apt install libssl-dev pkg-config

# macOS
brew install openssl
export OPENSSL_DIR=$(brew --prefix openssl)
```

## Performance Optimization

### Release Profile (in Cargo.toml)
```toml
[profile.release]
opt-level = 3
lto = "fat"
codegen-units = 1
panic = "abort"
strip = true
```

### Binary Size Analysis
```bash
cargo install cargo-bloat
cargo bloat --release -n 20
```

### Benchmarking
```bash
cargo bench
```

## Testing

```bash
# Unit tests
cargo test

# With nextest (faster)
cargo install cargo-nextest
cargo nextest run
```

## Code Quality

```bash
# Format
cargo fmt --check

# Lint
cargo clippy --all-targets -- -D warnings

# Security audit
cargo audit

# License check
cargo deny check licenses

# Unused deps
cargo install cargo-machete
cargo machete
```