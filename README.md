<div align="center">

<a href="https://skyshot.harshhh.me/"><img src="docs/readme/hero.webp" width="100%" alt="SkyShot. Say it. It’s done. Tell SkyShot what you need, by voice or text. It clicks and types for you across your desktop."></a>

<br>

**[Download for Windows](https://github.com/harshsinghsv/skyshot/releases/download/v3.3.0/SkyShot_3.3.0_x64-setup.exe)** &nbsp;·&nbsp; **[macOS](https://github.com/harshsinghsv/skyshot/releases/download/v3.3.0/SkyShot_3.3.0_universal.dmg)** &nbsp;·&nbsp; **[Linux](https://github.com/harshsinghsv/skyshot/releases/download/v3.3.0/SkyShot_3.3.0_amd64.AppImage)** &nbsp;·&nbsp; **[Website](https://skyshot.harshhh.me/)**

Free and open source. Bring your own model.

</div>

<br>

<h2 align="center">Change your mind.</h2>

<p align="center">Ask for a flight on Friday, then say “No, Saturday morning.”<br>SkyShot drops the old plan and carries on. Grab the mouse and it waits for you.</p>

<img src="docs/readme/demo.webp" width="100%" alt="SkyShot has found a Saturday morning flight to Lisbon, and is asking for approval before it clicks Pay">

<br><br>

<img src="docs/readme/speed.webp" width="53%" align="right" alt="A bullet train crossing a valley, with a note: first action in test, 512 ms">

### Already on the move.

SkyShot clicks as soon as the first instruction arrives, while the model is still writing the next one.

For simple requests like “Open Notepad” or “Undo that,” it can skip the model altogether.

[See the numbers](#speed)

<br clear="both"><br>

<img src="docs/readme/models.webp" width="53%" align="left" alt="Hot-air balloons over a lake, with a choice of cloud, local or custom models">

### Pick your model.

Choose a cloud provider or run a model on your computer. Switch right where you type, whenever you like.

Prefer to keep screenshots off? SkyShot can work from a list of buttons and fields.

[See what works](#models)

<br clear="both"><br>

<img src="docs/readme/safety.webp" width="53%" align="right" alt="A lighthouse at sunset, with a prompt: Send this email? Don’t, or Allow">

### You get the final say.

Before sending an email, making a payment, deleting a file or running a terminal command, SkyShot checks for your approval.

Keep an eye on important tasks. An unfamiliar button label can slip past the check. If SkyShot closes in the middle of a task, it offers to go on from there when you open it again.

[Read about safety](#safety-and-privacy)

<br clear="both"><br>

## Get SkyShot

| | Download | Also available |
| --- | --- | --- |
| **Windows** 10 and 11 | [**.exe**](https://github.com/harshsinghsv/skyshot/releases/download/v3.3.0/SkyShot_3.3.0_x64-setup.exe) | |
| **macOS** 11 or later, Apple silicon and Intel | [**.dmg**](https://github.com/harshsinghsv/skyshot/releases/download/v3.3.0/SkyShot_3.3.0_universal.dmg) | |
| **Linux** 64-bit, with an X11 session | [**.AppImage**](https://github.com/harshsinghsv/skyshot/releases/download/v3.3.0/SkyShot_3.3.0_amd64.AppImage) | [.deb](https://github.com/harshsinghsv/skyshot/releases/download/v3.3.0/SkyShot_3.3.0_amd64.deb), [.rpm](https://github.com/harshsinghsv/skyshot/releases/download/v3.3.0/SkyShot-3.3.0-1.x86_64.rpm) |

These are version 3.3.0. Newer versions appear on the [releases page](https://github.com/harshsinghsv/skyshot/releases/latest).

<details>
<summary><b>Seeing a security warning?</b></summary>
<br>

SkyShot isn't code-signed yet, so your system may not recognize it the first time.

- **Windows:** choose **More info**, then **Run anyway**.
- **macOS:** close the message, open **System Settings > Privacy & Security**, and choose **Open Anyway** next to SkyShot.
- **Linux:** make the AppImage executable first, with `chmod +x SkyShot_*.AppImage`.

Only download SkyShot from this repository. Every file is built from this code by [GitHub Actions](.github/workflows/release.yml), and `SHA256SUMS.txt` lists its checksum.

</details>

SkyShot looks for new versions by itself. When there is one, press **Update** and it downloads, installs and reopens. If you installed the .deb or .rpm, the button opens the download page instead.

New to this? Follow the [step-by-step Windows guide](https://skyshot.harshhh.me/windows).

When SkyShot opens:

1. Choose **Connect a model**, paste a key from your AI provider or sign in with ChatGPT, and pick a model.
2. Try "Open YouTube".
3. Try something bigger, such as "find me a flight to Lisbon on Friday", and change your mind halfway.

**On a Mac**, SkyShot asks for two permissions the first time you give it a task: Accessibility, to use the mouse and keyboard, and Screen Recording, to see the screen. Turn both on, then reopen SkyShot.

**On Linux**, choose an X11 (Xorg) session when you sign in. Wayland doesn't let apps control each other, so SkyShot can't work there yet.

## Using it

<img src="docs/readme/home.webp" width="560" alt="SkyShot's card, with Find me a flight to Lisbon on Friday typed in, and buttons for the model, settings, voice and send">

Type what you need, or click the sound wave to talk. While SkyShot works, it shrinks to a small bar at the top of the screen:

<img src="docs/readme/bar.webp" width="560" alt="The small bar while SkyShot works, with the pixel cursor logo, the word Working and a stop button">

Point at the bar to type a change, talk or pause. Drag it anywhere you like. The logo turns orange when SkyShot needs you.

| You want to | Do this |
| --- | --- |
| Open or hide SkyShot | <kbd>Ctrl</kbd> <kbd>Shift</kbd> <kbd>Space</kbd> |
| Stop right now | <kbd>Esc</kbd> twice, or say "stop" |
| Change its mind | Say or type the correction: "No, Saturday morning" |
| Pause | Say "wait", then "continue" |
| Take over for a moment | Use your mouse. It resumes about a second after you let go |
| Answer an approval | Click, or say "SkyShot, yes" or "no" |

Simple commands such as "open Notepad", "go to youtube" or "undo that" don't use a model at all.

**Voice.** Click the sound wave and talk. SkyShot works out which sentences are meant for it and ignores other talk in the room, though not perfectly. A yes to an approval needs its name: "SkyShot, yes". In a noisy room, turn on **Only listen for "SkyShot"** in Settings, and it acts only on what starts with its name.

A small neural network on your computer tells voices from noise, and only voices are sent on, including those of people nearby. The words then go to the model you chose, which decides whether they were meant for SkyShot, unless you turned on **Only listen for "SkyShot"**. Turning speech into text uses an NVIDIA, Groq, OpenAI, Gemini or Mistral key, or your own local server. It can be a different key from the one your model uses: add it under **Voice** in Settings and your model stays the same. Or have speech heard on your computer, free and without a key: click the sound wave, pick one of 89 languages and dialects, and it's ready after a download of about 35 MB. An online service may get names right more often.

## Models

| Where it runs | Choices |
| --- | --- |
| In the cloud, with your key | Anthropic, OpenAI, Google Gemini, NVIDIA, Groq, OpenRouter, Cerebras, xAI, Mistral, DeepSeek |
| On your computer | Ollama, LM Studio |
| Anywhere else | Any server that speaks the OpenAI format |

On NVIDIA, SkyShot suggests **Inkling 2 Mini**, the quickest one that got every task right in [our test](crates/engine/examples/models.rs). You can run it on any provider's models. On DeepSeek it suggests **`deepseek-flash`**, which can see screenshots and was [trained to use a computer](https://api-docs.deepseek.com/guides/computer_use). It hasn't been through our test yet.

Pick a fast model that can see images. Most of the time a task takes is the model's time, so this matters more than any other setting. For text-only models, turn off **Send screenshots to the model** and SkyShot works from the list of controls instead.

**Thinking** starts at Instant and steps up by itself when something isn't working.

## Speed

This is what SkyShot adds to each step, not counting the model. Measured on Windows with a release build at 1920×1080, with a browser window of 99 controls in front:

| Step | Median | 95th percentile |
| --- | ---: | ---: |
| Capture and compress the screen | 40.7 ms | 45.3 ms |
| Read the window's controls | 44.5 ms | 49.2 ms |
| Check whether the screen changed | 14.4 ms | 23.0 ms |
| Understand a simple command | 0.001 ms | 0.001 ms |

Asking the model takes far longer than any of these, so SkyShot asks as rarely as it can. In a test errand that opens a form, fills it in and saves, with a scripted model that takes a second to start each reply, planning it in one reply took 2.4 seconds. Looking again at each new screen took 4.4.

In the end-to-end test, the first action landed 512 ms in, while the scripted model was still writing. Interrupting it mid-typing took 3 to 26 ms, and a full stop took 14 to 55 ms.

These are from one PC. Get your own numbers with:

```sh
cargo run --release -p skyshot-engine --example bench
```

## Safety and privacy

<img src="docs/readme/approval.webp" width="560" alt="SkyShot asking for approval before it clicks Pay, with Don't and Allow buttons">

- **Approvals are code, not a prompt**, so text on a web page can't talk SkyShot out of asking. They match button names in English and about a dozen other languages, card and one-time-code fields, and known terminals, which means an unusual or unlabelled button can slip through. Watch it when the stakes are high.
- **Password fields** are never typed into.
- **Your screen goes to the provider you choose**, and nowhere else. Use Ollama or LM Studio to keep it on your computer.
- **Keys** are kept in your system's own key store: Credential Manager on Windows, the Keychain on a Mac, the keyring on Linux.
- **No telemetry**, and no account.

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

- **Seeing.** The system's accessibility service gives a numbered list of controls, so the model says "click 12" instead of guessing coordinates. A screenshot goes along only when that list isn't enough: the app reports little, something didn't work, or the model asks to look. On Windows the list also has what's further up and down a web page, so that text goes to your model provider too.
- **Acting.** The model streams plain JSON lines, parsed as they arrive. No tool-calling support is needed, which is why nearly any model works.
- **Planning ahead.** The model can name a button that isn't on screen yet, and SkyShot waits for it. So a task that crosses several screens can take one reply instead of one per screen.
- **Finishing.** SkyShot doesn't take the model's word for it. If an action failed, or the screen never changed, "done" is refused and the model has to look again.
- **Typing.** Characters are read back from the field where the app allows it, so garbled text is caught before Enter is pressed. If another window comes to the front, typing stops.
- **Staying visible.** SkyShot shows up normally in your screenshots and recordings. It only blanks itself out of the copy the model sees.

| Path | What's there |
| --- | --- |
| [`crates/engine`](crates/engine/src) | Screen reading, input, model providers, voice, safety, the agent loop |
| [`crates/engine/src/sys`](crates/engine/src/sys) | The parts that differ between Windows, macOS and Linux |
| [`apps/desktop/src`](apps/desktop/src) | The interface |
| [`apps/installer`](apps/installer/src) | The Windows installer |
| [`apps/desktop/src-tauri`](apps/desktop/src-tauri/src/main.rs) | Window, tray and hotkey |

## Status

SkyShot is new. The engine is covered by unit tests and an end-to-end test that uses the real mouse and keyboard with a scripted model. Not yet tested: live runs against each provider and multi-monitor setups. Voice has had only a short try with a real microphone, on Windows. If something breaks, please [open an issue](https://github.com/harshsinghsv/skyshot/issues) with the provider and model you used.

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

<details>
<summary><b>Tests, the landing page and adding a provider</b></summary>
<br>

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

</details>

## License

[MIT](LICENSE)

Speech on your computer is worked out by Telegram's [TinyASR](https://github.com/dkaraush/tinyasr) (Apache 2.0). A copy of its code, with small changes, is in `crates/tinyasr`. Its language downloads aren't part of SkyShot.
