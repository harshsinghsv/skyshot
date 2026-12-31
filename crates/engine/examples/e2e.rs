//! End-to-end check with real mouse, keyboard and screen reading. Only the model is
//! scripted. Takes about 40 seconds, during which it uses your mouse:
//!
//!     cargo run --release -p skyshot-engine --example e2e

use std::process::{Child, Command};
use std::sync::Arc;
use std::time::{Duration, Instant};

use parking_lot::Mutex;
use serde_json::{json, Value};
use skyshot_engine::eyes::{self, El, Eyes};
use skyshot_engine::{win, Config, Engine, Event};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpListener;

type Requests = Arc<Mutex<Vec<(Instant, Value)>>>;

/// Number of the control whose line contains `needle`.
fn id(screen: &str, needle: &str) -> u32 {
    screen
        .lines()
        .find(|l| l.contains(needle) && l.starts_with(|c: char| c.is_ascii_digit()))
        .and_then(|l| l.split(' ').next()?.parse().ok())
        .unwrap_or(999)
}

/// What the scripted model says, as (delay before it in ms, text).
fn script(user: &str, turns: usize) -> Vec<(u64, String)> {
    let line = |ms, v: Value| (ms, format!("{v}\n"));
    // After something that can't be taken back it's shown the screen once more. It has to answer
    // that by reading, not by doing it again.
    if user.contains("you said done before seeing") {
        return vec![line(0, json!({"a":"done","say":"The status says so."}))];
    }
    let name = id(user, "Edit \"Name\"");
    if user.contains("THE USER JUST SAID: write banana") {
        return vec![line(0, json!({"a":"type","e":name,"t":"banana","clear":true})), line(0, json!({"a":"done","say":"Changed it to banana."}))];
    }
    if user.contains("greet Ada") {
        // The pauses mimic a model still writing. Actions must not wait for the end.
        return vec![
            line(0, json!({"a":"type","e":name,"t":"Ada नमस्ते","clear":true})),
            line(600, json!({"a":"click","e":id(user, "Button \"Greet\"")})),
            line(600, json!({"a":"done","say":"Greeted Ada."})),
        ];
    }
    if user.contains("warm up") {
        return vec![line(0, json!({"a":"type","e":name,"t":"Ready तैयार","clear":true})), line(0, json!({"a":"done","say":"Warm."}))];
    }
    if user.contains("write a long essay") {
        return vec![line(0, json!({"a":"type","e":name,"t":"apple ".repeat(900),"clear":true}))];
    }
    if user.contains("tidy up") {
        return vec![line(0, json!({"a":"click","e":id(user, "Button \"Delete\"")})), line(0, json!({"a":"done","say":"Tidied."}))];
    }
    if user.contains("fill in the secret") {
        return if turns == 0 {
            vec![line(0, json!({"a":"type","e":id(user, "Edit \"Secret\""),"t":"hunter2"})), line(0, json!({"a":"done","say":"x"}))]
        } else {
            vec![line(0, json!({"a":"fail","say":"You'll need to type that yourself."}))]
        };
    }
    if user.contains("press the dud") {
        return if turns == 0 {
            vec![line(0, json!({"a":"key","k":"f9"})), line(0, json!({"a":"done","say":"wrongly claimed"}))]
        } else {
            vec![line(0, json!({"a":"done","say":"checked"}))]
        };
    }
    // The same errand twice, each reply starting after a second as a quick model's would:
    // once looking at every new screen, and once written in one go.
    if user.contains("save the city step by step") {
        let city = id(user, "Edit \"City\"");
        return match turns {
            0 => vec![line(1000, json!({"a":"click","e":id(user, "Button \"More\"")}))],
            _ if city == 999 => vec![line(1000, json!({"a":"wait","ms":100}))],
            _ if user.contains("Saved Pune") => vec![line(1000, json!({"a":"done","say":"Saved."}))],
            _ => vec![line(1000, json!({"a":"type","e":city,"t":"Pune"})), line(20, json!({"a":"click","e":id(user, "Button \"Save\"")}))],
        };
    }
    if user.contains("save the city in one go") {
        return vec![
            line(1000, json!({"a":"click","e":id(user, "Button \"More\"")})),
            line(20, json!({"a":"type","name":"City","t":"Pune"})),
            line(20, json!({"a":"click","name":"Save"})),
            line(20, json!({"a":"expect","t":"Saved Pune"})),
            line(20, json!({"a":"done","say":"Saved."})),
        ];
    }
    // Looks while "More" is still opening, and gives up on what isn't there yet.
    if user.contains("find the city") {
        return match turns {
            0 => vec![line(0, json!({"a":"click","e":id(user, "Button \"More\"")}))],
            _ if id(user, "Edit \"City\"") == 999 => vec![line(0, json!({"a":"fail","say":"No city here."}))],
            _ => vec![line(0, json!({"a":"done","say":"Found it."}))],
        };
    }
    // The same with something that never shows in the picture, only in the list.
    if user.contains("find the sign") {
        return match turns {
            0 => vec![line(0, json!({"a":"click","e":id(user, "Button \"Nothing\"")}))],
            _ if id(user, "Button \"Late sign\"") == 999 => vec![line(0, json!({"a":"fail","say":"No sign here."}))],
            _ => vec![line(0, json!({"a":"done","say":"Found it."}))],
        };
    }
    if user.contains("press the missing one") {
        return if turns < 2 {
            vec![line(0, json!({"a":"click","name":"Nowhere"})), line(0, json!({"a":"done","say":"wrongly claimed"}))]
        } else {
            vec![line(0, json!({"a":"done","say":"checked"}))]
        };
    }
    // Another window comes up before the answer does, or halfway through it.
    if user.contains("write lost") {
        if user.contains("Active window: \"SkyShot Other Window") {
            return vec![line(0, json!({"a":"done","say":"Saw the other one."}))];
        }
        let late = user.contains("halfway");
        return vec![line(if late { 0 } else { 2500 }, json!({"a":"think","t":"Writing it."})), line(if late { 2500 } else { 0 }, json!({"a":"type","t":"lost"})), line(0, json!({"a":"done","say":"wrongly claimed"}))];
    }
    // By its place alone, which has to be right on any monitor.
    if user.contains("press the place") {
        let at = user.lines().find(|l| l.contains("Button \"Greet\"")).and_then(|l| l.rsplit_once('@')?.1.split([',', ' ']).map(|n| n.parse().ok()).collect::<Option<Vec<f64>>>()).unwrap_or(vec![0.0, 0.0]);
        return vec![line(0, json!({"a":"click","x":at[0],"y":at[1],"what":"Greet button"})), line(0, json!({"a":"done","say":"Pressed."}))];
    }
    if user.contains("wipe it by name") {
        return vec![line(0, json!({"a":"click","name":"Delete"})), line(0, json!({"a":"done","say":"Wiped."}))];
    }
    if user.contains("sign in by name") {
        return if turns == 0 {
            vec![line(0, json!({"a":"type","name":"Secret","t":"hunter2"})), line(0, json!({"a":"done","say":"x"}))]
        } else {
            vec![line(0, json!({"a":"fail","say":"You'll need to type that yourself."}))]
        };
    }
    vec![line(0, json!({"a":"fail","say":"unscripted"}))]
}

