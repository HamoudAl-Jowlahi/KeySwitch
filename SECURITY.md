# Security & Antivirus Notes

## Microsoft Store edition

The MSIX build runs as the current user. It uses a Windows startup task only when enabled and leaves updates to Microsoft Store. It does not run the standalone installer or GitHub updater. Both editions use a global keyboard hook for smart correction. Exclusions are matched by executable filename. Pause or quit the utility for sensitive input, particularly in browsers and custom password controls.

Settings, per-app rules, exclusions, protected and learning words, and aggregate usage counts are stored in local configuration. The undo feature keeps the latest correction in memory for up to seven seconds. Statistics contain counts, not corrected words. Review and remove words on the Smart memory page. Startup and failure diagnostics are logged locally.

## Standalone edition

### Why might Windows Defender / SmartScreen warn about KeySwitch.exe?

KeySwitch must detect when you type with the wrong keyboard layout, so it uses the same Windows APIs
that keyloggers use. Antivirus heuristics flag this behavior even though the intent is different:

| Behavior | Why KeySwitch does it |
|---|---|
| Global low-level keyboard hook (`WH_KEYBOARD_LL`) | Detect wrong-layout typing and intercept Enter/Space/Shift in the alert |
| `SendInput` | Erase the mistyped word and type the converted one |
| Runs as Administrator | Needed to work inside elevated apps |
| Downloads and replaces its own `.exe` | The updater validates the official GitHub release asset's size and SHA-256 before replacing the running copy |
| Not code-signed | No paid certificate yet, so SmartScreen has no reputation for it |

## What KeySwitch does NOT do
- It never sends typed text anywhere. There is no telemetry and no server.
- Smart Memory saves words locally in `%APPDATA%\KeySwitch\config.json` when you pin them or
  dismiss a correction. You can review or clear these words in Smart memory.
- Smart correction skips native Windows Edit and RichEdit password fields. Browser and custom
  password widgets may use a shared Windows control. Pause smart correction before entering
  sensitive text in these widgets.
- The only network request is `GET https://api.github.com/repos/HamoudAl-Jowlahi/KeySwitch/releases/latest`
  plus the download of `KeySwitch.exe` from the same repo when you click Update.

## Verify your download
1. Compare the SHA256 hash with the one in the release notes:
   ```powershell
   Get-FileHash .\KeySwitch.exe -Algorithm SHA256
   ```
2. Build it yourself from source (see README) and compare behavior.
3. Review the source: `src/ai_monitor.rs` (hook), `src/updater.rs` (network).

The updater gets the checksum from the GitHub release API over HTTPS. This verifies that the
download matches the published asset. Publisher authentication would require signed releases.

Starting with 1.1.4, release builds run from `%ProgramFiles%\KeySwitch Managed`.
Manual upgrades use the executable you launched. Download it from a trusted source and verify
its checksum before opening it. The installer limits replacement and backup cleanup to its
managed directory. It never follows paths supplied by the legacy installation record.

## For maintainers: false-positive submission
Submit each release at https://www.microsoft.com/wdsi/filesubmission (choose "Software developer"),
using the text in `docs/false-positive-submission.txt`.
