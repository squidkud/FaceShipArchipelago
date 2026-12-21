//! `cargo run -p sb4-archipelago --example connect -- <server> <slot> [password] [location ids...]`
//!
//! Connects as the game would, prints what the server sends, checks the given locations, and sends the goal when `GOAL` is set.
//! A way to try a room and an APWorld without starting the game.

use sb4_archipelago::{Client, Config, Event, data::shared};
use std::time::{Duration, Instant};

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.len() < 2 {
        eprintln!("usage: connect <server> <slot> [password] [location ids...]");
        return;
    }
    let ids: Vec<i64> = args.iter().skip(3).filter_map(|a| a.parse().ok()).collect();
    let client = Client::start(Config {
        server: args[0].clone(),
        slot: args[1].clone(),
        password: args.get(2).cloned().unwrap_or_default(),
        game: shared().game.clone(),
        uuid: "example".into(),
        tags: vec![],
    });
    client.locations(&ids);
    if std::env::var("GOAL").is_ok() {
        client.goal();
    }
    let until = Instant::now() + Duration::from_secs(std::env::var("SECONDS").ok().and_then(|s| s.parse().ok()).unwrap_or(8));
    while Instant::now() < until {
        for event in client.poll() {
            println!("{event:?}");
        }
        std::thread::sleep(Duration::from_millis(50));
    }
}
