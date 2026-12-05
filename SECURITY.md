# Security & Antivirus Notes

## Why might Windows Defender / SmartScreen warn about KeySwitch.exe?

KeySwitch must detect when you type with the wrong keyboard layout, so it uses the same Windows APIs
that keyloggers use. Antivirus heuristics flag this behavior even though the intent is different:

| Behavior | Why KeySwitch does it |
|---|---|
| Global low-level keyboard hook (`WH_KEYBOARD_LL`) | Detect wrong-layout typing and intercept Enter/Space/Shift in the alert |
| `SendInput` | Erase the mistyped word and type the converted one |
| Runs as Administrator | Needed to work inside elevated apps |
| Downloads and replaces its own `.exe` | Built-in updater (GitHub Releases only) |
| Not code-signed | No paid certificate yet, so SmartScreen has no reputation for it |

## What KeySwitch does NOT do
- It never sends typed text anywhere. There is no telemetry and no server.
- Typed words are processed in memory only and discarded. The only persisted data is the Smart Memory
  word list in `%APPDATA%\KeySwitch\config.json` (you can clear it from Settings).
- The only network request is `GET https://api.github.com/repos/HamoudAl-Jowlahi/KeySwitch/releases/latest`
  plus the download of `KeySwitch.exe` from the same repo when you click Update.

## Verify your download
1. Compare the SHA256 hash with the one in the release notes:
   ```powershell
   Get-FileHash .\KeySwitch.exe -Algorithm SHA256
   ```
2. Build it yourself from source (see README) and compare behavior.
3. Review the source: `src/ai_monitor.rs` (hook), `src/updater.rs` (network).

## If Windows blocks the download
- Browser: open the download menu, choose **Keep** > **Show more** > **Keep anyway**.
- Windows Security: **Virus & threat protection > Protection history > Allow on device**, or add an exclusion for the folder.
- SmartScreen: **More info > Run anyway**.

Only do this if you trust the source: download exclusively from
https://github.com/HamoudAl-Jowlahi/KeySwitch/releases and verify the SHA256.

## For maintainers: false-positive submission
Submit each release at https://www.microsoft.com/wdsi/filesubmission (choose "Software developer"),
using the text in `docs/false-positive-submission.txt`.
