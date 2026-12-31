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

## The face: Horizon, second pass

Horizon was critiqued on 2026-12-31 through the lens in `design/review/jobs-lens.md` (findings in `design/review/`). The verdict was fair: a beautiful way of listening attached to an ordinary way of answering. This is what changes. The prototypes in `design/` still show the first pass.

**The one moment everything serves.** You are mid-work in another app. You hold the key and say something messy, with a change of mind in it. The answer is forming before you let go, and your Mac has not disappeared. You follow up ("move it to Friday and tell them"); the change lands, shown honestly as asked-for and not yet agreed; the message waits on the line of light for your yes. "Send it." Two fingers back and it is undone. About twenty seconds, hands never leaving where they were.

**Key.** Hold right Command (under the thumb), talk, let go. Letting go is the end of the sentence; Luna never waits for silence. Space cannot be the key, because every app types with it.

**Three sizes of answer.** Luna takes only as much of the screen as the answer needs.
- *Glance:* the Mac stays in full view; only the bottom fifth darkens; the result sits on the line for about two seconds. Moving the dentist is a glance.
- *Answer:* the lower half darkens. The day is an answer.
- *Night:* the whole screen, only when you ask to see something large.

**The day is an opinion, then one column.** A headline that says what matters ("A light day. Only the Northwind invoice can't wait."), then today in time order in a single column, with the thing that cannot wait first, in amber. Tasks and owed replies sit where they fit in the day, not in columns of their own. The week appears only when a date is being discussed.

**Nothing is shown as true before it is.** A move that needs someone else is drawn as a hollow amber ring and reads "Asking Brightsmile for Fri 10:00". The old slot stays, dimmed, until they agree. (The core already works this way.)

**The hold lives on the line.** No centred dialog. The held message rises from the line in amber, with the rest of the screen still visible. Amber means "needs you" and nothing else. Three outcomes: a plain yes sends, a plain no puts it away, and anything else changes the draft in place, the changed words glowing briefly, still held. If Luna is unsure what you said, it never sends. Escape folds the hold into an amber point on the line; it is not lost. (The core already refuses to send on anything but a plain yes; editing the draft in place is not built.)

**Every touch is a moment.** Ticking a task can be pulled back like anything Luna did. Looking is not a change: opening the day leaves nothing on the timeline. When undo meets something already sent, Luna holds and asks whether to send a correction. (The first two are built; the third is not.)

**Luna shows, and rarely talks.** The reply is the object plus at most one sentence, set on the line where your words were. It is spoken aloud only when it asks you something. It stops the instant the key goes down. Soft tones for heard and done; silent when the Mac is muted.

**Bad days are designed too.**
- *Unsure of a word:* it is underlined in amber as it lands. Saying it again, or tapping it, replaces only that word.
- *Too noisy:* the line turns ragged and grey: "I can't hear you well. Type instead."
- *No network or no credit:* the line dims. Luna says so in the centre and what still works: everything that needs no model (the day, taps, undo) carries on.
- *Failed:* said in the centre, where your words were, with the next step.

**Type and light.** Three sizes only: 40, 17 and 13. Nothing smaller. Sentence case, no tracked capitals. Faint text is at least 55% strength; 30% is for hairlines only. The middle of the screen goes near-black, and the light reaches the content: rows nearer the line catch more of it, and anything new arrives lit and cools over 600 ms. The dot, the task ring and Send are one material, a bead of light that swells under the pointer.

**Nothing jumps.** The headline arrives first, in space already reserved for it.

**It teaches itself.** First time: the Mac dims slightly, the line rises, and one sentence appears: "Hold right Command and ask about your day." After an answer, one faint suggestion drawn from what is on screen, retired once used.

**Removed.** The strip above your words once a request is done; "Done in 1.3 s"; "Today" as a moment; the paragraph of explanation on the hold.

**Where I differ from the critique.** It asks for function names and timings to leave the trail. By default, yes: plain sentences only. But they stay one level down for whoever wants to see exactly what ran, because seeing everything is part of the promise. And voice should be timed against a click with the hands starting in another app, not already resting on Luna.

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

- The instant loop uses the newest small, fast Claude (Claude Haiku 5.5), with its extra thinking turned off. Hard requests will go to a stronger one (Claude Opus 5.6, which requires 30-day data retention on the account).
- Luna runs its own loop on the Messages API with the official Rust SDK, because the tools run on your Mac and you must be able to cut in mid-sentence.
- Each request carries what is already on screen and what is on any day you mentioned, so the model can act in one round instead of asking first. Each verb runs the moment the model finishes writing it, while it is still writing the next.
- A recorded stream (`core/recordings/`) stands in for the model in tests and routine runs, so building costs nothing.
- Every live request is counted. Live calls stop by themselves at $10 of the $20 on the key, and when the credit is gone Luna says so and keeps working with what needs no model.

### Measured on the M3 Pro (2026-12-31)

One frame at 120 frames a second lasts 8.3 ms. Medians unless stated.

**The plumbing** (model taken out):

| What | Inside the core | Swift ↔ Rust across the boundary |
|---|---|---|
| Half a sentence → first content | 0.02 ms | 0.3 ms |
| Tap a task → screen updated | 0.02 ms | 0.07 ms |
| Pull back → screen restored | 0.02 ms | not measured |
| A whole model turn, with the model's own waiting removed | 0.09 ms | 0.16 ms |
| Starting the core from nothing | | 8.5 ms |

Keeping the two programs separate costs under 1% of one frame, so they stay separate.

**With the live model** (Claude Haiku 5.5, one run, typed in, "Move the dentist to Thursday, no, Friday, and tell the clinic"):

| From the end of the sentence to | Measured | Target |
|---|---|---|
| Luna shows what it understood | 1.5 s | under 1 s: **missed** |
| The change is on screen | 1.8 s | under 1 s: **missed** |
| The message is held for a yes | 2.3 s | |
| Finished, with its one sentence | 3.2 s | |

The very first request after a cold start took 6.7 s before anything came back; later ones did not. The plan for both misses is the same: stop waiting for the end of the sentence. Start the request on the words heard so far, let only looking happen until you let go, and warm the connection the moment the key goes down.

Requests that need no model (the day, a tap, undo) already meet every target by a wide margin. Not yet measured: key down to first light, speech recognition, and frame rate, which need the native face. Run these again with `luna-core bench`, `bench/pipe.swift` and `luna-core ask "..."`.

### Not built yet

- The native face, speech, and the hold-to-talk key.
- Starting on half a sentence for requests that need the model.
- Changing a held draft by voice; a correction when undo meets something already sent.
- Saving to disk: the journal and the made-up data live in memory and vanish when the core stops.
- Outside services. Three made-up capabilities exist: calendar, tasks, mail. "Sending" mail adds to a list in memory; nothing leaves the machine.

## Decisions made

- **2026-12-31: the look and the form are Horizon.** Luna is a layer of light over the Mac, not an app you go to. Two borrowings from the directions that were not chosen: content is typeset the way the Ink prototype sets it, so drafts and tables read well; and gloss is kept for the few things you actually press. Abhinav's words: "horizon is pretty good but will of course need refinements as we go." The other two prototypes stay in `design/` as reference.

## Open decisions

- **Spoken replies.** The second pass says Luna speaks only to ask. Whether the Mac's own voices are good enough to keep the feel is unproven until heard.