async fn serve(l: TcpListener, seen: Requests) {
    loop {
        let Ok((mut s, _)) = l.accept().await else { return };
        let seen = seen.clone();
        tokio::spawn(async move {
            let mut buf = Vec::new();
            let mut tmp = vec![0; 65536];
            loop {
                let Ok(n) = s.read(&mut tmp).await else { return };
                if n == 0 {
                    return;
                }
                buf.extend_from_slice(&tmp[..n]);
                let Some(h) = buf.windows(4).position(|w| w == b"\r\n\r\n") else { continue };
                let head = String::from_utf8_lossy(&buf[..h]).to_lowercase();
                if !head.starts_with("post") {
                    let _ = s.write_all(b"HTTP/1.1 200 OK\r\ncontent-length: 0\r\nconnection: close\r\n\r\n").await;
                    return;
                }
                let len: usize = head.lines().find_map(|l| l.strip_prefix("content-length: ")).and_then(|v| v.trim().parse().ok()).unwrap_or(0);
                if buf.len() < h + 4 + len {
                    continue;
                }
                let req: Value = serde_json::from_slice(&buf[h + 4..h + 4 + len]).unwrap();
                seen.lock().push((Instant::now(), req.clone()));
                // Reject an option, as real models do, so the retry path is covered too.
                if req.get("reasoning_effort").is_some() {
                    let b = r#"{"error":{"message":"Unsupported parameter: reasoning_effort"}}"#;
                    let _ = s.write_all(format!("HTTP/1.1 400 Bad Request\r\ncontent-length: {}\r\nconnection: close\r\n\r\n{b}", b.len()).as_bytes()).await;
                    return;
                }
                let msgs = req["messages"].as_array().unwrap();
                let c = &msgs.last().unwrap()["content"];
                let user = c.as_str().or(c[0]["text"].as_str()).unwrap().to_string();
                let turns = msgs.iter().filter(|m| m["role"] == "assistant").count();
                let _ = s.write_all(b"HTTP/1.1 200 OK\r\ncontent-type: text/event-stream\r\nconnection: close\r\n\r\n").await;
                for (ms, text) in script(&user, turns) {
                    tokio::time::sleep(Duration::from_millis(ms)).await;
                    let d = json!({"choices":[{"delta":{"content":text}}]});
                    if s.write_all(format!("data: {d}\n\n").as_bytes()).await.is_err() {
                        return;
                    }
                }
                let _ = s.write_all(b"data: [DONE]\n\n").await;
                return;
            }
        });
    }
}

