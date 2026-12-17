# Plan: Live mode on Windows for fall2ash

You are working in **fall2ash** (`github.com/ash2228/fall2ash`), an unofficial Windows-focused fork of Freefall. Read this whole plan before you start, then work through the phases in order. Commit after each phase on a branch named `live-windows`. Do not push tags and do not touch `main` directly.

## Goal

Bring Freefall's **Live mode** to the Windows client: one realtime model (Gemini Live by default) that hears the user continuously through the microphone, sees the screen at about 1 frame per second, talks back, and acts through the same safety gate as the rest of Freefall. Today Live only works from the macOS app; the Rust clients (`clients/`) never start it and never stream the microphone.

Done means: on Windows, `fall2ash-windows.exe --live --mode drive --yes --approve` connects, the user speaks naturally (no push to talk), the transcript prints in the terminal, the model's actions run, its spoken replies play (when `--speak` is given), and Esc twice stops everything.

## Environment and build rules (important)

- You run in **WSL** on the user's Windows PC. The repo lives in WSL. The user runs the client **on Windows**.
- Build the Windows client **from WSL by cross-compiling**, never by asking the user to install Rust on Windows:
  ```bash
  rustup target add x86_64-pc-windows-gnu
  sudo pacman -S --needed mingw-w64-gcc      # Arch; on Ubuntu: sudo apt install gcc-mingw-w64-x86-64
  cd clients
  cargo build --release --target x86_64-pc-windows-gnu -p freefall-windows --bin freefall-windows
  ```
- **After every successful build, copy the exe to the Windows folder** the user runs it from:
  ```bash
  cp clients/target/x86_64-pc-windows-gnu/release/freefall-windows.exe /mnt/c/Users/ashme/freefall-runs/fall2ash-windows.exe
  ```
  If the copy fails because the file is in use (the user has it running), copy to `fall2ash-windows-new.exe` instead and tell the user. Put both steps in a script, `scripts/fall2ash/build-windows.sh`, and use it every time.
- Run the Rust tests on Linux in WSL (`cargo test --locked -p freefall-client-core`, and `-p freefall-windows` for its OS-neutral tests) and the Python tests with `python -m pytest -q` after `pip install -e ".[dev]"` in a venv. Code under `clients/windows/src/win/` only compiles for Windows: check it with the cross build above.
- The user's Windows PC: Ryzen 5 4600H, GTX 1650 Ti, 16 GB RAM, Windows 11. Default microphone and speakers.

## How things fit today (read these files first)

- Protocol: `protocol/freefall-protocol.v1.json`. Live events: client to brain `live.start {provider?, speak?}` and `live.stop`; brain to client `live.state {on, provider, fps, audio_rate, error?}`, `live.transcript {role: user|agent, text, final}`, `live.activity {who, active, interrupted?}`. Binary media frames (`clients/core/src/media.rs`): kind 1 screen JPEG, kind 2 `audio_in` PCM16 24 kHz mono (client to brain), kind 3 `voice_out` PCM16 24 kHz mono (brain to client). Capabilities in `session.create`: `live` and `voice.out` exist in the protocol but the Rust clients only send `ax.query` / `ax.elements` (`clients/protocol/src/lib.rs`, `CAPABILITIES`).
- Brain: `src/freefall/server/session.py` (`live_start`, `live_stop`, `media()` feeds `audio_in` to `self.live.feed_audio` while Live is on), `src/freefall/live/` (`agent.py`, `gemini.py`, `openai.py`, `fake.py`). Default provider `gemini-live:gemini-live-1` (`src/freefall/config.py`, `live_provider`), key `GEMINI_API_KEY`. Gemini Live takes at most 1 frame per second (`GeminiLiveBackend.max_fps`) and uses `MEDIA_RESOLUTION_LOW`.
- The macOS reference client: `app/Sources/FreefallClient/ClientSession.swift` (search `liveStart`, the mic streaming and the voice output) and `app/Sources/freefall-client/Connect.swift` (`--live`). Mirror its behavior, not its code.
- Rust client: `clients/core/src/session.rs` (`Client`, `send_text`, `send_audio`, `capture_once`, `pump`, event handling), `clients/core/src/runner.rs` (`Args`, `parse_args`, `run_with_output`, `wait_for_task`), `clients/windows/src/lib.rs` (`real()` builds `RunHooks`), `clients/windows/src/win/mic.rs` (fall2ash push to talk with WinMM `waveIn`, PCM16 24 kHz mono through `WAVE_MAPPER`).
- fall2ash changes already on `main`: drive mode enabled with `--approve`, `open "name"` launcher, settle pauses after `type` and `win` in drive mode, `--voice` push to talk, Groq key support in the brain. Keep all of them working.

## Phase 1: protocol and core session (OS-neutral, tested on Linux)

1. In `clients/protocol`, make sure the client-to-brain `live.start` / `live.stop` and the brain-to-client `live.state` / `live.transcript` / `live.activity` events serialize and parse (some structs exist already, e.g. `LiveState` in `brain.rs`). Add any missing ones with tests against the JSON schema examples.
2. In `clients/core/src/session.rs`:
   - Add `live` and `voice.out` to the capabilities sent in `session.create` only when the run asked for Live (a config flag), so other runs are unchanged.
   - `start_live(provider: Option<String>, speak: bool)` sends `live.start`; `stop_live()` sends `live.stop`.
   - `send_audio_chunk(pcm, ts)`: one `audio_in` frame, with its own sequence counter (do not reuse the screen frame `seq`).
   - Handle `live.state` (store on/off, `fps`, error), `live.transcript` (keep a queue the runner prints), `live.activity` (track whether the agent is speaking), and binary `voice_out` frames (queue the PCM for playback).
