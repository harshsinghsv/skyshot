<div align="center">

# SkyShot

**Say it. It's done.**

A fast desktop agent for Windows that works your mouse and keyboard, with any AI model you like.

[![CI](https://github.com/harshsinghsv/skyshot/actions/workflows/ci.yml/badge.svg)](https://github.com/harshsinghsv/skyshot/actions/workflows/ci.yml)
[![License: MIT](https://img.shields.io/badge/license-MIT-blue.svg)](LICENSE)

<img src="docs/home.jpg" width="640" alt="SkyShot's home window, with a model picker at the top and a box asking What should I do?">

</div>

Tell SkyShot what you want by typing or talking. It reads the screen, clicks and types until the job is finished, and shows what it's doing in a small bar. Talk over it, or grab the mouse, and it gives way.

- **Acts while the model is still writing.** Each action runs the moment it arrives, not when the reply ends.
- **Works with any model.** Anthropic, OpenAI, Gemini, Groq, OpenRouter, Cerebras, xAI, Mistral, DeepSeek, Ollama, LM Studio, or any OpenAI-compatible server. Switch from the menu at the top.
- **Knows when you're interrupting.** Speak and it holds still. Correct it and it drops the old plan. Move the mouse and it waits.
- **Does, rather than narrates.** No running commentary. You get one short line at the end.
- **Asks before anything risky.** Paying, sending, deleting and terminal commands need your OK.

## Get started

You need Windows 10 or 11, [Rust](https://rustup.rs), [Node.js 20+](https://nodejs.org), and an API key or a local model.

```powershell
git clone https://github.com/harshsinghsv/skyshot
cd skyshot/apps/desktop
npm install
npm run tauri dev
```

Choose **Connect a model**, paste a key, and pick a model. Then try "Open Notepad".

To build an installer, run `npm run tauri build`.

## Using it

<img src="docs/bar.jpg" width="560" alt="The status bar while SkyShot works, with buttons to talk, type, pause and stop">

| You want to | Do this |
| --- | --- |
| Open or hide SkyShot | <kbd>Ctrl</kbd> <kbd>Shift</kbd> <kbd>Space</kbd> |
| Stop right now | <kbd>Esc</kbd> twice, or say "stop" |
| Change its mind | Say or type the correction: "no, the blue one" |
| Pause | Say "wait", then "continue" |
| Take over for a moment | Use your mouse. It resumes about a second after you let go |
| Answer an approval | Click, or say "yes" or "no" |

Simple commands such as "open Notepad", "go to youtube" or "undo that" don't use a model at all.

### Which model?

Pick a fast model that can see images. Most of the time a task takes is the model's time, so this matters more than any other setting. For text-only models, turn off **Send screenshots to the model** and SkyShot works from the list of controls instead.

**Thinking** starts at Instant and steps up by itself when something isn't working.

### Voice

Click the microphone and talk. Detecting speech happens on your PC. Turning it into text uses a Groq, OpenAI, Gemini or Mistral key, or your own local server.

## How fast is it?

This is what SkyShot adds to each step, not counting the model. Measured with a release build at 1920×1080, with a browser window of 99 controls in front:

| Step | Median | 95th percentile |
| --- | ---: | ---: |
| Capture and compress the screen | 40.7 ms | 45.3 ms |
| Read the window's controls | 44.5 ms | 49.2 ms |
| Check whether the screen changed | 14.4 ms | 23.0 ms |
| Understand a simple command | 0.001 ms | 0.001 ms |

In the end-to-end test, the first action landed 512 ms in, while the scripted model was still writing. Interrupting it mid-typing took 3 to 26 ms, and a full stop took 14 to 55 ms.

These are from one PC. Get your own numbers with:

```powershell
cargo run --release -p skyshot-engine --example bench
```

## How it works

```mermaid
flowchart LR
    You([You]) -->|type or talk| Engine
    Engine -->|simple command| Hands
    Engine -->|screen + goal| Model[Any model]
    Model -->|actions, one at a time| Safety{Risky?}
    Safety -->|no| Hands[Mouse and keyboard]
    Safety -->|yes| Ask[Ask you] --> Hands
    Hands --> Eyes[Read the screen] --> Engine
    You -.->|interrupt| Hands
```

The interface is React; everything else is one Rust process, with no background server and no open port.

- **Seeing.** Windows' accessibility data gives a numbered list of controls, so the model says "click 12" instead of guessing coordinates. A screenshot goes along with it.
- **Acting.** The model streams plain JSON lines, parsed as they arrive. No tool-calling support is needed, which is why nearly any model works.
- **Finishing.** SkyShot doesn't take the model's word for it. If an action failed, or the screen never changed, "done" is refused and the model has to look again.
- **Staying visible.** SkyShot shows up normally in your screenshots and recordings. It only blanks itself out of the copy the model sees.

| Path | What's there |
| --- | --- |
| [`crates/engine`](crates/engine/src) | Screen reading, input, model providers, voice, safety, the agent loop |
| [`apps/desktop/src`](apps/desktop/src) | The interface |
| [`apps/desktop/src-tauri`](apps/desktop/src-tauri/src/main.rs) | Window, tray and hotkey |

## Safety and privacy

<img src="docs/approval.jpg" width="560" alt="SkyShot asking for approval before clicking Send, with Don't and Allow buttons">

- **Approvals are code, not a prompt**, so text on a web page can't talk SkyShot out of asking. They match button names and known terminals, which means an unusual or unlabelled button can slip through. Watch it when the stakes are high.
- **Password fields** are never typed into.
- **Your screen goes to the provider you choose**, and nowhere else. Use Ollama or LM Studio to keep it on your PC.
- **Keys** are kept in Windows Credential Manager.
- **No telemetry**, and no account.

## Status

This is version 1.0 and it's new. The engine is covered by unit tests and an end-to-end test that uses the real mouse and keyboard with a scripted model. Not yet tested: live runs against each provider, voice with a real microphone, and multi-monitor setups. If something breaks, please [open an issue](https://github.com/harshsinghsv/skyshot/issues) with the provider and model you used.

Windows only for now. SkyShot can't control apps running as administrator unless it is too.

## Development

```powershell
cargo test -p skyshot-engine
```

The end-to-end test takes over your mouse for about 20 seconds:

```powershell
cargo run --release -p skyshot-engine --example e2e
```

To add a provider, add an entry to `PRESETS` in [`provider.rs`](crates/engine/src/provider.rs).

## License

[MIT](LICENSE)
