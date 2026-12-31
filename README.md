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
| [`LUNA.md`](LUNA.md) | The one design document: what Luna is, how it should feel, how it is built, how fast it is. |
| [`face/`](face/) | The native Mac face, in Swift: the key, hearing, the line of light. |
| [`core/`](core/) | The headless core, in Rust: capabilities, reflexes, the undo journal, the loop. |
| [`design/`](design/) | The first-pass HTML prototypes, and in `review/` the lens and critiques. |
| [`bench/`](bench/) | Speed across the boundary between core and face. |

## Run it

Needs a Mac with Apple silicon, macOS 26, Xcode and Rust.

```bash
./face/build.sh                  # builds face/build/Luna.app
open face/build/Luna.app         # hold right Command and talk; the moon in the menu bar quits
```

If the key does nothing, open Luna a second time (from Finder, Spotlight or the line above): it listens without the key, and you can type.

Luna keeps its key, spend total and log in `~/Library/Application Support/Luna`, outside the repository. Without a model key there (`.env`, one line: `ANTHROPIC_API_KEY=...`), Luna still answers everything that needs no model.

```bash
cd core && cargo test            # the promises, checked end to end
./face/check.sh                  # lives a newcomer's first minute through the real app
./face/rehearse.sh               # plays the demo on screen with a recording and saves pictures
./face/probe/build.sh            # builds a small app that shows how your Mac reports right Command
./face/measure.sh                # times the demo with a synthesised voice and the live model
```

## Status

**Proven by a person, 31 December 2026:** the real right Command key, held from behind another app, and the real microphone, on one Mac. Luna saw all eight presses and heard a sentence in each of the seven holds. Before that day it could not see the key at all while every automatic check passed, because those checks play the key and the voice themselves.

**Not yet proven by a person:** that every sentence is heard correctly and every answer is right, two fingers sideways to undo, the sounds, scrolling a long page, and a copy of a real calendar.

The twenty-second demo runs end to end on a made-up week that begins today. Writing, finding files and answers from the web work with the live model when the sentences are typed in; nobody has tried them by voice yet. Mail is practice only: no message leaves the Mac. See "Not built yet" in LUNA.md.
