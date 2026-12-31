//! Times speech recognition on this computer, with the words as they came. Give it a language's
//! code, its model (a `.tzf` file) and mono 16-bit WAV files. NAMES=a,b,c are names to expect;
//! NAMES=apps takes those that SkyShot would. With `get` and a code, it downloads that language.

use std::path::Path;
use std::time::Instant;

fn main() {
    let a: Vec<String> = std::env::args().skip(1).collect();
    if a[0] == "get" {
        let rt = tokio::runtime::Runtime::new().unwrap();
        let shown = std::sync::atomic::AtomicU64::new(0);
        let t = Instant::now();
        let r = rt.block_on(skyshot_engine::local::install(&a[1], |n| {
            if n / 10 != shown.swap(n, std::sync::atomic::Ordering::Relaxed) / 10 {
                println!("{n}% after {:.1} s", t.elapsed().as_secs_f64());
            }
        }));
        return println!("{r:?}, installed: {}, opens: {:?}", skyshot_engine::local::installed(&a[1]), skyshot_engine::local::load(&a[1]).map(|_| ()));
    }
    let t = Instant::now();
    let mut m = skyshot_engine::local::Model::load(Path::new(&a[1]), &a[0]).expect("load");
    match std::env::var("NAMES").as_deref() {
        Ok("apps") => {
            skyshot_engine::apps::load_index();
            let names: Vec<String> = std::iter::once("SkyShot".into()).chain(skyshot_engine::apps::names()).collect();
            eprintln!("{} names: {names:?}", names.len());
            m.expect(&names);
        }
        Ok(n) => m.expect(&n.split(',').map(String::from).collect::<Vec<_>>()),
        Err(_) => {}
    }
    eprintln!("loaded in {:.2} s", t.elapsed().as_secs_f64());
    for f in &a[2..] {
        let w = std::fs::read(f).unwrap();
        // A Mac's files have something else before the format.
        let part = |name: &[u8]| w.windows(4).position(|x| x == name).unwrap() + 8;
        let (format, data) = (part(b"fmt "), part(b"data"));
        let rate = u32::from_le_bytes(w[format + 4..format + 8].try_into().unwrap());
        let heard: Vec<f32> = w[data..].chunks_exact(2).map(|b| i16::from_le_bytes([b[0], b[1]]) as f32 / 32768.0).collect();
        let at = |i: usize| {
            let x = i as f64 * rate as f64 / 16000.0;
            let (a, b) = (heard[x as usize], *heard.get(x as usize + 1).unwrap_or(&0.0));
            a + (b - a) * x.fract() as f32
        };
        let mut s: Vec<f32> = (0..heard.len() * 16000 / rate as usize).map(at).collect();
        s.extend([0.0; 9600]);
        let (mut ear, mut slowest) = (m.ear(), 0.0f64);
        let t = Instant::now();
        for part in s.chunks(320) {
            let t = Instant::now();
            ear.hear(part);
            slowest = slowest.max(t.elapsed().as_secs_f64());
        }
        let real = t.elapsed().as_secs_f64() / (s.len() as f64 / 16000.0);
        let t = Instant::now();
        let sure = ear.sure();
        println!("{}\t{}\t{sure}\tload {:.0}%\tslowest {:.0} ms\tsure after {:.0} ms", Path::new(f).file_stem().unwrap().to_string_lossy(), ear.words(), real * 100.0, slowest * 1000.0, t.elapsed().as_secs_f64() * 1000.0);
    }
}