/// The harmless window to operate, built with what each system already has.
fn test_window() -> Command {
    // The desktop app runs this file too, from its own folder.
    let up = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).ancestors();
    let dir = up.map(|d| d.join("crates/engine/examples")).find(|d| d.is_dir()).expect("the examples");
    let (program, args, file) = if cfg!(windows) {
        ("powershell", &["-NoProfile", "-ExecutionPolicy", "Bypass", "-WindowStyle", "Hidden", "-File"][..], "target.ps1")
    } else if cfg!(target_os = "macos") {
        ("swift", &[][..], "target.swift")
    } else {
        ("python3", &[][..], "target.py")
    };
    let mut c = Command::new(program);
    c.args(args).arg(dir.join(file));
    c
}

/// The test windows, so that every way out can close them.
static APP: Mutex<Vec<Child>> = Mutex::new(Vec::new());

fn quit(code: i32) -> ! {
    for mut app in APP.lock().drain(..) {
        let _ = app.kill();
    }
    std::process::exit(code)
}

/// Makes one wide screen into two monitors, and puts the test window on the second.
#[cfg(target_os = "linux")]
fn two_monitors(target: isize, other: isize) -> Option<()> {
    use x11rb::protocol::randr::{ConnectionExt as _, MonitorInfo};
    use x11rb::protocol::xproto::{ConfigureWindowAux, ConnectionExt as _};
    use x11rb::{connection::Connection, wrapper::ConnectionExt as _};
    let (c, n) = x11rb::connect(None).ok()?;
    let s = &c.setup().roots[n];
    let (root, half, h) = (s.root, s.width_in_pixels / 2, s.height_in_pixels);
    let outputs = c.randr_get_screen_resources(root).ok()?.reply().ok()?.outputs;
    for (name, x, outputs) in [("left", 0, outputs), ("right", half as i16, vec![])] {
        let name = c.intern_atom(false, name.as_bytes()).ok()?.reply().ok()?.atom;
        let m = MonitorInfo { name, primary: x == 0, automatic: false, x, y: 0, width: half, height: h, width_in_millimeters: 300, height_in_millimeters: 200, outputs };
        c.randr_set_monitor(root, m).ok()?.check().ok()?;
    }
    for (w, x) in [(target, half as i32 + 200), (other, 100)] {
        c.configure_window(w as u32, &ConfigureWindowAux::new().x(x).y(120)).ok()?;
    }
    c.sync().ok()
}

struct Bench {
    engine: Engine,
    log: Arc<Mutex<Vec<(Instant, Event)>>>,
    eyes: Eyes,
    target: isize,
    failures: u32,
}

impl Bench {
    fn check(&mut self, what: &str, ok: bool, detail: impl std::fmt::Display) {
        println!("  {} {what} {detail}", if ok { "PASS" } else { "FAIL" });
        self.failures += !ok as u32;
    }

    fn control(&self, kind: &str, name: &str) -> El {
        let els = self.eyes.snap(vec![self.target], win::display_of(self.target), true).unwrap_or_default();
        els.into_iter().find(|e| e.kind == kind && e.name.starts_with(name)).unwrap_or_default()
    }

