//! Types into the real Notepad and reads the saved file back, because Windows 11's
//! Notepad garbles text that arrives too fast. Uses your keyboard for about 15 seconds:
//!
//!     cargo run --release -p skyshot-engine --example typing

use std::time::{Duration, Instant};

use skyshot_engine::eyes::Eyes;
use skyshot_engine::gate::Gate;
use skyshot_engine::hands::Hands;
use skyshot_engine::win;

fn main() {
    if !cfg!(windows) {
        println!("This one is about Notepad. The e2e example checks typing on every system.");
        return;
    }
    win::dpi_aware();
    let name = format!("skyshot-typing-{}", std::process::id());
    let file = std::env::temp_dir().join(format!("{name}.txt"));
    std::fs::write(&file, "").unwrap();
    std::process::Command::new("notepad.exe").arg(&file).spawn().unwrap();
    let ours = || win::foreground().is_some_and(|w| w.title.contains(&name));
    let wait = |ok: &dyn Fn() -> bool| {
        let t = Instant::now();
        while !ok() && t.elapsed() < Duration::from_secs(8) {
            std::thread::sleep(Duration::from_millis(30));
        }
        ok()
    };
    if !wait(&ours) {
        if let Some(w) = win::list().into_iter().find(|w| w.title.contains(&name)) {
            win::activate(w.hwnd);
        }
        assert!(wait(&ours), "Notepad didn't come to the front");
    }
    std::thread::sleep(Duration::from_millis(500));

    let gate = Gate::default();
    let hands = Hands { gate: &gate, epoch: 0 };
    let eyes = Eyes::new();
    let mut bad = 0;
    for (what, text) in [
        ("digits", "0, 1, 1, 2, 3, 5, 8, 13, 21, 34, 55, 89, 144, 233".to_string()),
        ("code", "if (a[0] != \"x\") { return ~b & 0xFF; } // <T> 100% `ok` ^_^".into()),
        ("path", r"C:\Users\new\table.txt".into()),
        ("scripts", "Ada नमस्ते “quoted” naïve 你好 😀 – done".into()),
        ("lines", "Dear Sam,\n\nSee you at 5:30 PM.\nBye".into()),
        ("long", "The quick brown fox jumps over 13 lazy dogs. ".repeat(20)),
    ] {
        assert!(ours(), "another window came to the front");
        hands.press("ctrl+a").unwrap();
        hands.press("delete").unwrap();
        let t = Instant::now();
        hands.type_text(&text).unwrap();
        let took = t.elapsed();
        // Notepad may still be working through the keys it was sent.
        let mut seen = eyes.holds(&text);
        while seen == Some(false) && t.elapsed() < took + Duration::from_secs(4) {
            std::thread::sleep(Duration::from_millis(50));
            seen = eyes.holds(&text);
        }
        let shown = t.elapsed();
        assert!(ours(), "another window came to the front");
        hands.press("ctrl+s").unwrap();
        std::thread::sleep(Duration::from_millis(700));
        let got = std::fs::read_to_string(&file).unwrap().replace("\r\n", "\n");
        let ok = got == text;
        bad += !ok as u32;
        println!("{} {what:<8} {:>4} characters sent in {took:?}, on screen by {shown:?}, read back: {seen:?}", if ok { "PASS" } else { "FAIL" }, text.chars().count());
        if !ok {
            println!("     got {got:?}");
        }
    }
    if ours() {
        hands.press("ctrl+w").unwrap();
    }
    let _ = std::fs::remove_file(&file);
    std::process::exit(bad as i32);
}