3. Tests with the fake backends and a scripted brain transport (see existing tests in `session.rs` and `clients/core/tests/`): live.start is sent with the right fields; audio frames have kind 2 and increasing seq; transcripts and states are surfaced; voice_out frames reach the playback queue; Esc twice sends `live.stop` and stops input.

## Phase 2: runner `--live`

1. `clients/core/src/runner.rs`: add `--live`, `--live-provider NAME` and `--speak`. `--live` needs no `--text`. Refuse `--live` together with `--voice` or `--text` (one input path per run).
2. Add to `RunHooks` a microphone **stream** (start, read available PCM, stop) and a **speaker** (play PCM, stop/flush), both `Option<...>` so fakes and Linux keep working. Keep the existing `record` hook for push to talk.
3. The live loop: start Live, wait for `live.state on` (print the error and exit if it says off), then until Esc twice, Ctrl+C or `--seconds` (0 = no limit) runs out:
   - every ~100 ms: read mic PCM and send it as `audio_in`;
   - capture a screen frame about once per second (`fps` from `live.state`, never faster), as `wait_for_task` already does;
   - `pump` brain events: run commands exactly like the planner path (same `Client` command handling and safety), print `you:` / `agent:` transcripts (final ones only, or overwrite partials on one line), play `voice_out` when `--speak` is on;
   - on exit: `live.stop`, release held input, stop the mic and speaker.
4. Tests with fakes for the loop (start, transcript print, a command from the brain runs, stop on Esc twice, `--seconds` limit).

## Phase 3: Windows audio (`clients/windows/src/win/`)

1. **Mic streaming**: refactor `mic.rs` into a reusable `MicStream` (WinMM `waveIn`, `WAVE_MAPPER`, PCM16 24 kHz mono, 8 x 100 ms buffers, re-queue each buffer when `WHDR_DONE`), with `start()`, `read() -> Vec<u8>` (non-blocking, returns what is ready, in order) and `stop()`. Keep `push_to_talk()` working on top of it.
2. **Speaker**: `Speaker` with WinMM `waveOut` (`waveOutOpen` on `WAVE_MAPPER`, PCM16 24 kHz mono, queue buffers, unprepare finished ones), `play(&[u8])`, `flush()` (for interruptions: `waveOutReset`), `close()`.
3. **Echo**: there is no echo cancellation. While the agent speaks (`live.activity who=agent active=true`, or audio still queued in the speaker), send silence instead of mic audio, or pause the mic stream, so the model does not hear itself. Print a one-time hint that headphones work best. `--speak` stays off by default.
4. Add the needed `windows` crate features in `clients/windows/Cargo.toml` (`Win32_Media_Audio` is already there for `waveIn`). Do not add new crates unless WinMM cannot do the job; if you must, keep `Cargo.lock` updated and pinned.
5. Wire them into `RunHooks` in `clients/windows/src/lib.rs` (`real()`); keep `--voice` and normal runs unchanged. Make `--live` count as a real run there (today a run without `--text` becomes a connection check: fix the condition the way `--voice` was fixed).

## Phase 4: brain side checks

1. A client that did not start the brain may only use a Live provider the brain's config allows (`egress.check` in `live_start`). Document in the README fall2ash section that the user puts `live_provider = "gemini-live:gemini-live-1"` in `%USERPROFILE%\.config\freefall\config.toml` and sets `GEMINI_API_KEY` in the brain's window. Verify this path with a test.
2. `LIVE_PROMPT` in `src/freefall/live/agent.py` picks "Windows PC" vs "Mac" from the **brain's** `sys.platform`. When the brain runs in WSL or Linux and the client is Windows, that says Mac. Use the client's platform from `session.create` instead (the planner path already does this with `platform`), with a test.
3. Make sure the Windows planner hints already added in fall2ash (`open "name"`, shortcuts) reach the Live prompt too where it lists commands.
4. `voice_stays_local` refuses Live when `--stt` is a local model; that is correct, just make the terminal client print that reason clearly.

## Phase 5: end-to-end and docs

1. Dev loop: the brain can run **from source in WSL** (`pip install -e ".[dev]"`, `freefall serve --provider ... --live-provider ...` or config) while the Windows client connects to `ws://127.0.0.1:8765/v1/session` (WSL2 forwards localhost to Windows). If that forwarding fails on this machine, say so and fall back to running the brain on Windows from the installed `C:\Program Files\Freefall\freefall-brain.cmd` with the fall2ash MSI.
2. Offline test first with the fake Live backend (`fake:fixture`) so nothing needs a key. Then with Gemini.
3. Write the user-facing steps in the README fall2ash section: config line, keys, the brain command, `fall2ash-windows.exe --live --mode drive --yes --approve [--speak]`, Esc twice to stop, headphones hint.
4. Add a short section to `docs/fall2ash-release-notes.md`.

## Rules

- Safety does not change: every Live action goes through the same gate, modes and confirmations as the planner. `--approve` keeps its meaning. Esc twice must stop Live, release held keys, stop the mic and the speaker.
- Never print, log or commit API keys. Keys come from environment variables only.
- Keep upstream style: small functions, comments that say why, tests next to the code.
- Run the full Rust and Python test suites before each commit; fix what you break.
- After each phase: build with `scripts/fall2ash/build-windows.sh` (copies to `/mnt/c/Users/ashme/freefall-runs/`), commit, and give the user a two-line summary plus the exact command to try.
- If something in this plan turns out wrong once you read the code, follow the code and say what you changed in the plan.
