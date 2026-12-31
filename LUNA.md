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

- **Speak.** Hold right Command anywhere and talk. No aiming.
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

## The face: Horizon

A layer of light over the Mac, built natively in `face/`. It has been through two critiques (`design/review/`); the HTML prototypes in `design/` show the first pass only.

**The one moment everything serves.** You are mid-work in another app. You hold the key and say something messy, with a change of mind in it. The answer forms before you let go, and your Mac has not disappeared. You follow up ("move it to Friday and tell them"); the change lands, shown honestly as not yet agreed; the message waits on the line of light for your yes. "Send it." Two fingers back and it is undone, and Luna offers to put it right with whoever was told.

- **Key.** Hold right Command and talk, or tap it and talk: both work. Letting go ends the sentence at once; after a tap it ends at a pause, or at a second tap. After a tap you can also just type. A second tap with nothing said puts Luna away. If another key joins it, it was a shortcut and Luna steps back. The light answers the key before anything else is checked. Opening Luna a second time is the way in without the key.
- **The first minute explains itself.** Each step (the microphone, the first question, the wrong Command key, a key that is never seen) is said plainly and stays until it is done. Anything that goes wrong stays long enough to read. Words count only if there was a voice, because a recogniser will invent a word from silence.
- **As much screen as the answer needs.** The dusk rises only as far as the content: a line at the foot of the screen, or about half for a day. Clicks and scrolls above it still reach your Mac.
- **The day is an opinion, then one column.** A headline that says what matters, then today in the order it runs: what cannot wait first, replies owed in the first real gap. A move is shown in the event's own row, so nothing jumps.
- **Nothing is shown as true before it is.** A move that involves someone else keeps the old slot and says "not asked yet", then "has been asked" once the message goes.
- **The hold lives on the line,** in amber, which means "needs you" and nothing else. A plain yes sends, a plain no puts it away, anything else rewords the message in place or is simply answered while it waits. Put Luna away and it folds into one amber bead.
- **Every touch is a moment,** and looking is not. What was done shows for a couple of seconds, then clears. Only a sideways pull undoes; up and down is for reading. When undo meets something already sent, Luna holds a correction for your yes.
- **Luna shows, and rarely talks:** the result plus at most one sentence, set where your words were.
- **Trouble** is said in the same place, with what still works.
- **Type and light.** Four sizes: 34 and 19 in a serif for headlines and messages, 22 for your words, 17 for rows; 13 for detail and nothing smaller. Gloss only on what you press. New things arrive lit and settle.

**Cut for now**, on the critic's advice, so the moment comes first: a full-screen view, repairing one misheard word, a separate look for noise, spoken replies, learning suggestions, the full expandable trail.

**Where I differ from the critics.** They would put the dentist back on Tuesday when you decline to send the message. Luna keeps the move and says "not asked yet", because you may be about to phone them; "undo" is one word away.

## How it is built

Two programs that talk in plain lines of text, so each can be the best tool for its job.

- **The core, in Rust** (`core/`): capabilities, the Stage, the undo journal, and the loop that listens and acts. It draws nothing.
- **The face, in Swift** (`face/`): the key, hearing, the light, the type. It decides nothing about the world.

Ideas that carry the weight:

1. **Reflexes before reasoning** (`reflex.rs`). Everyday requests (a day, when, move, tick, undo) are understood on the machine. A reflex acts only if it can account for every word; one it does not know and the model gets the sentence instead. In "move it to Friday and tell them" the move is a reflex and only "tell them" needs the model.
2. **One place for "which is it?"** (`decide.rs`). Is this a yes? Which thing is meant? Is the model needed? Each is a question with allowed answers and a probability for each. A rulebook answers today; a hosted decision model could replace it behind the same door. Luna counts how often the rulebook was unsure (`decisions.json` in Luna's own folder, counts only).
3. **Guesses only look.** While you speak Luna opens the day, sketches the move and may ask the model early. Nothing changes until you finish, and every guess is checked against the whole sentence.
4. **Every change is a patch, and screens follow data.** After any change the core describes the open view again and sends only the difference, so a tap, an undo and a model call update the screen the same way.
5. **Three kinds of verb.** *Read* verbs only look. *Change* verbs say how to change things back. *Irreversible* verbs are always held.
6. **Two recognisers, one voice.** A quick one shows each word as you say it; an accurate one has the final say. Both run on the Mac. Your voice is never recorded or sent.

### The model

Every live call goes to Claude Haiku 5.5 ($0.10 in, $0.50 out per million tokens), including hard requests. One setting, `LUNA_MODEL`, changes that; moving up is Abhinav's decision. Each request carries the days, tasks and messages it concerns, so one round is usually enough. The prompt is short and cached, inputs are strictly typed, and a message streams onto the screen as it is written. Messages are signed with your first name on the Mac, after the model has written them. Tests and the rehearsal use recordings. Live calls stop by themselves at $10.

### Your real calendar

Off by default. "Use a copy of my calendar" in the menu bar asks macOS for access, copies the next two weeks into memory and never writes anything back. Titles and times of today and of any day you mention go to the model when a request needs it. While it is in use, the made-up tasks, mail and address book are put away. The copy lives only in memory: quitting Luna, or choosing the made-up week, removes it. To take the permission away afterwards: `tccutil reset Calendar local.luna.horizon`.

### Measured on the M3 Pro (2026-12-31)

A synthesised voice through the real recognisers, the live model and the real screen (`face/measure.sh`, two runs before and after the second recogniser; the later one is shown). Only the microphone and the physical key are missing.

| Moment | Measured | Target |
|---|---|---|
| Key down → first light on screen | 27 to 40 ms | under 100 ms: met |
| Key down → first word on screen | 0.6 to 0.9 s, including the pause before the voice starts | as you speak: close |
| Release → finished, no model needed (day, when, send) | 61 to 116 ms | under 1 s: met |
| Release → change on screen, "move it to Friday and tell them" | already sketched before release | under 1 s: met |
| Release → message written and held | 1.3 to 1.9 s | under 1 s: **missed** |
| Frame time | 8.3 ms median (120 a second), 17 to 25 ms at the 99th percentile | 120 a second: **mostly met**, about 4% of frames late |

- Anthropic takes about 9 s to prepare a set of tools it has not seen for a day. Luna asks for that when it opens, and twice a day while it stays open, for about $0.0007 each time. With tools never seen before, the first word then came 1.2 s after the sentence, not 9.2 s.
- Live, by typed sentence (no voice): a note is written in 1.5 s, a file is found in 0.8 s and open in 1.7 s, an answer from the web with its sources is up in 3 s and costs about a cent.
- Asking the model early helps when you hold the key a moment after your last word. In these runs the last word was recognised only at release, so it did not.
- The core's own share is under 0.2 ms for a whole turn.

### Not built yet

- Real mail and real files. "Sending" adds to a list in memory, and Luna finds and renames files only in its own folder of made-up ones (`~/Library/Application Support/Luna/files`). Answers from the web are real.
- Putting finished writing where your cursor is. Today it can be copied.
- Saving to disk: the journal and changes vanish when Luna quits.
- Using the core without the face from other agents (it already speaks plain JSON lines).

## Decisions made

- **2026-12-31: the look and the form are Horizon.** Luna is a layer of light over the Mac, not an app you go to. Two borrowings from the directions that were not chosen: content is typeset the way the Ink prototype sets it, so drafts and tables read well; and gloss is kept for the few things you actually press. Abhinav's words: "horizon is pretty good but will of course need refinements as we go." The other two prototypes stay in `design/` as reference.

## Open decisions

- **What comes next.** Writing, finding files and answers from the web exist now. Proposed: put writing at the cursor, which needs the Accessibility permission, then real mail.
