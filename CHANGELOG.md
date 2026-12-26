# Changelog

## [1.1.3] - 2026-12-26

- Much faster when a service refuses screenshots, as NVIDIA does for some models at times. SkyShot goes on without the picture at once, and leaves pictures out for a while.
- SkyShot tells the model which steps already worked, so smaller models stop repeating a finished task.
- A button or text that never shows up is given up on sooner.
- SkyShot looks again before giving up on a screen that was still opening.

### Good to know
- Voice with a real microphone and full tasks with each provider still need more testing.

## [1.1.2] - 2026-12-26

- Tasks that cross several screens take fewer replies from the model. It can now name a button or field that isn't on screen yet, and SkyShot waits for it to appear.
- Screenshots are sent only when the list of buttons and fields isn't enough, which makes requests smaller and keeps more of your screen on your computer.
- The model can check that something really shows up on screen before it says it's done.
- NVIDIA is on the list of providers. If you had added it as a custom endpoint, SkyShot moves your key and model over.
- One NVIDIA key now covers typing and voice.
- Adding a key for voice no longer changes the model that does the work. Settings says who listens and who does the work.
- Clicking the microphone without a speech key opens the place to add one, instead of showing an error.
- SkyShot shows the words it heard, and says so when it didn't catch any.
- If one speech service fails, voice tries the next one you have a key for.
- When a model is slow to answer, SkyShot says so after 10 seconds, and on Instant it stops after a minute instead of waiting forever.
- A model or service that can't take pictures right now no longer ends the task. SkyShot goes on without them.

### Good to know
- Voice with a real microphone and full tasks with each provider still need more testing.

## [1.1.1] - 2026-12-26

- Groq's gpt-oss models work with screenshots turned on. They only read text, so SkyShot now leaves the screenshot out for them instead of stopping with an error. (#1)
- The model list no longer offers Orpheus, which makes speech and can't chat. Thanks to @shivansmh. (#2, #3)

### Good to know
- Voice with a real microphone and full tasks with each provider still need more testing.

## [1.1.0] - 2026-12-26

SkyShot has a new look and takes up far less of your screen.

- A much smaller window. SkyShot is now a small bar at the top of the screen that opens into a compact card when you type, and stays out of the way while it works.
- The pixel cursor from the website is now the logo in the app too. Its click sparks show what SkyShot is doing.
- Asking for an app that isn't installed now says so. "Open calculator" used to report "Done" on a PC without Calculator.
- Approvals, history and settings open from the same place, at the same narrow width.
- On Windows, clicks beside the bar go to the app underneath.
- The light look is now the default. Dark and System are still in Settings.

### Good to know
- Voice with a real microphone and full tasks with each provider still need more testing.
- On macOS and Linux, clicks right beside the bar don't reach the app underneath yet.

## [1.0.0] - 2026-12-25

The first release of SkyShot, a fast desktop agent that works your mouse and keyboard with any AI model you like.

- Runs on Windows 10 and 11, macOS 11 or later, and Linux with X11.
- Type or say what you want. Simple commands such as "open Notepad" don't use a model at all.
- Interrupt it at any time by speaking, typing or taking the mouse. Press Esc twice to stop.
- Works with Anthropic, OpenAI, Gemini, Groq, OpenRouter, Cerebras, xAI, Mistral, DeepSeek, Ollama, LM Studio and any server that speaks the OpenAI format.
- Asks before paying, sending, deleting or running terminal commands.

### Good to know
- This is a first version. It hasn't yet been tested against every provider, with a real microphone, or with several monitors.
- Windows is the most tested system. Wayland isn't supported on Linux.
