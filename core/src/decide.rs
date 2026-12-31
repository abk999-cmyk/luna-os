//! "Which is it?": every quick judgement Luna makes on the instant path, behind one door.
//!
//! A question is what was heard plus the allowed answers; the reply is a probability for each.
//! Today a small rulebook answers on the machine. A hosted decision model could take its place
//! by implementing `Decider`. When no answer is likely enough, Luna does not guess: it asks
//! the language model, and the tally records that it had to.

use serde::Serialize;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Ask {
    /// Is this reply to a hold a yes, a no, or a change to the draft? Options in that order.
    HoldReply,
    /// Which of these things is meant? Options are the things, by the words that name them.
    WhichItem,
    /// Is there anything left that needs the language model? Options: no, yes.
    /// `heard` is the part of the sentence the machine could not handle itself.
    NeedsModel,
}

pub struct Question<'a> {
    pub ask: Ask,
    pub heard: &'a str,
    pub options: &'a [&'a str],
}

pub trait Decider: Send {
    /// One probability per option, in the same order.
    fn weigh(&self, question: &Question) -> Vec<f64>;
}

/// Below this, Luna counts itself unsure.
const SURE: f64 = 0.9;

#[derive(Debug, Default, Clone, Copy, PartialEq, Serialize)]
pub struct Count {
    pub asked: u32,
    pub unsure: u32,
}

/// How often the machine could decide by itself. Counts only; never what was said.
#[derive(Debug, Default, Clone, Copy, PartialEq, Serialize)]
pub struct Tally {
    pub hold_reply: Count,
    pub which_item: Count,
    /// Here "unsure" means the sentence went on to the language model.
    pub needs_model: Count,
}

pub struct Decisions {
    decider: Box<dyn Decider>,
    pub tally: Tally,
}

impl Decisions {
    pub fn new(decider: impl Decider + 'static) -> Decisions {
        Decisions { decider: Box::new(decider), tally: Tally::default() }
    }

    /// The answer, if one is likely enough to act on. `count` is false for half-heard
    /// sentences, which are asked about many times and would drown the tally.
    pub fn ask(&mut self, question: &Question, count: bool) -> Option<usize> {
        let weights = self.decider.weigh(question);
        let best = weights.iter().enumerate().max_by(|a, b| a.1.total_cmp(b.1)).filter(|(_, p)| **p >= SURE).map(|(i, _)| i);
        if count {
            let (slot, unsure) = match question.ask {
                Ask::HoldReply => (&mut self.tally.hold_reply, best.is_none() || best == Some(2)),
                Ask::WhichItem => (&mut self.tally.which_item, best.is_none()),
                Ask::NeedsModel => (&mut self.tally.needs_model, best != Some(0)),
            };
            slot.asked += 1;
            slot.unsure += u32::from(unsure);
        }
        best
    }
}

/// Lower-case words with apostrophes and full stops dropped: "Don't!" is "dont", "3 p.m." is "3 pm".
pub fn words(text: &str) -> Vec<String> {
    let clean: String = text.to_lowercase().chars().filter(|c| !matches!(c, '\'' | '’' | '.')).map(|c| if c.is_alphanumeric() || c == ':' { c } else { ' ' }).collect();
    clean.split_whitespace().map(|w| w.trim_matches(':').to_string()).filter(|w| !w.is_empty()).collect()
}

/// Whether two names can be the same person: every word of one is in the other, so "Maya" is
/// "Maya Chen" and "Sam Chen" is not.
pub fn same_name(a: &str, b: &str) -> bool {
    let (a, b) = (words(a), words(b));
    let within = |a: &[String], b: &[String]| !a.is_empty() && a.iter().all(|w| b.contains(w));
    within(&a, &b) || within(&b, &a)
}

pub struct Rulebook;

