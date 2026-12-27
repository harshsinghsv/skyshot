//! What SkyShot makes of recordings: which parts it takes for speech, and with a provider named,
//! what it understands and whether it would act. Give it mono 16-bit WAV files.
//!
//!     cargo run --release -p skyshot-engine --example ears -- clip.wav [--with nvidia]

use std::time::Instant;

use skyshot_engine::voice::{addressed, is_noise, listen_to, meant, Heard};
use skyshot_engine::{provider, Config};

#[tokio::main]
async fn main() {
    let mut args: Vec<String> = std::env::args().skip(1).collect();
    let with = args.iter().position(|a| a == "--with").map(|i| args.drain(i..).nth(1).expect("a provider"));
    let model = with.map(|p| {
        let c = Config { stt_provider: p, ..Config::load() };
        c.speech().expect("connect it in SkyShot first").remove(0)
    });
    // The model chosen in SkyShot says what was meant for it when the name is missing.
    let judge = Config::load().model().ok();
    for file in args {
        let wav = std::fs::read(&file).expect("the file");
        let rate = u32::from_le_bytes(wav[24..28].try_into().unwrap()) as usize;
        let data = wav.windows(4).position(|w| w == b"data").expect("a WAV file") + 8;
        let samples: Vec<f32> = wav[data..].chunks_exact(2).map(|b| i16::from_le_bytes([b[0], b[1]]) as f32 / 32768.0).collect();
        let t = Instant::now();
        let heard = listen_to(&samples, rate);
        let cost = t.elapsed().as_secs_f64() / (samples.len() as f64 / rate as f64) * 100.0;
        let speech: Vec<Vec<u8>> = heard.into_iter().filter_map(|h| if let Heard::Speech(w) = h { Some(w) } else { None }).collect();
        println!("{file}: {} sentences, {:.1}% of one core", speech.len(), cost);
        for w in speech {
            let secs = (w.len() - 44) as f64 / 32000.0;
            let Some(m) = &model else {
                println!("   {secs:.1} s");
                continue;
            };
            let t = Instant::now();
            match provider::transcribe(m, w).await {
                Ok(s) => {
                    let took = t.elapsed().as_secs_f64();
                    let t = Instant::now();
                    let does = match addressed(&s) {
                        _ if is_noise(&s) => "ignored".into(),
                        Some(r) => format!("DOES {r:?}, by name"),
                        None => match &judge {
                            Some(j) => match meant(j, &s, "").await {
                                Ok(true) => format!("DOES it, judged in {:.1} s", t.elapsed().as_secs_f64()),
                                Ok(false) => format!("ignored, judged in {:.1} s", t.elapsed().as_secs_f64()),
                                Err(e) => format!("no verdict: {e}"),
                            },
                            None => "ignored".into(),
                        },
                    };
                    println!("   {secs:.1} s, understood in {took:.1} s: {s:?} -> {does}");
                }
                Err(e) => println!("   {secs:.1} s, {e}"),
            }
        }
    }
}
