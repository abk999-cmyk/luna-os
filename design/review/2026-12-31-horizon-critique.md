# Horizon: critique

Numbers after *Fails* refer to `jobs-lens.md`. Tested in the built-in browser, mostly at 1440×900.

## 1. Verdict

Horizon has a beautiful way of listening attached to an ordinary way of answering: you speak to a line of light and get back a dim, three-column dashboard that covers your Mac and never says a word.

## 2. Protect

- **The line of light.** One element carries listening, working, holding and done.
- **The mid-sentence correction.** "Thursday…" is struck through as "Friday" lands, and the target changes with it.
- **Point and say.** "Move this [DENTIST]".
- **The headline.** "A light day." is an opinion, not a list.
- **The hold.** Amber, framed, exact words shown.

## 3. Problems, ranked

**1. The hold can send when you say no.** I typed "don't send that" at the held email and it was sent. `engine.js:449` accepts anything beginning y, send, ok or do. "Make it shorter" did the opposite: it discarded the draft. It is prototype code, but trust is won here. *Fails 7, 16.*
**Change:** three outcomes, not two. A clear yes sends, a clear no puts it away, and anything else edits the draft in place, changed words glowing briefly, still held. If unsure, never send.

**2. It says things that are not true yet.** The strip says "Dentist → Fri 15 Jan, 10:00", the calendar has moved and the headline says "Lighter still", but nobody has asked the clinic. "Friday 10:00 is free" means *you* are free. *Fails 17, 15.*
**Change:** make the email part of the move. Friday's dot stays a hollow amber ring and the label reads "Asking for Fri 10:00" until the clinic replies; Tuesday stays, dimmed. The card title becomes "Ask Brightsmile for Friday at 10?"

**3. Undo has holes.**
- After Send, ⌘Z puts the dentist back on Tuesday although the clinic was told Friday. The warning is 11.6 px text in the corner.
- I ticked a task, pressed ⌘Z, and it reversed the *dentist* instead; ticks are never recorded (`engine.js:465`).
- Ticking the invoice leaves the headline calling it today's deadline.

*Fails 16, 13.*
**Change:** record every touch. When undo meets something already sent, hold: "The clinic was told Friday. Send a correction?" Recompute the headline after every change.

**4. The answer is a dashboard.** Headline, week strip, three columns, nine rows. *Fails 2, 3, 5.*
**Change:** answer the question, then stop. Headline: "A light day. Only the Northwind invoice can't wait." Below it, one column of today in time order, with the invoice first in amber. The week strip appears only when a date is discussed; tasks and mail when asked for.

**5. It covers the Mac it claims to sit on.** The veil is 84–93% opaque with a 30 px blur (`horizon.css:49`). You cannot point at a paragraph in your own document and say "make this shorter", the best use of point-and-say. He said no desktop app; this is a full-screen one. *Fails 1, 6.*
**Change:** three sizes of response. *Glance:* the Mac stays, only the bottom 20% darkens, the result shows for two seconds. *Answer:* the lower half darkens. *Full night:* only when asked to see something large. Moving the dentist should be a glance.

**6. Jarvis is mute.** There is no sound in the prototype, and `LUNA.md` never mentions a reply. *Fails 1, 15.*
**Change:** decide it now. My proposal: one short sentence, only when it adds something. "Friday at ten works for you. Shall I ask the clinic?" Never read the screen aloud. Stop the instant the key goes down. Soft tones for heard and done; silent when the Mac is muted.

**7. There is no design for a bad day.** The states are asleep, idle, typing, listening, working, hold and done (`horizon.js:38`). Nothing covers misheard, unsure, too noisy, offline or failed. An unknown request produced only small corner text. *Fails 7, 13, 17.*
**Change:**
- *Unsure of a word:* underline it in amber as it lands. Repeating it, or pointing, replaces only that word.
- *Noise:* the line turns ragged and grey, with "I can't hear you well. Type instead."
- *Failure:* say it in the centre, where the words were, with the next step.

**8. Voice does not always win here.** Asking for the day, or moving something with a correction, suits speech. Ticking and pressing Send are likely faster by hand. Space cannot be the real key, because every app types with it. *Fails 8, 6.*
**Change:** use one thumb-reachable modifier, such as right Command, held. Time each everyday request against its click version and stop promoting spoken ones that lose.

**9. Nothing teaches you what to say.** The instructions live in the grey prototype bar. Remove it and the product offers "Hold Space and speak". *Fails 14, 17.*
**Change:** first minute: the Mac dims slightly, the line rises, and one sentence appears: "Hold the key and ask about your day." After each answer, show one quiet suggestion drawn from what is on screen, such as "Try: move the dentist", and retire it once used.

**10. The page jumps while you read.** The headline arrives last (`engine.js:314`) and is inserted at the top. I measured the block jumping 55 px between two samples 100 ms apart. *Fails 13, 8.*
**Change:** reserve the headline's space and anchor the block to a fixed top line. Show the headline first.

**11. The small text is too faint and too small.** Section labels and weekdays measure about 2.5:1 contrast; Apple asks for 4.5:1. Sizes run down to 10 px. *Fails 16.*
**Change:** nothing under 13 px. Raise `--faint` from .30 to about .55 for text and keep .30 for hairlines. Swap wide-tracked capitals for sentence case, weight 500. Three sizes only: 40, 17, 13.

**12. It is handsome, not lickable.** Mid-screen is flat grey-navy; all the beauty sits in the bottom 100 px. *Fails 12.*
**Change:** let the light reach the content: rows nearer the line catch a little more of it, and new items arrive lit, then cool over 600 ms. Take the middle to near-black for contrast. Make dot, task ring and Send button one material: a bead of light that swells under the pointer and spills when pressed. Steal from Ink: strike a row through before it leaves.

**13. Escape leaves debris.** Pressing Escape while the dentist move was finishing put Luna to sleep but left the email card floating over the Mac. *Fails 13.*
**Change:** Escape keeps the hold but folds it into an amber point on the line.

## 4. Remove

- The strip above your words once a request is done. It repeats the timeline.
- "Done in 1.3 s", and the corner line at rest. Show it only while work lasts over a second.
- Function names and milliseconds in the trail; keep plain sentences.
- "Today" as a timeline bead. Looking is not a change to undo.
- The card's explanatory paragraph.

## 5. The three changes that would do the most

1. **Make hold and undo trustworthy:** unclear replies never send, unconfirmed things look unconfirmed, every touch can be undone.
2. **Shrink the answer to fit the question:** keep the Mac visible, one headline and one column, full night only on request.
3. **Finish the conversation:** a brief spoken reply, and designed states for misheard, unsure, noisy and failed.

## 6. What I could not judge

- Real speech recognition, noise, accents and actual delay. All timings are scripted.
- 120 Hz smoothness, and how the light looks on a real display. I saw stills, not continuous motion.
- The two-finger pull for undo, and holding the key for a whole sentence.
- Typing by hand. I tested it with simulated key events.
- The global key, the overlay above real apps, and VoiceOver.
