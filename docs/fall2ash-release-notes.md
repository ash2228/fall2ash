Unofficial Windows build of [Freefall](https://github.com/walidboulanouar/freefall), based on upstream v0.3.0.

**Changes from upstream**
- `--mode drive` enabled in the Windows client (untested upstream: it uses your real mouse and keyboard; Esc twice stops it).
- `--approve` approves steps the safety check marks "confirm".
- `open "name"` launches apps in drive mode, and the Windows planner prompt tells the model about it.
- `--voice`: push to talk from the microphone (Enter to start, Enter to send, `q` to quit). Needs a speech-to-text model on the brain (`--stt`).

**Files**
- `fall2ash-windows-x64.msi`: client and bundled brain. Installs to Program Files\Freefall and replaces an installed Freefall.
- `fall2ash-windows.exe`: the client alone.
- `SHA256SUMS`

Unsigned: Windows SmartScreen will warn. Not made or supported by the Freefall authors.
