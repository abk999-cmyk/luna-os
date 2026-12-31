//! `luna-core serve` runs the core as a process that talks JSON lines: commands in on
//! standard input, events out on standard output. Any face can sit on the other end.
//! `luna-core bench` measures how long the core itself takes, with the model's own
//! waiting time taken out.

use luna_core::claude::{Claude, spent};
use luna_core::date::Date;
use luna_core::model::{Model, ScriptedModel};
use luna_core::session::{Command, Event, Input, Session};
use serde_json::json;
use std::io::{BufRead, Write};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

fn main() {
    match std::env::args().nth(1).as_deref() {
        None | Some("serve") => serve(),
        Some("bench") => bench(),
        Some("ask") => ask(&std::env::args().skip(2).collect::<Vec<_>>()),
        Some(other) => {
            eprintln!("luna-core: unknown command {other}. Use serve, bench or ask.");
            std::process::exit(2);
        }
    }
}

/// The live model when LUNA_MODEL_LIVE=1 and a key exists, otherwise the recording.
/// LUNA_PACE=0 plays the recording with no waiting, for measurements.
fn model() -> Arc<dyn Model> {
    if std::env::var("LUNA_MODEL_LIVE").is_ok_and(|v| v == "1") {
        match Claude::new() {
            Ok(claude) => return Arc::new(claude),
            Err(why) => eprintln!("luna-core: using the recorded model. {why}"),
        }
    }
    let pace = std::env::var("LUNA_PACE").ok().and_then(|p| p.parse().ok()).unwrap_or(1.0);
    Arc::new(ScriptedModel::new(pace))
}

/// The day the face says it is, which is when the made-up week begins, and who is at the Mac.
/// Without them (tests, recordings, a terminal) the week and the messages are always the same.
fn setting() -> (Date, Option<String>) {
    let said = |key: &str| std::env::var(key).ok().filter(|v| !v.trim().is_empty());
    let today = said("LUNA_TODAY").and_then(|day| Date::parse(&day)).or_else(|| Date::parse("2027-01-12"));
    (today.expect("a valid date"), said("LUNA_NAME"))
}

fn serve() {
    let started = Instant::now();
    // Events go to a writer of their own, so a face that reads slowly can never stall the core.
    let (lines, to_write) = std::sync::mpsc::channel::<String>();
    let writer = std::thread::spawn(move || {
        let mut out = std::io::stdout().lock();
        for line in to_write {
            if writeln!(out, "{line}").and_then(|()| out.flush()).is_err() {
                break; // the face has gone
            }
        }
    });
    let (today, name) = setting();
    let (mut session, rx) = Session::demo_for(model(), today, name, move |event| {
        let mut line = serde_json::to_value(&event).expect("events are plain data");
        line["us"] = json!(started.elapsed().as_micros() as u64);
        let _ = lines.send(line.to_string());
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
    // Counts only, never words: how often the machine decided by itself.
    let _ = std::fs::create_dir_all(luna_core::claude::home());
    let _ = std::fs::write(luna_core::claude::home().join("decisions.json"), json!(session.tally()).to_string());
    drop(session);
    let _ = writer.join(); // everything said is written before the core exits
}

/// A live conversation on the made-up week, one sentence per argument, printed as it happens
/// with the time since each sentence ended. The made-up mail goes nowhere.
fn ask(sentences: &[String]) {
    let claude = match Claude::new() {
        Ok(claude) => Arc::new(claude),
        Err(why) => return eprintln!("luna-core: {why}"),
    };
    let before = spent();
    let started: Arc<Mutex<Instant>> = Arc::new(Mutex::new(Instant::now()));
    let clock = started.clone();
    let (today, name) = setting();
    let (mut session, rx) = Session::demo_for(claude, today, name, move |event| {
        let ms = clock.lock().unwrap().elapsed().as_secs_f64() * 1000.0;
        println!("{ms:8.0} ms  {}", serde_json::to_string(&event).unwrap_or_default().chars().take(400).collect::<String>());
    });
    let t = Instant::now();
    session.prepare();
    println!("--- ready after {} ms", t.elapsed().as_millis());
    session.handle(Input::Command(Command::Listen));
    std::thread::sleep(Duration::from_millis(1200)); // about as long as it takes to say something
    for sentence in sentences {
        println!("--- {sentence}");
        *started.lock().unwrap() = Instant::now();
        session.handle(hear(sentence, true));
        session.settle(&rx);
    }
    let after = spent();
    println!("--- {} requests, {} tokens in, {} out, ${:.5} this run, ${:.4} in all", after.requests - before.requests, after.input_tokens - before.input_tokens, after.output_tokens - before.output_tokens, after.usd - before.usd, after.usd);
    println!("--- decided on the machine: {}", json!(session.tally()));
}

fn hear(text: &str, done: bool) -> Input {
    Input::Command(Command::Hear { text: text.into(), done, pointing: None })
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
        session.handle(hear("Move the dentist to Friday and tell them", true));
        session.settle(&rx);
        session.handle(Input::Command(Command::Answer { yes: true, number: None }));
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
