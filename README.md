<div align="center">

<img src="docs/hero.jpg" width="880" alt="Illustration of SkyShot ordering a mug from a web shop, and asking for approval before it clicks Place order">

# SkyShot

**Say it. It's done.**

A fast desktop agent for Windows, macOS and Linux.<br>It works your mouse and keyboard for you, with any AI model you like.

[![CI](https://github.com/harshsinghsv/skyshot/actions/workflows/ci.yml/badge.svg)](https://github.com/harshsinghsv/skyshot/actions/workflows/ci.yml)
[![License: MIT](https://img.shields.io/badge/license-MIT-blue.svg)](LICENSE)

[Website](https://harshsinghsv.github.io/skyshot/) · [Download](#download) · [Using it](#using-it) · [Speed](#how-fast-is-it) · [How it works](#how-it-works) · [Safety](#safety-and-privacy)

</div>

Type or say what you want. SkyShot reads the screen, then clicks and types until it's done. Change your mind halfway, or take the mouse back, and it gives way.

- **It acts while the model is still writing.** Each action runs the moment it arrives, not when the reply ends.
- **It works with any model.** Use a cloud provider, or run one on your own computer.
- **It knows when you're interrupting.** Say "wait" and it waits. Say "no, the blue one" and it drops the old plan.
- **It does the job without the commentary.** You get one short line at the end.
- **It asks before anything risky.** Paying, sending, deleting and terminal commands need your OK.

## Download

| System | Get this file from the [latest release](https://github.com/harshsinghsv/skyshot/releases/latest) |
| --- | --- |
| **Windows** 10 or 11 | `SkyShot_x.y.z_x64-setup.exe`. No admin rights needed |
| **macOS** 11 or later, Apple silicon or Intel | `SkyShot_x.y.z_universal.dmg`. Open it and drag SkyShot into Applications |
| **Linux** with X11 | `.AppImage` to run without installing, `.deb` for Ubuntu and Debian, or `.rpm` for Fedora |

SkyShot isn't code-signed yet, so your system may warn you the first time you open it:

- **Windows:** choose **More info**, then **Run anyway**.
- **macOS:** close the message, open **System Settings > Privacy & Security**, and choose **Open Anyway** next to SkyShot.
- **Linux:** make the AppImage executable first, with `chmod +x SkyShot_*.AppImage`.

Only download SkyShot from this repository. Every file is built from this code by [GitHub Actions](.github/workflows/release.yml), and `SHA256SUMS.txt` lists its checksum.

When SkyShot opens:

1. Choose **Connect**, paste a key from your AI provider, and pick a model.
2. Try "Open Calculator".
3. Try something bigger, such as "open Notepad and write a shopping list", and interrupt it halfway.

**On a Mac**, SkyShot asks for two permissions the first time you give it a task: Accessibility, to use the mouse and keyboard, and Screen Recording, to see the screen. Turn both on, then reopen SkyShot.

**On Linux**, choose an X11 (Xorg) session when you sign in. Wayland doesn't let apps control each other, so SkyShot can't work there yet.

## Using it

<img src="docs/home.jpg" width="560" alt="SkyShot's floating prompt bar, asking What can I do for you?">

Type in the bar, or click the round button to talk. While SkyShot works, it shrinks to a small pill:

<img src="docs/bar.jpg" width="440" alt="The status pill while SkyShot works, with buttons to talk, type, pause and stop">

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

| Where it runs | Choices |
| --- | --- |
| In the cloud, with your key | Anthropic, OpenAI, Google Gemini, Groq, OpenRouter, Cerebras, xAI, Mistral, DeepSeek |
| On your computer | Ollama, LM Studio |
| Anywhere else | Any server that speaks the OpenAI format |

Pick a fast model that can see images. Most of the time a task takes is the model's time, so this matters more than any other setting. For text-only models, turn off **Send screenshots to the model** and SkyShot works from the list of controls instead.

**Thinking** starts at Instant and steps up by itself when something isn't working.

### Voice

Click the microphone and talk. Detecting speech happens on your computer. Turning it into text uses a Groq, OpenAI, Gemini or Mistral key, or your own local server.

## How fast is it?

This is what SkyShot adds to each step, not counting the model. Measured on Windows with a release build at 1920×1080, with a browser window of 99 controls in front:

| Step | Median | 95th percentile |
| --- | ---: | ---: |
| Capture and compress the screen | 40.7 ms | 45.3 ms |
| Read the window's controls | 44.5 ms | 49.2 ms |
| Check whether the screen changed | 14.4 ms | 23.0 ms |
| Understand a simple command | 0.001 ms | 0.001 ms |

In the end-to-end test, the first action landed 512 ms in, while the scripted model was still writing. Interrupting it mid-typing took 3 to 26 ms, and a full stop took 14 to 55 ms.

These are from one PC. Get your own numbers with:

```sh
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

- **Seeing.** The system's accessibility service gives a numbered list of controls, so the model says "click 12" instead of guessing coordinates. A screenshot goes along with it.
- **Acting.** The model streams plain JSON lines, parsed as they arrive. No tool-calling support is needed, which is why nearly any model works.
- **Finishing.** SkyShot doesn't take the model's word for it. If an action failed, or the screen never changed, "done" is refused and the model has to look again.
- **Typing.** Characters are read back from the field where the app allows it, so garbled text is caught before Enter is pressed. If another window comes to the front, typing stops.
- **Staying visible.** SkyShot shows up normally in your screenshots and recordings. It only blanks itself out of the copy the model sees.

| Path | What's there |
| --- | --- |
| [`crates/engine`](crates/engine/src) | Screen reading, input, model providers, voice, safety, the agent loop |
| [`crates/engine/src/sys`](crates/engine/src/sys) | The parts that differ between Windows, macOS and Linux |
| [`apps/desktop/src`](apps/desktop/src) | The interface |
| [`apps/desktop/src-tauri`](apps/desktop/src-tauri/src/main.rs) | Window, tray and hotkey |

## Safety and privacy

<img src="docs/approval.jpg" width="440" alt="SkyShot asking for approval before clicking Send, with Don't and Allow buttons">

- **Approvals are code, not a prompt**, so text on a web page can't talk SkyShot out of asking. They match button names in English and about a dozen other languages, card and one-time-code fields, and known terminals, which means an unusual or unlabelled button can slip through. Watch it when the stakes are high.
- **Password fields** are never typed into.
- **Your screen goes to the provider you choose**, and nowhere else. Use Ollama or LM Studio to keep it on your computer.
- **Keys** are kept in your system's own key store: Credential Manager on Windows, the Keychain on a Mac, the keyring on Linux.
- **No telemetry**, and no account.

## Status

This is version 1.0 and it's new. The engine is covered by unit tests and an end-to-end test that uses the real mouse and keyboard with a scripted model. Not yet tested: live runs against each provider, voice with a real microphone, and multi-monitor setups. If something breaks, please [open an issue](https://github.com/harshsinghsv/skyshot/issues) with the provider and model you used.

Windows is the most tested system. macOS and Linux support is newer. On Linux, how well SkyShot reads an app depends on the app: GTK and Qt apps are usually fine, while Chrome and Electron apps may need to be started with `--force-renderer-accessibility`.

On Windows, SkyShot can't control apps running as administrator unless it is too.

## Build it yourself

You need [Rust](https://rustup.rs) and [Node.js 20+](https://nodejs.org).

| System | Also needed |
| --- | --- |
| Windows 10 or 11 | Nothing |
| macOS 11 or later | Xcode's command line tools: `xcode-select --install` |
| Linux with X11 | On Ubuntu or Debian: `sudo apt install libwebkit2gtk-4.1-dev libayatana-appindicator3-dev librsvg2-dev libasound2-dev libssl-dev` |

```sh
git clone https://github.com/harshsinghsv/skyshot
cd skyshot/apps/desktop
npm install
npm run tauri dev
```

To build an installer, run `npm run tauri build`. You get a `.exe` on Windows, a `.dmg` on a Mac, and `.deb`, `.rpm` and `.AppImage` files on Linux.

## Development

```sh
cargo test -p skyshot-engine
```

The end-to-end test takes over your mouse for about 20 seconds. On Linux it needs Python with GTK 3, and on a Mac the Swift compiler:

```sh
cargo run --release -p skyshot-engine --example e2e
```

On Windows, this one checks typing in the real Notepad, using your keyboard for about 15 seconds:

```powershell
cargo run --release -p skyshot-engine --example typing
```

The [landing page](docs/index.html) is plain HTML and CSS with no build step. To see it, run `python -m http.server --directory docs` and open `http://localhost:8000`.

To add a provider, add an entry to `PRESETS` in [`provider.rs`](crates/engine/src/provider.rs).

## License

[MIT](LICENSE)
