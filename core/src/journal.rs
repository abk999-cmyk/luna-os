//! Time: everything Luna changed, as moments that can be pulled back and brought forward.
//!
//! The journal only keeps the record. The session makes the calls it asks for, so undo runs
//! through exactly the same doors as the original act, and a moment counts as undone only if
//! they worked.

use serde::Serialize;
use serde_json::Value;

/// One call to a capability verb.
#[derive(Debug, Clone, PartialEq)]
pub struct Call {
    pub verb: String,
    pub args: Value,
}

#[derive(Debug, Clone, PartialEq)]
struct Moment {
    id: u64,
    label: String,
    did: Vec<Call>,
    undo: Vec<Call>, // already in the order to make them
    on: bool,
    /// This moment cannot be pulled back (a sent email).
    locked: bool,
    /// The messages that went out because of this moment, and are untrue without it.
    sent: Vec<Call>,
}

/// What the face needs to draw the timeline.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct MomentView {
    pub label: String,
    pub on: bool,
    pub locked: bool,
}

/// What pulling back one moment takes.
#[derive(Debug, Clone, PartialEq)]
pub struct Pulled {
    pub id: u64,
    pub label: String,
    /// What was sent because of this moment and is now out of date.
    pub out_of_date: Vec<Call>,
}

#[derive(Debug, Default)]
pub struct Journal {
    moments: Vec<Moment>,
    /// How many moments there have ever been, which numbers the next one.
    made: u64,
    open: Vec<(Call, Vec<Call>)>,
}

impl Journal {
    /// Records one call and how to undo it, as part of the moment being made.
    pub fn record(&mut self, did: Call, undo: Vec<Call>) {
        self.open.push((did, undo));
    }

    /// Closes the moment being made. `locked` marks one that cannot be pulled back. A moment in
    /// which nothing changed leaves no trace; a new one discards what was pulled back before it.
    pub fn commit(&mut self, label: &str, locked: bool) -> bool {
        if self.open.is_empty() {
            return false;
        }
        self.made += 1;
        let mut moment = Moment { id: self.made, label: label.into(), did: Vec::new(), undo: Vec::new(), on: true, locked, sent: Vec::new() };
        for (did, undo) in self.open.drain(..) {
            moment.did.push(did);
            moment.undo.splice(0..0, undo); // later calls are undone first
        }
        self.moments.retain(|m| m.on);
        self.moments.push(moment);
        true
    }

    /// Notes that a message went out because of the latest change to this thing. `noted` is the
    /// call that recorded it, so that doing the change again records it again.
    pub fn sent_about(&mut self, id: &str, message: &Call, noted: Call) {
        if let Some(m) = self.moments.iter_mut().rfind(|m| m.on && m.did.iter().any(|call| call.args["id"] == id)) {
            m.did.push(noted);
            if !m.sent.contains(message) {
                m.sent.push(message.clone());
            }
        }
    }

    /// Pulls back the latest moment that can be pulled back. One that turns out not to be
    /// stands from then on, so that it does not block the ones before it.
    pub fn back(&mut self, make: impl FnMut(&Call) -> Result<(), String>) -> Option<Result<Pulled, String>> {
        let m = self.moments.iter_mut().rfind(|m| m.on && !m.locked)?;
        if let Err(why) = m.undo.iter().try_for_each(make) {
            m.locked = true;
            return Some(Err(format!("I could not undo “{}”. {why}", m.label)));
        }
        m.on = false;
        Some(Ok(Pulled { id: m.id, label: m.label.clone(), out_of_date: m.sent.clone() }))
    }

    /// Brings forward the earliest moment that was pulled back, and says which it was.
    pub fn forward(&mut self, make: impl FnMut(&Call) -> Result<(), String>) -> Option<Result<(u64, String), String>> {
        let m = self.moments.iter_mut().find(|m| !m.on)?;
        if let Err(why) = m.did.iter().try_for_each(make) {
            return Some(Err(format!("I could not do “{}” again. {why}", m.label)));
        }
        m.on = true;
        Some(Ok((m.id, m.label.clone())))
    }

