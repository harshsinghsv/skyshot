//! What SkyShot itself adds to each step, without any model time. Read-only: it looks
//! at whatever is on screen and touches nothing.
//!
//!     cargo run --release -p skyshot-engine --example bench

use std::time::Instant;

use skyshot_engine::{action::StreamParser, capture, eyes::Eyes, reflex, win};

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
    let n = eyes.snap(vec![w.hwnd], area, false).map_or(0, |e| e.len());
    println!("Display {}x{}, front window \"{}\" with {n} controls\n", area.w, area.h, w.process);
    time("Screenshot, scaled to 1280 px JPEG", 30, || capture::shot(area, 1280).map(|s| s.jpeg_b64.len()).ok());
    time("Change detection", 30, || capture::thumb(area).is_some());
    time("Read the control list", 30, || eyes.snap(vec![w.hwnd], area, false).map(|e| e.len()));
    time("Find the front window", 30, win::foreground_hwnd);
    time("Check permissions", 30, || skyshot_engine::sys::ready().is_ok());
    time("Look up an API key", 10, || skyshot_engine::config::key("custom"));
    time("Recognise an instant command", 200, || reflex::plan("open notepad").is_some());
    time("Parse one streamed action", 200, || StreamParser::default().feed(r#"{"a":"type","e":4,"t":"hello world","enter":true}"#));
}
