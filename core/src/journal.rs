//! Time: everything Luna did, as moments that can be pulled back and brought forward.
//!
//! The journal only keeps the record. It hands back the actions to perform and the
//! session performs them, so undo runs through exactly the same doors as the original act.

use crate::stage::Patch;
use serde::Serialize;
use serde_json::Value;

/// One thing that was done, in a form that can be done again.
#[derive(Debug, Clone, PartialEq)]
pub enum Action {
    /// A change to the Stage that no view owns (something the model composed by hand).
    Patch(Patch),
    /// A call to a capability verb.
    Call { verb: String, args: Value },
    /// A view was put on the Stage, or taken off it.
    Open(String),
    Close(String),
}

#[derive(Debug, Clone, PartialEq)]
struct Moment {
    label: String,
    did: Vec<Action>,
    undo: Vec<Action>, // already in the order to perform
    on: bool,
    locked: bool,
}

/// What the face needs to draw the timeline.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct MomentView {
    pub label: String,
    pub on: bool,
    pub locked: bool,
}

#[derive(Debug, Default)]
pub struct Journal {
    moments: Vec<Moment>,
    open: Option<Moment>,
}

impl Journal {
    /// Names the moment being recorded, starting one if none is open.
    pub fn begin(&mut self, label: &str) {
        match &mut self.open {
            Some(m) => m.label = label.into(),
            None => self.open = Some(Moment { label: label.into(), did: Vec::new(), undo: Vec::new(), on: true, locked: false }),
        }
    }

    /// Records one act and how to undo it. Later acts are undone first.
    pub fn record(&mut self, did: Action, undo: Vec<Action>) {
        if self.open.is_none() {
            self.begin("Change");
        }
        let m = self.open.as_mut().expect("just opened");
        m.did.push(did);
        m.undo.splice(0..0, undo);
    }

    /// Marks the open moment as something that cannot be pulled back (a sent email, a payment).
    pub fn lock(&mut self) {
        if let Some(m) = &mut self.open {
            m.locked = true;
        }
    }

    /// Closes the open moment. A moment in which nothing happened leaves no trace.
    /// A new act discards anything that was pulled back and never brought forward.
    pub fn commit(&mut self) -> bool {
        match self.open.take() {
            Some(m) if !m.did.is_empty() => {
                self.moments.retain(|m| m.on);
                self.moments.push(m);
                true
            }
            _ => false,
        }
    }

    /// Pulls back the latest moment that can be pulled back. Returns its label and what to perform.
    pub fn back(&mut self) -> Option<(String, Vec<Action>)> {
        let m = self.moments.iter_mut().rev().find(|m| m.on && !m.locked)?;
        m.on = false;
        Some((m.label.clone(), m.undo.clone()))
    }

    /// Brings forward the earliest moment that was pulled back.
    pub fn forward(&mut self) -> Option<(String, Vec<Action>)> {
        let m = self.moments.iter_mut().find(|m| !m.on)?;
        m.on = true;
        Some((m.label.clone(), m.did.clone()))
    }

    /// The most recent moments, oldest first. The face draws the near past, not all of history,
    /// so what is sent stays small however long Luna has been running.
    pub fn view(&self) -> Vec<MomentView> {
        const RECENT: usize = 24;
        let skip = self.moments.len().saturating_sub(RECENT);
        self.moments[skip..].iter().map(|m| MomentView { label: m.label.clone(), on: m.on, locked: m.locked }).collect()
    }

    /// How many moments there are in all, including those too old to be in `view`.
    pub fn len(&self) -> usize {
        self.moments.len()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn call(n: i64) -> Action {
        Action::Call { verb: "counter.add".into(), args: json!({ "n": n }) }
    }

    fn act(j: &mut Journal, label: &str, n: i64) {
        j.begin(label);
        j.record(call(n), vec![call(-n)]);
        assert!(j.commit());
    }

    #[test]
    fn back_and_forward_walk_the_moments_in_order() {
        let mut j = Journal::default();
        act(&mut j, "one", 1);
        act(&mut j, "two", 2);

        assert_eq!(j.back(), Some(("two".into(), vec![call(-2)])));
        assert_eq!(j.back(), Some(("one".into(), vec![call(-1)])));
        assert_eq!(j.back(), None);
        assert_eq!(j.forward(), Some(("one".into(), vec![call(1)])));
        assert_eq!(j.forward(), Some(("two".into(), vec![call(2)])));
        assert_eq!(j.forward(), None);
    }

    #[test]
    fn steps_inside_a_moment_undo_in_reverse() {
        let mut j = Journal::default();
        j.begin("both");
        j.record(call(1), vec![call(-1)]);
        j.record(call(2), vec![call(-2)]);
        j.commit();
        assert_eq!(j.back().unwrap().1, vec![call(-2), call(-1)]);
    }

    #[test]
    fn a_new_act_drops_what_was_pulled_back() {
        let mut j = Journal::default();
        act(&mut j, "one", 1);
        act(&mut j, "two", 2);
        j.back();
        act(&mut j, "three", 3);
        let labels: Vec<_> = j.view().into_iter().map(|m| m.label).collect();
        assert_eq!(labels, ["one", "three"]);
        assert_eq!(j.forward(), None);
    }

    #[test]
    fn a_locked_moment_stays_and_earlier_ones_can_still_be_pulled_back() {
        let mut j = Journal::default();
        act(&mut j, "move", 1);
        j.begin("send");
        j.record(Action::Call { verb: "mail.send".into(), args: json!({}) }, vec![]);
        j.lock();
        j.commit();

        assert_eq!(j.back().unwrap().0, "move");
        assert_eq!(j.back(), None);
        assert_eq!(j.view()[1], MomentView { label: "send".into(), on: true, locked: true });
    }

    #[test]
    fn an_empty_moment_leaves_no_trace() {
        let mut j = Journal::default();
        j.begin("nothing happened");
        assert!(!j.commit());
        assert!(j.view().is_empty());
    }
}