    /// The most recent moments, oldest first. The face draws the near past, not all of history,
    /// so what is sent stays small however long Luna has been running.
    pub fn view(&self) -> Vec<MomentView> {
        const RECENT: usize = 24;
        let skip = self.moments.len().saturating_sub(RECENT);
        self.moments[skip..].iter().map(|m| MomentView { label: m.label.clone(), on: m.on, locked: m.locked }).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn call(n: i64) -> Call {
        Call { verb: "counter.add".into(), args: json!({ "n": n }) }
    }
    fn act(j: &mut Journal, label: &str, n: i64) {
        j.record(call(n), vec![call(-n)]);
        assert!(j.commit(label, false));
    }
    fn send(j: &mut Journal, n: i64) {
        j.record(call(n), vec![]);
        assert!(j.commit("sent", true));
    }

    /// Pulls back, and returns what that was and the calls it made.
    fn back(j: &mut Journal) -> Option<(Pulled, Vec<Call>)> {
        let mut made = Vec::new();
        let pulled = j.back(|call| Ok(made.push(call.clone())))?.unwrap();
        Some((pulled, made))
    }
    fn forward(j: &mut Journal) -> Option<(String, Vec<Call>)> {
        let mut made = Vec::new();
        let (_, label) = j.forward(|call| Ok(made.push(call.clone())))?.unwrap();
        Some((label, made))
    }

    #[test]
    fn back_and_forward_walk_the_moments_in_order() {
        let mut j = Journal::default();
        act(&mut j, "one", 1);
        act(&mut j, "two", 2);
        assert_eq!(back(&mut j).unwrap().1, [call(-2)]);
        assert_eq!(back(&mut j).unwrap().1, [call(-1)]);
        assert_eq!(back(&mut j), None);
        assert_eq!(forward(&mut j), Some(("one".into(), vec![call(1)])));
        assert_eq!(forward(&mut j), Some(("two".into(), vec![call(2)])));
        assert_eq!(forward(&mut j), None);
    }

    #[test]
    fn calls_inside_a_moment_undo_in_reverse() {
        let mut j = Journal::default();
        j.record(call(1), vec![call(-1)]);
        j.record(call(2), vec![call(-2)]);
        j.commit("both", false);
        assert_eq!(back(&mut j).unwrap().1, [call(-2), call(-1)]);
    }

    #[test]
    fn a_new_moment_drops_what_was_pulled_back_and_an_empty_one_leaves_no_trace() {
        let mut j = Journal::default();
        act(&mut j, "one", 1);
        act(&mut j, "two", 2);
        back(&mut j);
        assert!(!j.commit("nothing happened", false));
        act(&mut j, "three", 3);
        assert_eq!(j.view().into_iter().map(|m| m.label).collect::<Vec<_>>(), ["one", "three"]);
        assert_eq!(forward(&mut j), None);
    }

    #[test]
    fn a_moment_that_cannot_be_undone_stands_and_does_not_block_the_rest() {
        let mut j = Journal::default();
        act(&mut j, "one", 1);
        act(&mut j, "two", 2);
        assert_eq!(j.back(|_| Err("It is gone.".into())), Some(Err("I could not undo “two”. It is gone.".into())));
        assert!(j.view()[1].on && j.view()[1].locked);
        assert_eq!(back(&mut j).unwrap().0.label, "one");
        assert!(j.forward(|_| Err("It is gone.".into())).unwrap().is_err());
        assert_eq!(forward(&mut j).unwrap().0, "one", "a failed redo can be tried again");
    }

    #[test]
    fn a_message_is_out_of_date_only_without_the_change_it_was_about() {
        let on = |id: &str| Call { verb: "thing.change".into(), args: json!({ "id": id }) };
        let mut j = Journal::default();
        for id in ["a", "b"] {
            j.record(on(id), vec![]);
            j.commit(id, false);
        }
        send(&mut j, 9);
        j.sent_about("a", &call(9), call(0));

        assert_eq!(back(&mut j).unwrap().0, Pulled { id: 2, label: "b".into(), out_of_date: vec![] });
        assert_eq!(back(&mut j).unwrap().0, Pulled { id: 1, label: "a".into(), out_of_date: vec![call(9)] });
        assert_eq!(back(&mut j), None, "the sent moment itself cannot be pulled back");
        assert!(j.view()[2].locked && j.view()[2].on);
        assert_eq!(forward(&mut j), Some(("a".into(), vec![on("a"), call(0)])), "who was told is done again too");
    }
}