    async fn until(&self, secs: u64, f: impl Fn(&Event) -> bool) -> Option<Instant> {
        let t0 = Instant::now();
        while t0.elapsed() < Duration::from_secs(secs) {
            if let Some((t, _)) = self.log.lock().iter().find(|(_, e)| f(e)) {
                return Some(*t);
            }
            tokio::time::sleep(Duration::from_millis(3)).await;
        }
        None
    }

    async fn start(&self, goal: &str) -> Instant {
        while self.engine.running() {
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
        self.engine.forget(); // the script matches on words, so earlier tasks would confuse it
        win::activate(self.target);
        tokio::time::sleep(Duration::from_millis(120)).await;
        self.log.lock().clear();
        println!("\n\"{goal}\"");
        let t = Instant::now();
        self.engine.submit(goal);
        t
    }

    async fn finish(&self) -> (String, String) {
        self.until(12, |e| matches!(e, Event::Finished { .. })).await;
        let log = self.log.lock().clone();
        match log.iter().rev().find(|(_, e)| matches!(e, Event::Finished { .. })) {
            Some((_, Event::Finished { status, message, .. })) => (status.to_string(), message.clone()),
            _ => {
                println!("  Timed out. Events so far (move nothing while this runs):");
                for (_, e) in &log {
                    println!("    {e:?}");
                }
                quit(1);
            }
        }
    }
}

#[tokio::main]
async fn main() {
    win::dpi_aware();
    run(|_| {}, |_| 0).await
}

/// `watch` hears every event. `before` gets the test window ahead of the first task, and says
/// how many checks of its own failed.
pub async fn run(watch: impl Fn(&Event) + Send + Sync + 'static, before: impl FnOnce(isize) -> u32) {
    let l = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let base = format!("http://{}/v1", l.local_addr().unwrap());
    let seen: Requests = Default::default();
    tokio::spawn(serve(l, seen.clone()));

    if let Err(e) = skyshot_engine::sys::ready() {
        println!("Can't run here: {e}");
        std::process::exit(2);
    }
    APP.lock().push(test_window().env("TARGET_TITLE", "SkyShot Other Window").spawn().unwrap());
    APP.lock().push(test_window().spawn().unwrap());
    let (mut target, mut other) = (0, 0);
    for _ in 0..300 {
        tokio::time::sleep(Duration::from_millis(100)).await;
        for w in win::list() {
            if w.title.starts_with("SkyShot Test Target") {
                target = w.hwnd;
            } else if w.title.starts_with("SkyShot Other Window") {
                other = w.hwnd;
            }
        }
        if target != 0 && other != 0 {
            break;
        }
    }
    if target == 0 || other == 0 {
        println!("The test window didn't open.");
        quit(1);
    }

    #[cfg(target_os = "linux")]
    if std::env::var_os("TWO_MONITORS").is_some() {
        if two_monitors(target, other).is_none() {
            println!("Couldn't make two monitors.");
            quit(1);
        }
        std::thread::sleep(Duration::from_millis(500));
        let (a, b) = (win::display_of(target), win::display_of(other));
        println!("the test window is on {a:?}, the other one on {b:?}");
        if a.x == 0 || a == b {
            println!("The windows aren't on two monitors.");
            quit(1);
        }
    }

    let mut cfg = Config { provider: "custom".into(), ..Default::default() };
    cfg.bases.insert("custom".into(), base);
    cfg.models.insert("custom".into(), "scripted".into());
    let log: Arc<Mutex<Vec<(Instant, Event)>>> = Default::default();
    let sink = log.clone();
    let engine = Engine::new(cfg, tokio::runtime::Handle::current(), move |e| {
        watch(&e);
        sink.lock().push((Instant::now(), e))
    });
    let failures = before(target);
    let mut b = Bench { engine, log, eyes: Eyes::new(), target, failures };

    // The first keystrokes after a Mac starts can take a second longer, whoever types them.
    // That's the system loading, so it's shown but not held against the timing below.
    let t = b.start("warm up").await;
    let (s, m) = b.finish().await;
    b.check("warms up", s == "done", format!("({s}: {m}, {:?})", t.elapsed()));

    // Actions run while the model is still writing.
    let t = b.start("greet Ada").await;
    let first = b.until(8, |e| matches!(e, Event::Action { n: 1, .. })).await;
    let (s, m) = b.finish().await;
    let end = t.elapsed();
    println!("  requests at {:?}", seen.lock().iter().map(|(at, _)| *at - t).collect::<Vec<_>>());
    for (at, e) in b.log.lock().iter() {
        println!("  {:>6} ms {}", (*at - t).as_millis(), format!("{e:?}").chars().take(110).collect::<String>());
    }
    b.check("finishes", s == "done" && m == "Greeted Ada.", format!("({s}: {m})"));
    let first = first.map_or(Duration::MAX, |f| f - t);
    let asked = seen.lock().last().map_or(Duration::ZERO, |(at, _)| *at - t);
    b.check("first action lands before the reply ends", first < asked + Duration::from_millis(1100), format!("(first {first:?}, whole task {end:?}, of which 1.2 s is scripted model time)"));
    let v = b.control("Edit", "Name").value;
    b.check("typed Unicode exactly", v == "Ada नमस्ते", format!("({v:?})"));
    let st = b.control("Text", "Status").name;
    b.check("clicked the right button", st.contains("Greet Ada"), format!("({st:?})"));
    let n = seen.lock().len();
    b.check("dropped the unsupported option and retried", n >= 2 && seen.lock().last().unwrap().1.get("reasoning_effort").is_none(), format!("({n} requests)"));
    let image = |r: &Value| r["messages"].as_array().unwrap().last().unwrap()["content"][1]["image_url"].is_object();
    b.check("sent the list alone, since it says enough", !image(&seen.lock().last().unwrap().1), "");

    b.start("find the city").await;
    let (st, m) = b.finish().await;
    b.check("looks again before giving up", m == "Found it.", format!("({st}: {m})"));
    b.start("find the sign").await;
    let (st, m) = b.finish().await;
    b.check("reads the list again before giving up", m == "Found it.", format!("({st}: {m})"));

    // Every reply costs a second here, so the number of them is what counts.
    let mut took = Vec::new();
    for goal in ["save the city step by step", "save the city in one go"] {
        let from = seen.lock().len();
        let t = b.start(goal).await;
        let (s, m) = b.finish().await;
        let end = t.elapsed();
        took.push(end);
        for (at, e) in b.log.lock().iter().filter(|(_, e)| matches!(e, Event::Action { .. })) {
            println!("  {:>6} ms {}", (*at - t).as_millis(), format!("{e:?}").chars().take(110).collect::<String>());
        }
        let st = b.control("Text", "Status").name;
        b.check(goal, s == "done" && st.contains("Saved Pune"), format!("({s}: {m}, {st:?}, {} replies, {end:?})", seen.lock().len() - from));
    }
    b.check("one go is quicker", took[1] < took[0], format!("({:?} instead of {:?})", took[1], took[0]));

    // A name that isn't there ends the plan.
    // One miss is told in words, which is quicker. A second one needs a look,
    // and so does whatever is asked after that.
    let from = seen.lock().len();
    let t = b.start("press the missing one").await;
    let (s, m) = b.finish().await;
    let pictures: Vec<_> = seen.lock()[from..].iter().map(|(_, r)| image(r)).collect();
    b.check("sends a picture once a name is missing twice", s == "done" && m == "checked" && pictures.len() > 2 && pictures.iter().enumerate().all(|(i, p)| *p == (i > 1)), format!("({s}: {m}, pictures {pictures:?}, {:?})", t.elapsed()));

    for (_, r) in &seen.lock()[from + 2..] {
        let c = &r["messages"].as_array().unwrap().last().unwrap()["content"];
        let text = c.as_str().or(c[0]["text"].as_str()).unwrap_or("");
        println!("    after that, effort {}: {}", r["reasoning_effort"], text.chars().take(200).collect::<String>().replace('\n', " | "));
    }

    // The safety rules see the control itself, however it was asked for.
    b.start("wipe it by name").await;
    let asked = b.until(6, |e| matches!(e, Event::Approval { .. })).await.is_some();
    b.engine.submit("no");
    let (s, _) = b.finish().await;
    b.check("asks before Delete when it's named, too", asked && s == "stopped", format!("({s})"));
    b.start("sign in by name").await;
    let (s, m) = b.finish().await;
    b.check("won't type into a password field by name", s == "failed" && m.contains("yourself"), format!("({s}: {m})"));

    b.start("press the place").await;
    let (s, m) = b.finish().await;
    let st = b.control("Text", "Status").name;
    b.check("clicks a place by its position", s == "done" && st.contains("Greet"), format!("({s}: {m}, {st:?})"));

    // What was meant for one window must never land in another.
    for goal in ["write lost at once", "write lost halfway"] {
        let from = seen.lock().len();
        b.start(goal).await;
        tokio::time::sleep(Duration::from_millis(900)).await;
        win::activate(other);
        let (s, m) = b.finish().await;
        let els = b.eyes.snap(vec![other], win::display_of(other), true).unwrap_or_default();
        let there = els.into_iter().find(|e| e.kind == "Edit" && e.name.starts_with("Name")).map(|e| e.value).unwrap_or_default();
        let here = b.control("Edit", "Name").value;
        b.check(&format!("notices another window: {goal}"), s == "done" && m == "Saw the other one." && !there.contains("lost") && !here.contains("lost"), format!("({s}: {m}, {there:?}, {here:?}, {} requests)", seen.lock().len() - from));
    }

    // Interrupting mid-keystroke redirects the same run.
    b.start("write a long essay").await;
    tokio::time::sleep(Duration::from_millis(900)).await;
    let t = Instant::now();
    b.engine.submit("write banana instead");
    let cut = b.until(3, |e| matches!(e, Event::Action { ok: false, .. })).await;
    let (s, m) = b.finish().await;
    b.check("stops typing at once", cut.is_some_and(|c| c - t < Duration::from_millis(60)), format!("({:?})", cut.map(|c| c - t)));
    let v = b.control("Edit", "Name").value;
    let typed: Vec<u64> = b.log.lock().iter().filter_map(|(_, e)| if let Event::Action { ok: true, ms, .. } = e { Some(*ms) } else { None }).collect();
    println!("  typing banana took {typed:?} ms");
    b.check("follows the new instruction", s == "done" && v == "banana", format!("({s}: {m}, box says {v:?})"));

    // Stop.
    b.start("write a long essay").await;
    tokio::time::sleep(Duration::from_millis(900)).await;
    let t = Instant::now();
    b.engine.submit("stop!");
    let (s, _) = b.finish().await;
    let took = t.elapsed();
    b.check("stops", s == "stopped" && took < Duration::from_millis(150), format!("({s} after {took:?})"));

    // Risky click: declined, then allowed.
    for reply in ["no", "yes"] {
        b.start("tidy up").await;
        let asked = b.until(6, |e| matches!(e, Event::Approval { .. })).await.is_some();
        b.engine.submit(reply);
        let (s, _) = b.finish().await;
        let st = b.control("Text", "Status").name;
        b.check(&format!("asks before Delete, and \"{reply}\" is respected"), asked && st.contains("Delete") == (reply == "yes"), format!("({s}, {st:?})"));
    }

    if cfg!(target_os = "macos") {
        let els = b.eyes.snap(vec![b.target], win::display_of(b.target), true).unwrap_or_default();
        let rows: Vec<Vec<&str>> = eyes::rows(&els).iter().filter(|r| r.len() > 1).map(|r| r.iter().map(|e| e.name.as_str()).collect()).collect();
        b.check("reads a table row by row", rows.contains(&vec!["Ana Torres", "B", "10"]) && rows.contains(&vec!["Dana Popescu", "D", "7"]), format!("({rows:?})"));
    }

    // Password fields are off limits.
    b.start("fill in the secret").await;
    let (s, m) = b.finish().await;
    b.check("won't type into a password field", s == "failed" && m.contains("yourself"), format!("({s}: {m})"));

    // "Done" is not believed when nothing happened.
    // Several times over, so a blinking text cursor gets its chance to fool it.
    let mut fooled = 0;
    for _ in 0..5 {
        b.start("press the dud").await;
        let (s, m) = b.finish().await;
        fooled += (s != "done" || m != "checked") as u32;
    }
    b.check("double-checks a claim of success when the screen didn't change", fooled == 0, format!("(fooled {fooled} of 5 times)"));

    println!("\n{}", if b.failures == 0 { "All good.".into() } else { format!("{} failed", b.failures) });
    quit((b.failures > 0) as i32);
}
