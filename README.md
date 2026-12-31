# Luna

Luna is a personal computer you talk to. You say what you want; Luna does the work in the background and puts the finished thing in front of you. There are no apps to open and no windows to arrange.

This branch, `v2`, is a ground-up rebuild. The first version (a desktop clone with a chat box) stays untouched on `main`.

## The idea in three parts

- **The Stage.** One surface. What you asked for appears as a finished object, composed for this moment. One thing in focus, the rest recedes.
- **Presence.** One living element shows what Luna is doing: listening, working, waiting for you, done. You see everything; you lift nothing.
- **Time.** Everything Luna did sits on a timeline. Pulling back is undo. Anything that cannot be undone stops and waits for your yes.

Underneath, every capability (calendar, tasks, mail, files) is a headless module built for the model to call. What you see is generated from the data, not shipped as an app.

## Where things are

| Path | What it is |
|---|---|
| [`LUNA.md`](LUNA.md) | The one design document: what Luna is, how it should feel, how it is built. |
| [`design/`](design/) | Clickable design prototypes. Open `design/index.html` in a browser. |
| [`core/`](core/) | The headless core, in Rust: capabilities, the Stage, the undo journal, the loop. |
| [`bench/`](bench/) | Speed measurements across the boundary between the core and a Swift face. |

## Run it

```bash
cd core && cargo test                  # the promises, checked end to end
cargo run --release -- bench           # how fast the core is by itself
cargo run --release                    # the core as a process: JSON lines in, JSON lines out
```

## Status

The look is chosen (Horizon) and the core works on a made-up day: the day view appears on half a sentence, taps and undo update the screen without a model, and nothing irreversible happens without a yes. A recorded stream stands in for the model. There is no native face, no speech and no real account yet.
