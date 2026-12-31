# Changelog

## [Unreleased]

- SkyShot reads the list of buttons once more before it says something isn't there, in case the window was still opening.

## [3.4.0] - 2026-12-31

- Voice without a key, also with a ChatGPT sign-in: click the microphone, pick your language, and SkyShot can hear you once it's in. That's about 35 MB, where it used to be 483 MB, and it goes on while you do other things.
- Speech on this computer now uses Telegram's TinyASR. In our tests it got more words right, and it takes far less of the processor.
- It understands 89 languages and dialects, each a download of its own under Voice in Settings. Whoever had the old, bigger download picks a language once; the old one is cleared away.
- It listens for the names of your apps and of well-known services, so those come out right more often.
- Dropdowns look like the rest of SkyShot, and rows in a list no longer touch.

## [3.3.0] - 2026-12-30

- You can see it work: SkyShot's cursor flies out of the logo to each thing it clicks, and goes back when it's done or when you take the mouse.
- The bar has more room, and its label stays visible while there is a message.
- A new version gets its own line, so it no longer pushes the microphone down. The download shows how far it is.
- SkyShot no longer takes its own bar getting smaller for a sign that something happened.

## [3.2.0] - 2026-12-30

### Safer
- "Don't delete anything" is no longer taken as leave to delete. What you say last counts.
- An "OK" or "Yes" that answers a question such as "Delete 3 files permanently?" needs your yes too, and so does replacing a file.
- Enter in a chat or comment box asks first, unless you wanted something sent.
- When the system has no name for a button, the model has to say what it sees there, and SkyShot asks if that's risky.
- The question shows which window it's about and what is filled in. If that changes while you decide, your yes no longer counts.
- When the model writes that something is wrong, it can't send the form until that is put right.
- The same form isn't sent twice without asking you.
- It looks at what "Checkout" or "Send" brought up before it says it's done.
- Card numbers and codes that are already filled in are hidden from the model's list of controls.

### Picks up where it left off
- If SkyShot closes in the middle of a task, through a crash or a power cut, it asks the next time it opens whether to go on. It knows what it had done, and asks before anything that may already have been sent or deleted.
- What a task has done so far is kept in a file on your computer while the task runs, and deleted when it ends.
- Opening something only to read it is no longer mistaken for having dealt with it.

### Keeps up with the screen
- While the model is still thinking, SkyShot watches for another window coming to the front, and asks again with the new screen. This works with any ordinary model, no live video needed.
- Nothing is typed or clicked in a window the model hasn't seen, or at a place that has changed since.

## [3.1.0] - 2026-12-29

### Lists, tables and spreadsheets
- It reads every row of a table, also the ones further down the page. Before, a long table could lose rows, and models made up what was missing.
- When there is an answer key next to the answers, your computer counts the matches. Models miscount.
- It fills a spreadsheet cell by cell and reads the cells back, so autocomplete can't turn "Ana" into "Ana Torres".
- Fixed: clearing a cell could empty the whole sheet. Clearing now only happens in a box or a cell, never in a list or a folder.
- It works things out itself instead of opening Notepad or a calculator the task has no use for.
- On a Mac, tables are read row by row too, and web pages in Chrome are read as text sooner, so fewer steps need a picture.

### Voice
- It starts sooner after you stop talking.
- "Open YouTube", a breath, then "search for…" is one request.
- A request said without the name isn't lost any more when the model is slow to answer.
- Optional: speech can be heard on your computer, with a 483 MB download. An online service still gets names right more often.

### Models
- Sign in with ChatGPT instead of pasting a key.
- With Claude, the instructions are cached, so each step costs less.

## [3.0.0] - 2026-12-29

This version is about everyday work: email, forms, lists and settings, done right and with fewer trips to the model.

### Faster everyday work
- It reads several emails, tickets or files in one go, and comes back to the list each time.
- When several items need the same step, it does that step for all of them in one go. Each click still goes through the same safety checks.
- It waits by itself until something is finished, such as an export or a download, without asking the model over and over.
- It sets sliders to the exact number you ask for.
- It looks at pictures of the screen only when the text on it isn't enough.

