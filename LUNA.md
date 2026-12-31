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

## How it will be built (starting plan, confirmed by a short measured test)

- A small **core in Rust**: capabilities, storage, the model loop, the undo journal. Rust because it is fast, careful with memory, and has no pauses.
- A **native Mac face in Swift**: real materials, 120 frames a second, on-device speech, a hold-to-talk key that works anywhere, and the option to sit above the whole Mac instead of inside a window.
- **Models:** the newest fast Claude for the instant loop, a stronger Claude for hard requests. Exact models, streaming and caching are chosen against current documentation in the first technical test.
- One vertical slice that feels like magic before any breadth: speak or type, watch the Stage fill in, see the trail, interrupt, undo.

## Open decisions

- **The look and the form.** Three directions are in `design/` as clickable prototypes: Horizon (Luna as a layer of light over the Mac), Ink (Luna as a typeset page), Glaze (Luna as glossy physical objects in depth). The choice is Abhinav's.
