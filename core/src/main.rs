//! `luna-core serve` runs the core as a process that talks JSON lines: commands in on
//! standard input, events out on standard output. Any face can sit on the other end.
//! `luna-core bench` measures how long the core itself takes, with the model's own
//! waiting time taken out.

use luna_core::model::ScriptedModel;
use luna_core::session::{Command, Event, Input, Session};
use serde_json::json;
use std::io::{BufRead, Write};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

fn main() {
    match std::env::args().nth(1).as_deref() {
        None | Some("serve") => serve(),
        Some("bench") => bench(),
        Some(other) => {
            eprintln!("luna-core: unknown command {other}. Use serve or bench.");
            std::process::exit(2);
        }
    }
}

fn serve() {
    // LUNA_PACE=0 plays the recorded model with no waiting, for measurements.
    let pace = std::env::var("LUNA_PACE").ok().and_then(|p| p.parse().ok()).unwrap_or(1.0);
    let started = Instant::now();
    let out = std::io::stdout();
    let (session, rx) = Session::demo(Arc::new(ScriptedModel::new(pace)), move |event| {
        let mut line = serde_json::to_value(&event).expect("events are plain data");
        line["us"] = json!(started.elapsed().as_micros() as u64);
        let mut out = out.lock();
        let _ = writeln!(out, "{line}");
        let _ = out.flush();
    });

    let inbox = session.inbox();
    std::thread::spawn(move || {
        for line in std::io::stdin().lock().lines() {
            let Ok(line) = line else { break };
            if line.trim().is_empty() {
                continue;
            }
            match serde_json::from_str::<Command>(&line) {
                Ok(command) => {
                    if inbox.send(Input::Command(command)).is_err() {
                        break;
                    }
                }
                Err(why) => eprintln!("luna-core: could not read a command: {why}"),
            }
        }
        let _ = inbox.send(Input::Command(Command::Quit));
    });
    session.run(rx);
}

fn hear(text: &str, done: bool) -> Input {
    Input::Command(Command::Hear { text: text.into(), done })
}

fn bench() {
    const RUNS: usize = 2000;
    let (mut first, mut day, mut tap, mut undo, mut turn) = (Vec::new(), Vec::new(), Vec::new(), Vec::new(), Vec::new());
    let mut patches = 0;

    for _ in 0..RUNS {
        let stamps: Arc<Mutex<Vec<Instant>>> = Arc::default();
        let seen = stamps.clone();
        let (mut session, rx) = Session::demo(Arc::new(ScriptedModel::new(0.0)), move |event| {
            if matches!(event, Event::Patch { .. }) {
                seen.lock().unwrap().push(Instant::now());
            }
        });

        // The day, from half a sentence, with no model involved.
        let t = Instant::now();
        session.handle(hear("What's on my plate", false));
        day.push(t.elapsed());
        first.push(stamps.lock().unwrap()[0] - t);
        patches = stamps.lock().unwrap().len();
        session.handle(hear("What's on my plate today?", true));

        // A direct touch.
        let t = Instant::now();
        session.handle(Input::Command(Command::Touch { verb: "tasks.set_done".into(), args: json!({ "id": "t-deck", "done": true }) }));
        tap.push(t.elapsed());

        // Pulling it back.
        let t = Instant::now();
        session.handle(Input::Command(Command::Back));
        undo.push(t.elapsed());

        // A whole model turn (find, check, move, hold, send) with a model that answers
        // instantly: what is left is the core's own share of the wait.
        let t = Instant::now();
        session.handle(hear("Move the dentist to Friday", true));
        session.settle(&rx);
        session.handle(Input::Command(Command::Answer { yes: true }));
        session.settle(&rx);
        turn.push(t.elapsed());
    }

    println!("luna-core bench: {RUNS} runs, times in microseconds (1000 µs = 1 ms)\n");
    println!("{:<46} {:>8} {:>8} {:>8}", "", "median", "p99", "worst");
    for (name, times) in [
        ("half a sentence → first content", &mut first),
        (&*format!("half a sentence → whole day ({patches} patches)"), &mut day),
        ("tap a task → screen updated", &mut tap),
        ("pull back → screen restored", &mut undo),
        ("model turn, model waits removed", &mut turn),
    ] {
        times.sort();
        let us = |d: Duration| d.as_secs_f64() * 1e6;
        println!("{name:<46} {:>8.1} {:>8.1} {:>8.1}", us(times[RUNS / 2]), us(times[RUNS * 99 / 100]), us(times[RUNS - 1]));
    }
}
