# Luna: product definition

This is the one design document for Luna v2. It changes as decisions are made; it never grows a sibling.

## What it is

Luna is a personal computer you talk to. You say what you want, Luna does the work out of sight, and the finished thing appears in front of you. You stay in charge and can see everything that happens. You do none of the lifting.

The test for every decision: **is saying it easier than one click?** If reaching for the trackpad is still quicker, Luna has not earned its place yet.

## How it should feel

Like talking to someone very capable who is standing next to you. You speak; they are already moving before you finish the sentence; you watch it happen; you can say "no, Friday" and they turn on the spot. Nothing is ever lost, because anything they did can be pulled back.

## The three parts

1. **The Stage.** One surface. An answer arrives as a finished object (a day, a draft, a table, a plan), laid out for this moment by Luna. One thing is in focus and the rest steps back. You never open, close, move or resize anything.
2. **Presence.** One living element shows Luna's state through light and motion: listening, understanding, working, needs you, done. Your words appear as you say them and settle into what Luna understood ("move the dentist to Friday" becomes "Dentist → Fri 10:00"). One line at the edge says what Luna is doing right now, and opens into the full trail.
3. **Time.** Everything Luna did sits on a timeline. Pulling back is undo. Anything that cannot be undone (sending, paying, deleting for good) stops at a hold that shows exactly what will happen and waits for a yes.

## How you talk to it

In order of ease:

- **Speak.** Hold one key anywhere and talk. No aiming.
- **Point and say.** The cursor is a pointing finger, not a clicker: point at something and say "move this" or "make that shorter". The trackpad reflex is used, not fought.
- **Type.** An equal fallback for when you cannot talk.
- **Touch.** Everything on screen can be tapped directly when a tap really is quicker. A tap never waits on the model.

## Speed is a material

Targets, to be proven by measurement and not by claim:

| Moment | Target |
|---|---|
| Luna visibly reacts to your voice | under 100 ms, handled on the machine |
| Luna starts working | before you finish the sentence |
| First real content on the Stage | well under 1 second for everyday requests |
| Content arrives | as a stream of small changes, never a blank wait |
| You interrupt | work in flight stops at once |

Everyday verbs (tick this, move that) should not need the big model at all.

## Built inside out

The back is built for the model; the front is built for you.

- **Headless core.** Each capability (calendar, tasks, notes, mail, files, web) is a module with data, a short list of verbs, and a strict description of both. It has no screen of its own. The model calls the verbs directly.
- **Generated faces.** What you see is assembled from building blocks, from the data, at the moment you ask. Luna sends small changes ("add this row", "change that word"), so the screen updates as it thinks.
- **Outside services** plug in the same way as built-in ones.

## Safety is part of the feel

- The model works inside a fenced area. Anything outside it needs your approval.
- Undo is real and tested. If Luna says it undid something, it did.
- Nothing irreversible happens without a hold.
- Until you say otherwise, Luna works on made-up data and touches no real account.

## What Luna is not

Not a desktop with a chat box. Not a chat log with attachments. No dock, no app icons, no window management, no settings maze.

## How it is built

Two programs that talk to each other, so each can be the best tool for its job.

- **The core, in Rust** (`core/`). It holds the capabilities, the Stage, the undo journal and the loop that listens and acts. It draws nothing. Rust because it is fast, careful with memory, and never pauses to tidy up.
- **The face, in Swift** (not built yet). Native Mac materials, 120 frames a second, on-device speech, a hold-to-talk key that works anywhere, and a layer that sits above the whole Mac.
- **Between them: plain lines of text.** The face sends what it hears; the core answers with a stream of small events ("heard this", "understood that", "add this row", "holding for your yes"). Any face can sit on the other end, including the prototypes in `design/`.

Four ideas carry most of the weight:

1. **Every change is a patch.** The screen is a tree of building blocks. The core never sends a new screen, only the difference: add this, change that, remove this. Each patch knows how to undo itself.
2. **Screens follow data.** A view (such as the day) describes what should be showing by reading through the same verbs the model uses. After any change, the core describes it again and sends only what differs. So a tap, an undo and a model call all update the screen the same way, and none of them waits for the model to redraw anything.
3. **Three kinds of verb.** *Read* verbs only look, and can run on half a sentence. *Change* verbs say how to change things back, which is what makes undo real. *Irreversible* verbs never run without a hold and a yes.
4. **Reflexes before reasoning.** Requests Luna can answer by itself (the day view today) start the moment they are recognisable, with no model call. The model is for what needs thought.

### The model

- The instant loop will use the newest small, fast Claude (Claude Haiku 5.5). Hard requests go to a stronger one (Claude Opus 5.6, which requires 30-day data retention on the account).
- Luna runs its own loop on the Messages API with the official Rust SDK, because the tools run on your Mac and you must be able to cut in mid-sentence.
- Until a key exists, a recorded stream stands in for the model (`core/recordings/`). It stays afterwards as the fixed input for tests and speed measurements.

### Measured on the M3 Pro (2026-12-31)

The Rust + Swift split was the starting recommendation; this is the test that confirmed it. One frame at 120 frames a second lasts 8.3 ms.

| What | Inside the core | Swift ↔ Rust across the boundary |
|---|---|---|
| Half a sentence → first content | 0.02 ms | 0.3 ms |
| Tap a task → screen updated | 0.02 ms | 0.07 ms |
| Pull back → screen restored | 0.02 ms | not measured |
| A whole model turn, with the model's own waiting removed | 0.09 ms | 0.16 ms |
| Starting the core from nothing | | 8.5 ms |

Medians. The worst tap across the boundary in 2,000 was 0.3 ms. Keeping the two programs separate costs under 1% of one frame, so there is no reason to weld them together.

What these numbers do **not** include: the model's thinking time, speech recognition, and drawing. Those will dominate what you feel, and are measured when they exist. Run the measurements again with `core/target/release/luna-core bench` and `bench/pipe.swift`.

### Not built yet

- The real model client (needs a key), speech, and the Swift face.
- Saving to disk: the journal and the made-up data live in memory and vanish when the core stops.
- Outside services. Only three made-up capabilities exist: calendar, tasks, mail. "Sending" mail adds to a list in memory; nothing leaves the machine.
- A face that stops reading can stall the core. The core needs to hand its events to a separate writer before a real face attaches.

## Decisions made

- **2026-12-31: the look and the form are Horizon.** Luna is a layer of light over the Mac, not an app you go to. Two borrowings from the directions that were not chosen: content is typeset the way the Ink prototype sets it, so drafts and tables read well; and gloss is kept for the few things you actually press. Abhinav's words: "horizon is pretty good but will of course need refinements as we go." The other two prototypes stay in `design/` as reference.

## Open decisions

- **A more original day view and hold.** The three tidy columns are clean but familiar, and the held email is a centred dialog at the moment you most need to feel in control. Both wait on the design critique.
