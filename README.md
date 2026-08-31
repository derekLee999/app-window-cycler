# App Window Cycler

Cycle through the standard windows of the currently active application on macOS and Windows without simulating operating-system shortcuts.

## Commands

- **Next App Window** activates the next window of the foreground application.
- **Previous App Window** activates the previous window of the foreground application.

Assign a global hotkey to either command in Raycast Settings after installing the extension.

## Requirements

- macOS 14 or later, or Windows 10 / Windows 11
- Raycast
- On macOS: grant Raycast **Accessibility** access under System Settings → Privacy & Security

## How It Works

The extension launches the bundled native helper for the current platform and reads a JSON status line from it.

### Windows

The `app-window-cycler.exe` helper uses Win32 APIs to:

1. Identify the foreground application, including the application behind Raycast when a no-view command starts.
2. Find titled, ownerless, non-tool top-level windows from the same executable.
3. Restore an eligible window if Raycast transiently hid it or if the target is minimized.
4. Activate the next or previous window with `AttachThreadInput` and `SetForegroundWindow`.
5. Guard the candidate windows against being left hidden while the command exits.

### macOS

The `app-window-cycler` universal helper uses the Accessibility API (AXUIElement) to:

1. Identify the focused application, including the application underneath Raycast when a no-view command starts.
2. Collect titled, non-dialog top-level windows of that application, including minimized ones.
3. Unminimize the target if needed, then raise it with `AXRaise` and activate the application through `NSRunningApplication`.
4. Cycle windows in a stable order (window titles) so repeated presses visit every window instead of bouncing between two.

The extension does not simulate `Cmd+Tab`, `Alt+Tab`, or any other keyboard shortcut, does not make network requests, and does not collect data.

## Limitations

- Windows may block focus changes between processes running at different integrity levels. A normal Raycast process cannot reliably activate an application running as administrator.
- On macOS, the extension cannot switch windows until Raycast has Accessibility access, and applications that expose a nonstandard accessibility hierarchy may report fewer windows.
- Applications with custom or nonstandard window ownership may expose fewer windows than expected.

## Development

Install dependencies and start Raycast development mode:

```bash
npm install
npm run dev
```

Run the release checks before submitting changes:

```bash
npm run lint
npm run build
```

## Native Helpers

The Windows helper source is in `native/windows-helper`. It has no third-party Rust dependencies and targets `x86_64-pc-windows-msvc`.

Rebuild the Windows helper and update its checksum from the repository root:

```powershell
powershell -ExecutionPolicy Bypass -File scripts/build-windows-helper.ps1
```

The macOS helper source is in `native/macos-helper`. It has no third-party Rust dependencies and is built as a universal binary for `aarch64-apple-darwin` and `x86_64-apple-darwin`.

Rebuild the macOS helper and update its checksum from the repository root on a macOS machine:

```bash
./scripts/build-macos-helper.sh
```

The checked-in `native/windows-helper/app-window-cycler.exe.sha256` and `native/macos-helper/app-window-cycler.sha256` files record the SHA-256 of the exact binaries bundled in `assets/app-window-cycler.exe` and `assets/app-window-cycler`.
