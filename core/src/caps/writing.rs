//! Writing: short pieces Luna writes and changes with you, held in memory.
//!
//! An undone piece is put aside rather than dropped. Writing exactly the same thing again,
//! which is what redo does, brings that piece back under its old id, and no id is ever given
//! to a different piece. So whatever still refers to a piece can never land on another one.

use crate::capability::{Capability, Kind, Outcome, Verb, input, nothing};
use crate::stage::Tree;
use crate::view;
use serde::Deserialize;
use serde_json::{Value, json};

struct Piece {
    id: String,
    title: String,
    text: String,
    /// Set while the writing of this piece is undone.
    aside: bool,
}

pub struct Writing {
    pieces: Vec<Piece>,
}

/// The name of the page that lists every piece. The other pages are named by a piece's id.
const ALL: &str = "all";

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Nothing {}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Write {
    title: String,
    text: String,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Change {
    id: String,
    text: String,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Which {
    id: String,
}

fn filled(field: &str, value: &str) -> Result<(), String> {
    if value.trim().is_empty() { Err(format!("The {field} is empty. Send the complete {field}.")) } else { Ok(()) }
}

fn count(n: usize, thing: &str) -> String {
    format!("{n} {thing}{}", if n == 1 { "" } else { "s" })
}

impl Writing {
    pub fn demo() -> Writing {
        let mut writing = Writing { pieces: Vec::new() };
        writing.add("Thank-you to Priya", "Hi Priya,\n\nThank you for the deck. The second half makes the case better than anything I had, and I have borrowed your opening line.\n\nLunch is on me next week.");
        writing.add("Out of office", "I am away until Monday and will not be reading mail.\n\nIf it cannot wait, Maya Chen can help. Otherwise I will reply when I am back.");
        writing
    }

    fn add(&mut self, title: &str, text: &str) -> &Piece {
        let at = self.pieces.iter().position(|p| p.aside && p.title == title && p.text == text).unwrap_or_else(|| {
            self.pieces.push(Piece { id: format!("w-{}", self.pieces.len() + 1), title: title.into(), text: text.into(), aside: true });
            self.pieces.len() - 1
        });
        self.pieces[at].aside = false;
        &self.pieces[at]
    }

    fn all(&self) -> impl DoubleEndedIterator<Item = &Piece> {
        self.pieces.iter().filter(|p| !p.aside)
    }

    fn piece(&mut self, id: &str) -> Result<&mut Piece, String> {
        self.pieces.iter_mut().find(|p| p.id == id && !p.aside).ok_or_else(|| format!("No piece has the id {id}. Use writing_list to see the ids."))
    }
}

impl Capability for Writing {
    fn name(&self) -> &'static str {
        "writing"
    }

    fn verbs(&self) -> Vec<Verb> {
        let id = json!({ "type": "string", "description": "The id of a piece, like w-3." });
        let text = json!({ "type": "string", "description": "The complete text. Plain words, no markdown, a blank line between paragraphs." });
        let one = json!({ "type": "object", "properties": { "id": id }, "required": ["id"], "additionalProperties": false });
        let change = json!({ "type": "object", "properties": { "id": id, "text": text }, "required": ["id", "text"], "additionalProperties": false });
        vec![
            Verb::new(
                "write",
                Kind::Change,
                "Writing it",
                "Write a new note, announcement or other short piece and show it, for the person to read, change or copy. Use it when they say \"write\" or \"draft\". It sends nothing.",
                json!({ "type": "object", "properties": { "title": { "type": "string", "description": "A few words to know it by." }, "text": text }, "required": ["title", "text"], "additionalProperties": false }),
            )
            .streams("text"),
            Verb::new("change", Kind::Change, "Changing it", "Change a piece that is already written, such as making it shorter or warmer. Send the complete new text, not only the part that changes.", change.clone()).streams("text"),
            Verb::new("list", Kind::Read, "Looking through your writing", "List every piece with its id and full text, and show the list. Not needed for a piece that is on screen.", nothing()),
            // the rest are Luna's own: opening a piece from the list, and exact undo
            Verb::new("open", Kind::Read, "Opening it", "", one.clone()).hidden(),
            Verb::new("unwrite", Kind::Change, "Taking it back", "", one).hidden(),
            Verb::new("restore", Kind::Change, "Putting it back", "", change).hidden(),
        ]
    }

    fn call(&mut self, verb: &str, args: &Value) -> Result<Outcome, String> {
        match verb {
            "write" => {
                let a: Write = input(args)?;
                filled("title", &a.title)?;
                filled("text", &a.text)?;
                let piece = self.add(&a.title, &a.text);
                let id = json!({ "id": piece.id });
                Ok(Outcome::new(format!("Wrote “{}”", piece.title), id.clone()).undo("writing.unwrite", id).shows(&piece.id))
            }
            "change" | "restore" => {
                let a: Change = input(args)?;
                filled("text", &a.text)?;
                let piece = self.piece(&a.id)?;
                let was = std::mem::replace(&mut piece.text, a.text);
                let summary = if verb == "change" { format!("Changed “{}”", piece.title) } else { format!("“{}” is as it was", piece.title) };
                Ok(Outcome::new(summary, json!({ "id": piece.id })).undo("writing.restore", json!({ "id": piece.id, "text": was })).shows(&piece.id))
            }
            "list" => {
                let _: Nothing = input(args)?;
                let found: Vec<Value> = self.all().map(|p| json!({ "id": p.id, "title": p.title, "text": p.text })).collect();
                Ok(Outcome::new(count(found.len(), "piece"), json!(found)).shows(ALL))
            }
            "open" => {
                let a: Which = input(args)?;
                let piece = self.piece(&a.id)?;
                Ok(Outcome::new(format!("Opened “{}”", piece.title), json!({ "id": piece.id })).shows(&piece.id))
            }
            "unwrite" => {
                let a: Which = input(args)?;
                let piece = self.piece(&a.id)?;
                piece.aside = true;
                Ok(Outcome::new(format!("Took back “{}”", piece.title), Value::Null))
            }
            other => Err(format!("writing has no verb called {other}.")),
        }
    }

    fn page(&self, name: &str) -> Option<Tree> {
        if name == ALL {
            let newest_first = self.all().rev().enumerate().map(|(i, p)| {
                let row = view::item(&p.id, &(i + 1).to_string(), &p.title, p.text.lines().next().unwrap_or_default());
                view::tap(row, "writing.open", json!({ "id": p.id }))
            });
            return Some(view::page("Your writing", &count(self.all().count(), "piece")).kids(newest_first));
        }
        let piece = self.all().find(|p| p.id == name)?;
        Some(view::page(&piece.title, &count(piece.text.split_whitespace().count(), "word")).kid(view::prose(&format!("{}.text", piece.id), &piece.text, true)))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn note(text: &str) -> Value {
        json!({ "title": "Launch note", "text": text })
    }

    /// Runs a verb and returns the page it put up and the call that takes it back.
    fn run(w: &mut Writing, verb: &str, args: Value) -> (String, (String, Value)) {
        let done = w.call(verb, &args).unwrap();
        (done.shows.unwrap(), done.undo.unwrap())
    }

    fn back(w: &mut Writing, (verb, args): &(String, Value)) {
        w.call(verb.strip_prefix("writing.").unwrap(), args).unwrap();
    }

    fn shown(w: &Writing, page: &str) -> Option<Value> {
        w.page(page).map(|p| p.kids[0].props["text"].clone())
    }

    #[test]
    fn a_piece_is_shown_as_it_is_written_and_changed() {
        let mut w = Writing::demo();
        let (page, _) = run(&mut w, "write", note("The launch moves to Monday.\n\nNothing else changes."));
        let tree = w.page(&page).unwrap();
        assert_eq!((&tree.props["title"], &tree.props["meta"]), (&json!("Launch note"), &json!("8 words")));
        assert_eq!(tree.kids[0].props["copy"], true);

        let (same, _) = run(&mut w, "change", json!({ "id": page, "text": "Launch is Monday." }));
        assert_eq!(same, page);
        assert_eq!(shown(&w, &page), Some(json!("Launch is Monday.")));
        assert_eq!(w.page(&page).unwrap().kids[0].id, tree.kids[0].id, "the text changes in place");
        assert!(w.verbs().iter().filter(|v| !v.hidden && v.kind == Kind::Change).all(|v| v.streams == Some("text")));
    }

    #[test]
    fn undo_and_redo_are_exact_and_keep_the_id() {
        let mut w = Writing::demo();
        let shorter = json!({ "id": "w-3", "text": "Short." });
        let (page, unwrite) = run(&mut w, "write", note("Long."));
        assert_eq!(page, "w-3");
        let (_, restore) = run(&mut w, "change", shorter.clone());
        let (second, unwrite_second) = run(&mut w, "write", note("Long."));

        for _ in 0..2 {
            back(&mut w, &unwrite_second);
            assert_eq!(shown(&w, &second), None);
            back(&mut w, &restore);
            assert_eq!(shown(&w, &page), Some(json!("Long.")));
            back(&mut w, &unwrite);
            assert_eq!(shown(&w, &page), None);
            assert_eq!(w.all().count(), 2);

            assert_eq!(run(&mut w, "write", note("Long.")).0, page);
            run(&mut w, "change", shorter.clone());
            assert_eq!(shown(&w, &page), Some(json!("Short.")));
            assert_eq!(run(&mut w, "write", note("Long.")).0, second);
        }
    }

    #[test]
    fn an_undone_piece_never_lends_its_id_to_another() {
        let mut w = Writing::demo();
        let (page, unwrite) = run(&mut w, "write", note("First."));
        back(&mut w, &unwrite);
        assert_ne!(run(&mut w, "write", note("Second.")).0, page);
        assert!(w.call("change", &json!({ "id": page, "text": "Anything." })).is_err());
    }

    #[test]
    fn the_list_opens_each_piece() {
        let mut w = Writing::demo();
        let listed = w.call("list", &json!({})).unwrap();
        assert_eq!((listed.summary.as_str(), listed.result[0]["id"].as_str()), ("2 pieces", Some("w-1")));
        let page = w.page(&listed.shows.unwrap()).unwrap();
        for row in &page.kids {
            let tap: Value = serde_json::from_str(row.props["tap"].as_str().unwrap()).unwrap();
            assert_eq!(tap["verb"], "writing.open");
            assert_eq!(w.call("open", &tap["args"]).unwrap().shows.as_deref(), Some(row.id.as_str()));
        }
    }

    #[test]
    fn input_that_does_not_fit_is_refused_and_changes_nothing() {
        let mut w = Writing::demo();
        for (verb, args) in [
            ("write", json!({ "title": "No text" })),
            ("write", json!({ "title": "Extra", "text": "Hello.", "to": "team" })),
            ("write", json!({ "title": "Empty", "text": " " })),
            ("change", json!({ "id": "w-1", "text": "" })),
            ("change", json!({ "id": "w-9", "text": "Hello." })),
            ("list", json!({ "all": true })),
        ] {
            assert!(w.call(verb, &args).is_err(), "{verb} took {args}");
        }
        assert_eq!(w.all().count(), 2);
    }
}
