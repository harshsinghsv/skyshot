//! Plays recordings to SkyShot as if they came from the microphone, and shows what it would do.
//! Nothing is clicked, typed or opened. Give it mono 16-bit WAV files; a name that starts with
//! `y` is meant for SkyShot and one with `n` isn't, and it counts what it got right.
//!
//!     cargo run --release -p skyshot-engine --example rehearse -- y1.wav n1.wav

use std::time::{Duration, Instant};

use skyshot_engine::{Config, Engine, Event};

#[tokio::main]
async fn main() {
    let began = Instant::now();
    let (mut right, mut all, mut waits) = (0, 0, Vec::new());
    for file in std::env::args().skip(1) {
        let wav = std::fs::read(&file).expect("the file");
        let rate = u32::from_le_bytes(wav[24..28].try_into().unwrap()) as usize;
        let data = wav.windows(4).position(|w| w == b"data").expect("a WAV file") + 8;
        let mut samples: Vec<f32> = wav[data..].chunks_exact(2).map(|b| i16::from_le_bytes([b[0], b[1]]) as f32 / 32768.0).collect();
        samples.extend(std::iter::repeat_n(0.0, rate));
        let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel();
        let engine = Engine::new(Config::load(), tokio::runtime::Handle::current(), move |e| {
            let _ = tx.send((Instant::now(), e));
        });
        let player = engine.clone();
        let playing = tokio::task::spawn_blocking(move || player.rehearse(&samples, rate));
        let (mut quiet, mut pieces, mut did, mut note) = (Instant::now(), 0, Vec::new(), String::new());
        let mut last = Instant::now();
        loop {
            // Everything is settled once nothing has happened for a while after the recording.
            let wait = if pieces == 0 || !did.is_empty() || !note.is_empty() { 1500 } else { 25000 };
            let (at, e) = match tokio::time::timeout(Duration::from_millis(200), rx.recv()).await {
                Ok(Some(x)) => x,
                _ if playing.is_finished() && last.elapsed() > Duration::from_millis(wait) => break,
                _ => continue,
            };
            last = Instant::now();
            if std::env::var_os("TRACE").is_some() && !matches!(e, Event::Level { .. }) {
                println!("   {:.1} s {e:?}", began.elapsed().as_secs_f64());
            }
            match e {
                Event::Voice { phase: "transcribing" } => (quiet, pieces) = (at, pieces + 1),
                Event::Heard { text } => did.push((text, (at - quiet).as_secs_f64() + 0.64)),
                Event::Plan { text } => print!("[{text} at {:.1} s] ", began.elapsed().as_secs_f64()),
                Event::Unnamed { .. } => note = "not for SkyShot".into(),
                Event::Error { message } => note = message,
                _ => {}
            }
        }
        let name = std::path::Path::new(&file).file_name().unwrap().to_string_lossy().to_string();
        let ok = if name.starts_with('y') { did.len() == 1 } else { did.is_empty() };
        all += 1;
        right += usize::from(ok);
        let does = did.iter().map(|(t, s)| format!("DOES {t:?} {s:.1} s after the last word")).collect::<Vec<_>>().join(", then ");
        waits.extend(did.iter().map(|d| d.1));
        println!("{} {name} in {pieces}: {does} {note}", if ok { "ok   " } else { "WRONG" });
    }
    waits.sort_by(f64::total_cmp);
    let mid = waits.get(waits.len() / 2).copied().unwrap_or(0.0);
    println!("{right} of {all} right. Half acted on within {mid:.1} s of the last word, the slowest after {:.1} s", waits.last().unwrap_or(&0.0));
}
