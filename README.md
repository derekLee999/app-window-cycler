# App Window Cycler

Cycle through the standard windows of the currently active application on Windows without simulating operating-system shortcuts.

## Commands

- **Next App Window** activates the next window of the foreground application.
- **Previous App Window** activates the previous window of the foreground application.

Assign a global hotkey to either command in Raycast Settings after installing the extension.

## Requirements

- Windows 10 or Windows 11
- Raycast for Windows

## How It Works

The extension launches the bundled `app-window-cycler.exe` helper. The helper uses Win32 APIs to:

1. Identify the foreground application, including the application behind Raycast when a no-view command starts.
2. Find titled, ownerless, non-tool top-level windows from the same executable.
3. Restore an eligible window if Raycast transiently hid it or if the target is minimized.
4. Activate the next or previous window with `AttachThreadInput` and `SetForegroundWindow`.
5. Guard the candidate windows against being left hidden while the command exits.

The extension does not simulate `Alt+Tab` or any other keyboard shortcut, does not make network requests, and does not collect data.

## Limitations

- Windows may block focus changes between processes running at different integrity levels. A normal Raycast process cannot reliably activate an application running as administrator.
- Applications with custom or nonstandard window ownership may expose fewer windows than expected.

## Development

Install dependencies and start Raycast development mode:

```powershell
npm install
npm run dev
```

Run the release checks before submitting changes:

```powershell
npm run lint
npm run build
```

## Native Helper

The Windows helper source is in `native/windows-helper`. It has no third-party Rust dependencies and targets `x86_64-pc-windows-msvc`.

Rebuild the helper and update its checksum from the repository root:

```powershell
powershell -ExecutionPolicy Bypass -File scripts/build-windows-helper.ps1
```

The checked-in `native/windows-helper/app-window-cycler.exe.sha256` file records the SHA-256 of the exact binary bundled in `assets/app-window-cycler.exe`.
