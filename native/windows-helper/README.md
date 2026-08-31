# Windows Helper Provenance

`app-window-cycler-helper` is the source for the executable bundled at `assets/app-window-cycler.exe`.

## Build Environment

- Rust: 1.95.0
- Cargo: 1.95.0
- Target: `x86_64-pc-windows-msvc`
- Third-party Rust dependencies: none
- Locked dependency graph: `Cargo.lock`

The repository-level `rust-toolchain.toml` pins the Rust toolchain used for the checked-in binary.

## Rebuild and Verify

Run this command from the repository root:

```powershell
powershell -ExecutionPolicy Bypass -File scripts/build-windows-helper.ps1
```

The script builds with `cargo build --locked --release`, replaces the bundled executable, and writes its SHA-256 to `native/windows-helper/app-window-cycler.exe.sha256`.

Verify the checked-in binary manually:

```powershell
Get-FileHash assets/app-window-cycler.exe -Algorithm SHA256
Get-Content native/windows-helper/app-window-cycler.exe.sha256
```
