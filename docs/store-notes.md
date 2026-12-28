# KeySwitch Flow · Microsoft Store

## Release build

On x64 Windows, install the Windows SDK, Rust MSVC toolchain and WebView2 Runtime. Run `cargo fetch --locked` once to populate Cargo's cache. Run `./scripts/build-store.ps1` from PowerShell. Upload the resulting `.msix` in `target/store` to the KeySwitch Flow reservation. The script checks the embedded execution level, runs MakeAppx, then unpacks the package and compares files.

The Store build runs as the current user. A normal launch opens the dashboard. Windows manages optional startup through the packaged startup task. The Store handles updates. For the standalone executable use a fresh `cargo build --locked --release` without the store feature. The two builds share a single-instance guard. Quit any standalone instance from its tray menu before testing the Store build.

## Suggested explanation for runFullTrust

KeySwitch Flow is a Win32 desktop utility built with Rust and Tauri. It uses Windows foreground-window events, keyboard layout APIs, a low-level keyboard hook and SendInput to implement per-application keyboard layouts and optional Arabic/English correction across desktop applications. It also provides a tray icon and a non-activating correction prompt. These features require a desktop process outside the app container. The Store build runs as the current user without requesting administrator elevation. Text analysis takes place locally. Users can pause the utility, exclude applications, review and delete learned words, or quit from the tray.

## Suggested certification tests

1. Use Windows 10 or 11 x64 with Microsoft Edge WebView2 Runtime and English (US) and Arabic (101) keyboard layouts. No account is required. Select English in the sidebar for English UI.
2. Set a language for Notepad, focus another application and return to Notepad. Verify the input language. Exclude Notepad, manually change languages, switch away and return. Restore the rule from Excluded.
3. Select Smart alert, use English input in Notepad and type `lvpfh` then pause. Check the Arabic suggestion. Enter accepts, Space dismisses, and tapping Shift saves a word. Use Undo before typing again. Review saved words on the Smart memory page.
4. Clear the Notepad rule, choose Auto-correct and repeat with a word that is not protected. Verify Statistics. Close the dashboard to continue in the tray, then quit from the tray menu.
5. Check Settings for appearance, sensitivity and startup. Restart the app and verify the settings. Elevated applications may block changes from a normal process.

## Submission checklist

Provide a publicly accessible privacy policy URL. Review the local data practices in SECURITY.md. Test a signed test copy on a clean device and run the Windows App Certification Kit before submission. Microsoft signs packages for Store distribution.
