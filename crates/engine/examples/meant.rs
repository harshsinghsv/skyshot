//! How well a model tells what was said to SkyShot from talk in the room, and how fast.
//! Uses made-up sentences and the key saved in SkyShot.
//!
//!     cargo run --release -p skyshot-engine --example meant -- nvidia model-a model-b
//!
//! SHOW=1 lists the mistakes. PART=1 is the half the wording was tried on, PART=2 the half kept aside.

use std::time::Instant;

use skyshot_engine::{reflex, voice, Config};

/// (meant for SkyShot, what SkyShot did just before, the sentence)
type Line = (bool, &'static str, &'static str);

const FIRST: &[Line] = &[
    (true, "", "Open YouTube."),
    (true, "", "Find me a cheap flight to Delhi on Friday."),
    (true, "", "Can you play some music?"),
    (true, "", "What's the weather tomorrow?"),
    (true, "", "Write an email to my boss saying I'm sick."),
    (true, "", "Open the latest file in my downloads."),
    (true, "", "YouTube kholo."),
    (true, "", "Mujhe Amazon par headphones dikhao."),
    (true, "", "Turn the brightness down."),
    (true, "", "Make this text bold."),
    (true, "", "I want to watch the new Dune trailer."),
    (true, "finished \"Search for headphones\"", "The second one."),
    (true, "finished \"Open my email\"", "Reply that I'll be there at five."),
    (true, "asked \"Which account should I use?\"", "The work one."),
    (true, "is working on \"Find a flight on Friday\"", "No, Saturday morning."),
    (false, "", "I think someone is outside."),
    (false, "", "Can you open the door?"),
    (false, "", "So I told him to send the money tomorrow, and he said no."),
    (false, "", "Did you eat lunch yet?"),
    (false, "", "Mummy khana bana rahi hai."),
    (false, "", "Darwaza band kar do."),
    (false, "", "And now, the headlines at nine."),
    (false, "", "I never liked that photo anyway."),
    (false, "", "Pass me the remote."),
    (false, "", "Hello? Yeah, I can hear you now."),
    (false, "", "He scored in the last minute, unbelievable."),
    (false, "", "She said she'd call me back later."),
    (false, "finished \"Open my email\"", "Dinner's ready, come down."),
    (false, "is working on \"Find a flight on Friday\"", "Are you coming to the party tonight?"),
    (false, "finished \"Play some jazz\"", "Turn off the kitchen light, will you?"),
];

const SECOND: &[Line] = &[
    (true, "", "Open Spotify and play my playlist."),
    (true, "", "Search for running shoes under five thousand."),
    (true, "", "Close all these tabs."),
    (true, "", "How do I get to the airport from here?"),
    (true, "", "Remind me what's on my calendar today."),
    (true, "", "Create a new folder called invoices."),
    (true, "", "Gaana bajao."),
    (true, "", "WhatsApp kholo aur Rahul ko message bhejo."),
    (true, "", "Translate this page into English."),
    (true, "", "I need a table with three columns here."),
    (true, "", "Zoom in a bit."),
    (true, "finished \"Open YouTube\"", "Now search for lo-fi."),
    (true, "finished \"Find a hotel in Goa\"", "Something cheaper."),
    (true, "asked \"Should I save it as a PDF?\"", "Yes, a PDF."),
    (true, "is working on \"Write an email to Maya\"", "Make it shorter."),
    (false, "", "Where did you put my keys?"),
    (false, "", "Close the window, it's cold in here."),
    (false, "", "I was on the phone with the bank for an hour."),
    (false, "", "Kal school ki chhutti hai."),
    (false, "", "Paani lao zara."),
    (false, "", "Coming up after the break, more on the election."),
    (false, "", "Stop hitting your brother."),
    (false, "", "That's what I said, but nobody listens."),
    (false, "", "Good morning, did you sleep well?"),
    (false, "", "My laptop is so old, I should get a new one."),
    (false, "", "We watched that film on Netflix last week."),
    (false, "", "Hold my bag for a second."),
    (false, "finished \"Open YouTube\"", "The baby is crying again."),
    (false, "is working on \"Write an email to Maya\"", "What time does the train leave, Dad?"),
    (false, "finished \"Search for headphones\"", "I have to go to the shop."),
];

#[tokio::main]
async fn main() {
    let mut args = std::env::args().skip(1);
    let provider = args.next().expect("a provider");
    let part = std::env::var("PART").unwrap_or_default();
    let lines: Vec<Line> = match part.as_str() {
        "1" => FIRST.to_vec(),
        "2" => SECOND.to_vec(),
        _ => [FIRST, SECOND].concat(),
    };
    let base = Config::load().endpoint(&provider).expect("connect it in SkyShot first");
    for name in args {
        let m = skyshot_engine::provider::Model { name, ..base.clone() };
        let (mut missed, mut wrong, mut failed, mut times) = (0, 0, 0, Vec::new());
        for (is, before, text) in &lines {
            if reflex::plan(text).is_some() {
                wrong += usize::from(!is);
                continue;
            }
            let t = Instant::now();
            let got = voice::meant(&m, text, before).await;
            times.push(t.elapsed().as_millis());
            match &got {
                Ok(v) if v == is => continue,
                Ok(true) => wrong += 1,
                Ok(false) => missed += 1,
                Err(_) => failed += 1,
            }
            if std::env::var_os("SHOW").is_some() {
                println!("   {got:?} for {text:?} [{before}]");
            }
        }
        times.sort();
        let n = lines.iter().filter(|l| l.0).count();
        println!(
            "{}: missed {missed} of {n} requests, acted on {wrong} of {} other sentences, {failed} failed. Median {} ms, 9 in 10 under {} ms",
            m.name, lines.len() - n, times[times.len() / 2], times[times.len() * 9 / 10]
        );
    }
}
