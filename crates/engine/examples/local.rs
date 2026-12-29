//! Times speech recognition on this computer, with the words as they came. Give it the engine's
//! folder, the model's folder and mono 16-bit WAV files. With `get`, it downloads both instead.

use std::path::Path;
use std::time::Instant;

fn main() {
    let a: Vec<String> = std::env::args().skip(1).collect();
    if a[0] == "get" {
        let rt = tokio::runtime::Runtime::new().unwrap();
        let shown = std::sync::atomic::AtomicU64::new(0);
        let t = Instant::now();
        let r = rt.block_on(skyshot_engine::local::install(|n| {
            if n / 10 != shown.swap(n, std::sync::atomic::Ordering::Relaxed) / 10 {
                println!("{n}% after {:.1} s", t.elapsed().as_secs_f64());
            }
        }));
        return println!("{r:?}, installed: {}", skyshot_engine::local::installed());
    }
    let t = Instant::now();
    let m = skyshot_engine::local::Model::load(Path::new(&a[0]), Path::new(&a[1])).expect("load");
    println!("loaded in {:.1} s", t.elapsed().as_secs_f64());
    for f in &a[2..] {
        let w = std::fs::read(f).unwrap();
        let rate = u32::from_le_bytes(w[24..28].try_into().unwrap());
        let data = w.windows(4).position(|x| x == b"data").unwrap() + 8;
        let heard: Vec<f32> = w[data..].chunks_exact(2).map(|b| i16::from_le_bytes([b[0], b[1]]) as f32 / 32768.0).collect();
        let at = |i: usize| {
            let x = i as f64 * rate as f64 / 16000.0;
            let (a, b) = (heard[x as usize], *heard.get(x as usize + 1).unwrap_or(&0.0));
            a + (b - a) * x.fract() as f32
        };
        // The app gives it a moment of silence first too, or the first word is lost.
        let mut s: Vec<f32> = std::iter::repeat_n(0.0, 4800).chain((0..heard.len() * 16000 / rate as usize).map(at)).collect();
        let spoken = s.len();
        s.extend(std::iter::repeat_n(0.0, 9600));
        let (mut ear, mut last, mut slowest, mut log) = (m.ear(), String::new(), 0.0f64, String::new());
        let t = Instant::now();
        for (i, part) in s.chunks(320).enumerate() {
            let t = Instant::now();
            ear.hear(part);
            slowest = slowest.max(t.elapsed().as_secs_f64());
            let now = ear.words();
            if now != last {
                log += &format!(" {:+.2}", ((i + 1) as f64 * 320.0 - spoken as f64) / 16000.0);
                last = now;
            }
        }
        let real = t.elapsed().as_secs_f64() / (s.len() as f64 / 16000.0);
        println!("{} | {last:?} | load {:.0}% slowest {:.0} ms | last word came at{}", Path::new(f).file_name().unwrap().to_string_lossy(), real * 100.0, slowest * 1000.0, log.rsplit(' ').next().unwrap_or(""));
    }
}
