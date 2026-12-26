//! What SkyShot itself adds to each step, without any model time. Read-only: it looks
//! at whatever is on screen and touches nothing.
//!
//!     cargo run --release -p skyshot-engine --example bench

use std::time::Instant;

use skyshot_engine::{agent::tells_enough, action::StreamParser, capture, eyes::{Eyes, Want}, reflex, win};

fn time<T>(name: &str, n: usize, mut f: impl FnMut() -> T) {
    let t = Instant::now();
    let _ = f();
    let first = t.elapsed().as_secs_f64() * 1000.0;
    let mut ms: Vec<f64> = (0..n)
        .map(|_| {
            let t = Instant::now();
            let _ = f();
            t.elapsed().as_secs_f64() * 1000.0
        })
        .collect();
    ms.sort_by(f64::total_cmp);
    println!("{name:<44} median {:>8.3} ms   p95 {:>8.3} ms   first {first:>8.3} ms", ms[n / 2], ms[(n * 95 / 100).min(n - 1)]);
}

fn main() {
    win::dpi_aware();
    let w = win::last_external().expect("open any window first");
    let area = win::display_of(w.hwnd);
    let eyes = Eyes::new();
    let n = eyes.snap(vec![w.hwnd], area, true).map_or(0, |e| e.len());
    println!("Display {}x{}, front window \"{}\" with {n} controls\n", area.w, area.h, w.process);
    time("Screenshot, scaled to 1280 px JPEG", 30, || capture::shot(area, 1280).map(|s| s.jpeg_b64.len()).ok());
    time("Change detection", 30, || capture::thumb(area).is_some());
    time("Read the control list", 30, || eyes.snap(vec![w.hwnd], area, false).map(|e| e.len()));
    time("Read the control list and the text", 30, || eyes.snap(vec![w.hwnd], area, true).map(|e| e.len()));
    let name = || Want::Named { name: "no such button".into(), field: false };
    time("Look for a control by name", 30, || eyes.find(vec![w.hwnd], area, name()).len());
    time("Find the front window", 30, win::foreground_hwnd);
    time("Check permissions", 30, || skyshot_engine::sys::ready().is_ok());
    time("Look up an API key", 10, || skyshot_engine::config::key("custom"));
    time("Recognise an instant command", 200, || reflex::plan("open notepad").is_some());
    time("Parse one streamed action", 200, || StreamParser::default().feed(r#"{"a":"type","e":4,"t":"hello world","enter":true}"#));

    println!("\nOpen windows, and whether the model would need a picture of each:");
    for w in win::list().into_iter().filter(|w| !win::minimized(w.hwnd)).take(10) {
        let area = win::display_of(w.hwnd);
        eyes.snap(vec![w.hwnd], area, true); // the first read wakes some apps up
        std::thread::sleep(std::time::Duration::from_millis(300));
        let els = eyes.snap(vec![w.hwnd], area, true).unwrap_or_default();
        let list: usize = els.iter().map(|e| e.kind.len() + e.name.len() + e.value.len() + 16).sum();
        let image = capture::shot(area, 1280).map_or(0, |s| s.jpeg_b64.len());
        let verdict = if tells_enough(Some(&w), &els) { "list is enough" } else { "needs a picture" };
        println!("{:<24} {:>3} entries   {verdict:<16} list {:>5.1} KB, picture {:>5.0} KB", w.process, els.len(), list as f64 / 1e3, image as f64 / 1e3);
    }
}
