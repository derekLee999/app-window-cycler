# macOS Helper Provenance

`app-window-cycler-helper` is the source for the executable bundled at `assets/app-window-cycler`.

## Build Environment

- Rust: 1.95.0
- Cargo: 1.95.0
- Targets: `aarch64-apple-darwin` and `x86_64-apple-darwin`, combined into a universal binary with `lipo`
- Third-party Rust dependencies: none
- Locked dependency graph: `Cargo.lock`

The repository-level `rust-toolchain.toml` pins the Rust toolchain used for the checked-in binary.

## Rebuild and Verify

Run this command from the repository root on a macOS machine:

```bash
./scripts/build-macos-helper.sh
```

The script builds both architectures with `cargo build --locked --release`, combines them into the bundled universal executable, and writes its SHA-256 to `native/macos-helper/app-window-cycler.sha256`.

Verify the checked-in binary manually:

```bash
shasum -a 256 assets/app-window-cycler
cat native/macos-helper/app-window-cycler.sha256
```

## Runtime Requirements

The helper drives windows through the macOS Accessibility API. It inherits accessibility trust from its responsible process (Raycast), so users must grant Raycast **Accessibility** access under System Settings → Privacy & Security.