impl Rulebook {
    fn hold_reply(heard: &str) -> Vec<f64> {
        const POLITE: [&str; 8] = ["please", "luna", "um", "uh", "now", "just", "oh", "then"];
        const YES: [&str; 17] = ["yes", "yeah", "yep", "send", "it", "that", "ok", "okay", "go", "ahead", "do", "sure", "fine", "good", "great", "perfect", "this"];
        const STRONG: [&str; 7] = ["yes", "yeah", "yep", "send", "ahead", "do", "sure"];
        const NO: [&str; 15] = ["no", "nope", "dont", "not", "cancel", "stop", "never", "mind", "leave", "send", "it", "that", "thanks", "this", "do"];
        const REFUSE: [&str; 5] = ["dont", "not", "cancel", "stop", "never"];

        let said: Vec<String> = words(heard).into_iter().filter(|w| !POLITE.contains(&w.as_str())).collect();
        let all = |set: &[&str]| !said.is_empty() && said.iter().all(|w| set.contains(&w.as_str()));
        let any = |set: &[&str]| said.iter().any(|w| set.contains(&w.as_str()));

        // "Send it?" asks, and "don't cancel it" wants the opposite of what "cancel" says
        let negated = any(&["dont", "not"]) || (any(&["never"]) && !any(&["mind"]));
        if heard.contains('?') || (negated && any(&["cancel", "stop", "leave"])) {
            return vec![0.1, 0.05, 0.85];
        }
        if any(&REFUSE) || any(&["no", "nope", "leave"]) {
            // "no, send it" says both things, so it is neither
            let mixed = any(&["send", "do"]) && !any(&REFUSE);
            return if all(&NO) && !mixed { vec![0.0, 0.98, 0.02] } else { vec![0.05, 0.15, 0.8] };
        }
        if all(&YES) && any(&STRONG) { vec![0.98, 0.0, 0.02] } else { vec![0.1, 0.05, 0.85] }
    }

    fn which_item(heard: &str, options: &[&str]) -> Vec<f64> {
        let heard = words(heard);
        let score = |option: &&str| words(option).iter().filter(|w| w.len() >= 3 && !matches!(w.as_str(), "with" | "the" | "and" | "for") && heard.contains(w)).count();
        let scores: Vec<usize> = options.iter().map(score).collect();
        let best = scores.iter().copied().max().unwrap_or(0);
        let tied = scores.iter().filter(|s| **s == best).count();
        scores.iter().map(|s| if best > 0 && *s == best { 1.0 / tied as f64 } else { 0.0 }).collect()
    }
}

impl Decider for Rulebook {
    fn weigh(&self, question: &Question) -> Vec<f64> {
        match question.ask {
            Ask::HoldReply => Rulebook::hold_reply(question.heard),
            Ask::WhichItem => Rulebook::which_item(question.heard, question.options),
            Ask::NeedsModel => {
                if words(question.heard).is_empty() { vec![1.0, 0.0] } else { vec![0.0, 1.0] }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn reply(heard: &str) -> Option<usize> {
        Decisions::new(Rulebook).ask(&Question { ask: Ask::HoldReply, heard, options: &["yes", "no", "edit"] }, true)
    }

    #[test]
    fn only_a_plain_yes_is_a_yes() {
        for yes in ["Send it.", "yes", "Yes, send it please", "OK, go ahead", "yeah do it", "Sure"] {
            assert_eq!(reply(yes), Some(0), "{yes}");
        }
        for no in ["Don't send that", "No.", "not now", "never mind", "Do not send it", "cancel that", "leave it"] {
            assert_eq!(reply(no), Some(1), "{no}");
        }
        for neither in ["", "No, wait, send it", "no send it", "Send it to Maya", "Yes but make it shorter", "make it shorter", "okay", "looks good", "send it tomorrow", "yes no", "I didn't say send it", "Send it?", "Sure?", "Don't cancel it", "Don't stop, send it"] {
            assert_eq!(reply(neither), None, "{neither}");
        }
    }

    #[test]
    fn a_first_name_is_the_same_person_and_a_shared_one_is_not() {
        assert!(same_name("maya", "Maya Chen") && same_name("Maya Chen <maya@studio.example>", "Maya Chen"));
        assert!(!same_name("Sam Chen", "Maya Chen") && !same_name("", "Maya Chen"));
    }

    #[test]
    fn an_item_is_chosen_only_when_one_stands_out() {
        let items = ["Dentist", "Design review with Maya", "Walkthrough with Maya"];
        let mut decisions = Decisions::new(Rulebook);
        let mut which = |heard| decisions.ask(&Question { ask: Ask::WhichItem, heard, options: &items }, true);
        assert_eq!(which("move the dentist to Friday"), Some(0));
        assert_eq!(which("the design review"), Some(1));
        assert_eq!(which("the one with Maya"), None, "two things are with Maya");
        assert_eq!(which("the gym"), None);
        assert_eq!(decisions.tally.which_item, Count { asked: 4, unsure: 2 });
    }
}