### More reliable
- Fixed: on a form you had filled in before, the browser's list of earlier entries could make an answer land in the wrong box. SkyShot now checks that the cursor is in the right box, and that the text arrived there.
- It knows today's date, and works out by itself how long "Mar 2021 to now" is. Before, letters could state the wrong number of years.
- It keeps its own record of which button it pressed for which item, and goes by that before it says it's done. Models sometimes remember doing things they didn't.
- Before it sends, orders or applies for something, the model has to go through the task and every box on the screen, and its answers from earlier pages of a form.
- It archives or deletes an item only after saying by name that you meant it. If it can't say so, or hasn't read something the task depends on, it asks you.
- It opens and reads all the choices before it picks one, and doesn't fill in names, numbers or addresses it hasn't read anywhere.
- When a drop-down list doesn't have the option it wants, it's told what the list does have.
- It reads back what it typed more carefully. A web page could swallow a few letters without SkyShot noticing.
- When a model hangs, SkyShot asks again instead of waiting a minute. When the service is crowded, it keeps trying, and on NVIDIA another free model stands in.
- When your daily allowance at a service is used up, it stops and tells you, instead of trying again.
- It understands replies with small mistakes in them, such as a missing quote. Longer tasks get more steps.

### DeepSeek
- DeepSeek works from the start: add a key and SkyShot picks `deepseek-flash`, the DeepSeek model trained to use a computer.

### Good to know
- On a Linux test desktop, with DeepSeek V4.1 Flash and made-up pages, the final rounds of email, support tickets, a three-page job form and choosing between CVs were right five times out of five each. It hasn't been put through these tasks on real websites, or on Windows and macOS.
- Those runs used DeepSeek through another service. DeepSeek's own service was set up from its documentation and hasn't been tried with a real key yet.

## [2.0.3] - 2026-12-27

- You no longer need to say "SkyShot". Turn on the microphone and talk. Your model tells requests from other talk in the room, so what is said near the microphone goes to it as text. For a noisy room, turn on **Only listen for "SkyShot"** in Settings.
- Fixed: SkyShot counted your own voice as room noise. If it missed your first word, it could miss the rest too.
- A pause for breath no longer splits what you say into two requests.
- When the speech service is busy or hangs, SkyShot asks again instead of losing what you said.
- An approval still needs a click or "SkyShot, yes". Only what you type or say with the name counts as permission, so an overheard "delete it" can't skip the question.

## [2.0.2] - 2026-12-27

- After a task you gave by voice, SkyShot listens for 30 seconds, so you can go on without saying its name again.
- If it hears you but you didn't start with its name, it says so. Before, it stayed silent, which looked like a broken microphone.
- It hears softer voices, quiet laptop microphones, and a quick "stop".
- It knows its name when the speech service writes it in Hindi.

## [2.0.1] - 2026-12-27

- On Windows, SkyShot reads the part of a web page you'd have to scroll to, and scrolls to a button or field there by itself. Very long pages are still read as it scrolls. The text it reads there goes to your model provider like the rest of the screen.
- What it read on another page is kept whole, including lines that repeat. Before, two jobs that both said "Full-time" became one.
- A date field shows up as one field, so the model types the date instead of opening the calendar.

### Good to know
- Reading past what's in view works on Windows only for now. It was tested on real pages in Chrome, but not yet on full tasks with an AI model.
- On 2.0.0, press **Update** in SkyShot to get this version. From anything older, download it once by hand.

## [2.0.0] - 2026-12-27

- Background noise no longer sets SkyShot off. It tells voices from fans and typing on your computer, and acts only when you start with its name: "SkyShot, open my email". You can turn that off in Settings.
- Voices in the room no longer pause a task, and a stray "yes" can't approve anything.
- An **Update** button appears when a new version is out. It downloads, checks, installs and reopens SkyShot.
- A new Windows installer in SkyShot's own style. It updates an older version in place and keeps your settings.
- Shaky connections cost less time. A stalled one is retried after 2.5 seconds instead of failing after 8.
- On NVIDIA, SkyShot suggests the model that did best in our tests, and that model starts answering sooner.
- SkyShot remembers what it read on one page while it works on another, so it can copy details from a document into a form.
- Date fields in the browser are filled in box by box, in the order your browser shows them. This works when the browser is in English.
- Long lines of text are read in full instead of being cut short.

### Good to know
- To get this version, download it once by hand. After that, the Update button does it.
- Voice was tested with computer-made speech over fan and typing noise. Music, and a real microphone in a busy room, still need more testing.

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
