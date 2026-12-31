//! Time: everything Luna changed, as moments that can be pulled back and brought forward.
//!
//! The journal only keeps the record. It hands back the calls to make and the session makes
//! them, so undo runs through exactly the same doors as the original act.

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
    label: String,
    did: Vec<Call>,
    undo: Vec<Call>, // already in the order to make them
    on: bool,
    /// Set when this moment cannot be pulled back (a sent email), with whether a
    /// correction has already been offered for it.
    sent: Option<bool>,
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
    pub label: String,
    pub undo: Vec<Call>,
    /// Something that was sent on the strength of this moment and is now out of date.
    pub out_of_date: Option<Call>,
}

#[derive(Debug, Default)]
pub struct Journal {
    moments: Vec<Moment>,
    open: Vec<(Call, Vec<Call>)>,
}

impl Journal {
    /// Records one call and how to undo it, as part of the moment being made.
    pub fn record(&mut self, did: Call, undo: Vec<Call>) {
        self.open.push((did, undo));
    }

    /// Closes the moment being made. `sent` marks one that cannot be pulled back. A moment in
    /// which nothing changed leaves no trace; a new one discards what was pulled back before it.
    pub fn commit(&mut self, label: &str, sent: bool) -> bool {
        if self.open.is_empty() {
            return false;
        }
        let mut moment = Moment { label: label.into(), did: Vec::new(), undo: Vec::new(), on: true, sent: sent.then_some(false) };
        for (did, undo) in self.open.drain(..) {
            moment.did.push(did);
            moment.undo.splice(0..0, undo); // later calls are undone first
        }
        self.moments.retain(|m| m.on);
        self.moments.push(moment);
        true
    }

    /// Pulls back the latest moment that can be pulled back.
    pub fn back(&mut self) -> Option<Pulled> {
        let at = self.moments.iter().rposition(|m| m.on && m.sent.is_none())?;
        self.moments[at].on = false;
        let out_of_date = self.moments.get_mut(at + 1).filter(|next| next.sent == Some(false)).and_then(|next| {
            next.sent = Some(true);
            next.did.last().cloned()
        });
        let m = &self.moments[at];
        Some(Pulled { label: m.label.clone(), undo: m.undo.clone(), out_of_date })
    }

    /// Brings forward the earliest moment that was pulled back.
    pub fn forward(&mut self) -> Option<(String, Vec<Call>)> {
        let m = self.moments.iter_mut().find(|m| !m.on)?;
        m.on = true;
        Some((m.label.clone(), m.did.clone()))
    }

    /// The most recent moments, oldest first. The face draws the near past, not all of history,
    /// so what is sent stays small however long Luna has been running.
    pub fn view(&self) -> Vec<MomentView> {
        const RECENT: usize = 24;
        let skip = self.moments.len().saturating_sub(RECENT);
        self.moments[skip..].iter().map(|m| MomentView { label: m.label.clone(), on: m.on, locked: m.sent.is_some() }).collect()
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

    #[test]
    fn back_and_forward_walk_the_moments_in_order() {
        let mut j = Journal::default();
        act(&mut j, "one", 1);
        act(&mut j, "two", 2);
        assert_eq!(j.back().unwrap().undo, [call(-2)]);
        assert_eq!(j.back().unwrap().undo, [call(-1)]);
        assert_eq!(j.back(), None);
        assert_eq!(j.forward(), Some(("one".into(), vec![call(1)])));
        assert_eq!(j.forward(), Some(("two".into(), vec![call(2)])));
        assert_eq!(j.forward(), None);
    }

    #[test]
    fn calls_inside_a_moment_undo_in_reverse() {
        let mut j = Journal::default();
        j.record(call(1), vec![call(-1)]);
        j.record(call(2), vec![call(-2)]);
        j.commit("both", false);
        assert_eq!(j.back().unwrap().undo, [call(-2), call(-1)]);
    }

    #[test]
    fn a_new_moment_drops_what_was_pulled_back_and_an_empty_one_leaves_no_trace() {
        let mut j = Journal::default();
        act(&mut j, "one", 1);
        act(&mut j, "two", 2);
        j.back();
        assert!(!j.commit("nothing happened", false));
        act(&mut j, "three", 3);
        assert_eq!(j.view().into_iter().map(|m| m.label).collect::<Vec<_>>(), ["one", "three"]);
        assert_eq!(j.forward(), None);
    }

    #[test]
    fn a_sent_moment_stays_and_is_reported_out_of_date_once() {
        let mut j = Journal::default();
        act(&mut j, "move", 1);
        send(&mut j, 9);
        assert_eq!(j.back(), Some(Pulled { label: "move".into(), undo: vec![call(-1)], out_of_date: Some(call(9)) }));
        assert_eq!(j.back(), None, "the sent moment itself cannot be pulled back");
        assert!(j.view()[1].locked && j.view()[1].on);
        j.forward();
        assert_eq!(j.back().unwrap().out_of_date, None, "a correction is offered once");
    }
}
