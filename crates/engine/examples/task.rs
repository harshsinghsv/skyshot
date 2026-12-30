//! Does one task from the command line and says what happened. For benchmarks such as SkyBench.
//! Nobody is there to answer questions, so a question ends it, and so does a request for approval unless APPROVE is set.
//!
//!     cargo run --release -p skyshot-engine --example task -- nvidia model-name "the task"
//!
//! The key saved in SkyShot is used. EFFORT=balanced lets the model think first.

use std::time::{Duration, Instant};

use skyshot_engine::provider::Effort;
use skyshot_engine::{win, Config, Engine, Event};

#[tokio::main]
async fn main() {
    win::dpi_aware();
    let a: Vec<String> = std::env::args().skip(1).collect();
    let [provider, model, task] = a.as_slice() else { panic!("a provider, a model and a task") };
    let mut c = Config { provider: provider.clone(), ..Config::load() };
    c.models.insert(provider.clone(), model.clone());
    c.effort = match std::env::var("EFFORT").as_deref() {
        Ok("balanced") => Effort::Balanced,
        Ok("deep") => Effort::Deep,
        _ => Effort::Instant,
    };
    let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel();
    let engine = Engine::new(c, tokio::runtime::Handle::current(), move |e| {
        let _ = tx.send(e);
    });
    tokio::time::sleep(Duration::from_millis(300)).await;
    let t = Instant::now();
    // PICK_UP goes on with the task that was cut off, and starts over if there is none.
    if std::env::var_os("PICK_UP").is_some() && engine.unfinished().as_ref() == Some(task) {
        println!("Picking it up again.");
        engine.pick_up(true);
    } else {
        engine.submit(task);
    }
    while let Some(e) = rx.recv().await {
        let at = t.elapsed().as_secs_f64();
        match e {
            Event::Action { label, ok, .. } => println!("{at:6.1}s {} {label}", if ok { " " } else { "x" }),
            Event::Approval { question } => {
                println!("{at:6.1}s asked for approval: {question}");
                // Nobody can look whether it was done, so not doing it twice comes first.
                engine.approve(std::env::var_os("APPROVE").is_some() && !question.contains("may already have been done"));
            }
            Event::Error { message } => println!("{at:6.1}s {message}"),
            Event::Finished { status, message, actions, .. } => {
                println!("{at:6.1}s {status}: {message} ({actions} actions)");
                std::process::exit((status != "done") as i32);
            }
            _ => {}
        }
    }
}
