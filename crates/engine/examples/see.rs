//! What SkyShot reads in an app's window, without touching it:
//!     see WORD_IN_TITLE PROGRAM [ARGUMENTS...]     starts the program, and stops it again
use skyshot_engine::{agent::{compare, reading}, eyes::{rows, Eyes}, win};
use std::time::{Duration, Instant};

fn main() {
    let a: Vec<String> = std::env::args().skip(1).collect();
    let mut app = std::process::Command::new(&a[1]).args(&a[2..]).spawn().expect("start it");
    let eyes = Eyes::new();
    let t = Instant::now();
    let w = loop {
        if let Some(w) = win::list().into_iter().find(|w| w.title.to_lowercase().contains(&a[0].to_lowercase())) {
            break Some(w);
        }
        if t.elapsed() > Duration::from_secs(25) {
            break None;
        }
        std::thread::sleep(Duration::from_millis(200));
    };
    println!("windows: {:?}", win::list().iter().map(|w| (&w.title, &w.process, w.rect)).collect::<Vec<_>>());
    if let Some(w) = w {
        std::thread::sleep(Duration::from_secs(4));
        let first = Instant::now();
        for wait in [0, 300, 500, 700, 1500, 3000] {
            // A browser on a Mac starts describing its page only once someone looks.
            std::thread::sleep(Duration::from_millis(wait));
            let t = Instant::now();
            let els = eyes.snap(vec![w.hwnd], w.rect, true);
            println!("{} controls in {} ms, {} ms after the first look", els.as_ref().map_or(0, Vec::len), t.elapsed().as_millis(), first.elapsed().as_millis());
            let els = els.unwrap_or_default();
            reading(Some(&w), &els).iter().for_each(|l| println!("> {l}"));
            if let Ok(with) = std::env::var("COMPARE") {
                println!("{:?}", compare(&[], &els, &with));
            }
            for r in rows(&els) {
                println!("{}", r.iter().map(|e| format!("{} {:?}={:?}{}{}", e.kind, e.name, e.value, if e.away != 0 { " away" } else { "" }, if e.more { " MORE" } else { "" })).collect::<Vec<_>>().join(" | "));
            }
            println!("----");
        }
    }
    let _ = app.kill();
}
