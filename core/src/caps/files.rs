//! Files: finding things by what they are about, inside one folder and nowhere else.
//!
//! The folder is a private copy of the made-up files in `core/samples/`. The fence is simple:
//! a verb takes only a name that a listing of that folder shows, and the listing holds only
//! plain text files that are really there. Paths, `..` and links are never in it.

use crate::capability::{Capability, Kind, Outcome, Verb, input};
use crate::stage::Tree;
use crate::view;
use serde::Deserialize;
use serde_json::{Value, json};
use std::fs;
use std::io::ErrorKind;
use std::os::unix::fs::MetadataExt;
use std::path::{Path, PathBuf};

const SAMPLES: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/samples");

/// The most of one file that is shown or handed to the model, in characters.
const LONGEST: usize = 8000;
/// The most files one search shows.
const MOST: usize = 12;

/// Words people say around the ones that matter.
const SMALL: &str = " a about all an and any are at by can could did do doc docs document documents every everything file files find for from get have i in is it list look looking me my need of on one open or our please s show some stuff t that the there thing things this to up us want was we what where which who with you your ";

/// The page of the file that is open. It has one name whatever the file is called, so a
/// rename, or undoing one, changes the page in place.
const OPEN: &str = "open";
/// The page of a search is named by this and what was asked, so it can be searched again.
const FOUND: &str = "find:";

pub struct Files {
    root: PathBuf,
    open: Option<String>,
}

struct Match {
    name: String,
    why: String,
    score: f64,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Find {
    query: String,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Read {
    name: String,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Rename {
    name: String,
    new_name: String,
}

/// A name Files will show or give. Both use this one rule, so a rename can always be undone.
fn plain(name: &str) -> bool {
    let lower = name.to_lowercase();
    (lower.ends_with(".txt") || lower.ends_with(".md")) && !name.trim_start().starts_with('.') && !name.contains(|c: char| c == '/' || c.is_control())
}

fn words(text: &str) -> Vec<String> {
    text.to_lowercase().split(|c: char| !c.is_alphanumeric()).filter(|w| !w.is_empty()).map(String::from).collect()
}

/// "invoices" finds "invoice", and "pack" finds "packing".
fn has(words: &[String], wanted: &str) -> bool {
    let ending = |long: &str, short: &str| long.strip_prefix(short).is_some_and(|rest| ["", "s", "es", "ed", "ing", "ly"].contains(&rest));
    words.iter().any(|w| ending(w, wanted) || ending(wanted, w))
}

fn quoted(words: &[&str]) -> String {
    words.iter().map(|w| format!("“{w}”")).collect::<Vec<_>>().join(", ")
}

/// The part of a text that is shown, and whether anything was left off.
fn start(text: &str) -> (&str, bool) {
    text.char_indices().nth(LONGEST).map_or((text, false), |(at, _)| (&text[..at], true))
}

fn count(n: usize) -> String {
    match n {
        0 => "No file matches".into(),
        1 => "1 file".into(),
        n => format!("{n} files"),
    }
}

impl Files {
    pub fn demo() -> Files {
        Files { root: crate::claude::home().join("files"), open: None }
    }

    #[cfg(test)]
    fn at(root: PathBuf) -> Files {
        Files { root, open: None }
    }

    /// Puts the made-up files in place on first use, so the repo's own are never changed.
    fn prepare(&self) -> Result<(), String> {
        let copy = || -> std::io::Result<()> {
            fs::create_dir_all(&self.root)?;
            for entry in fs::read_dir(SAMPLES)? {
                let entry = entry?;
                fs::copy(entry.path(), self.root.join(entry.file_name()))?;
            }
            Ok(())
        };
        match fs::symlink_metadata(&self.root) {
            Ok(found) if found.is_dir() => Ok(()),
            Ok(_) => Err("The files folder is a link or not a folder, so I will not use it.".into()),
            Err(_) => copy().map_err(|e| format!("I could not set up the files folder ({e}).")),
        }
    }

    /// Every file there is, by name. An entry's own type is looked at, so a link is not a file.
    fn names(&self) -> Vec<String> {
        let entries = fs::read_dir(&self.root).into_iter().flatten().flatten();
        let mut names: Vec<String> = entries.filter(|e| e.file_type().is_ok_and(|t| t.is_file())).filter_map(|e| e.file_name().into_string().ok()).filter(|n| plain(n)).collect();
        names.sort();
        names
    }

    /// The one way from a name to a place on disk.
    fn path(&self, name: &str) -> Result<PathBuf, String> {
        if self.names().iter().any(|n| n == name) { Ok(self.root.join(name)) } else { Err(format!("There is no file called “{name}”. Use files_find to get the exact name.")) }
    }

    fn text(&self, name: &str) -> Result<String, String> {
        let bytes = fs::read(self.path(name)?).map_err(|e| format!("I could not read “{name}” ({e})."))?;
        Ok(String::from_utf8_lossy(&bytes).into_owned())
    }

    /// The files that fit, best first. A word counts for more in the name than inside, and for
    /// less the more files have it. With no telling word at all, every file fits.
    fn search(&self, query: &str) -> Vec<Match> {
        let mut wanted = words(query);
        wanted.retain(|w| !SMALL.contains(&format!(" {w} ")));
        wanted.sort();
        wanted.dedup();
        let files: Vec<_> = self.names().into_iter().map(|name| (words(&name), words(&self.text(&name).unwrap_or_default()), name)).collect();
        let shared: Vec<f64> = wanted.iter().map(|w| files.iter().filter(|(title, inside, _)| has(title, w) || has(inside, w)).count() as f64).collect();

        let mut found: Vec<Match> = Vec::new();
        for (title, inside, name) in files {
            let (mut score, mut in_title, mut in_text) = (0.0, Vec::new(), Vec::new());
            for (word, shared) in wanted.iter().zip(&shared) {
                if has(&title, word) {
                    score += 3.0 / shared;
                    in_title.push(word.as_str());
                } else if has(&inside, word) {
                    score += 1.0 / shared;
                    in_text.push(word.as_str());
                }
            }
            let why = match (in_title.is_empty(), in_text.is_empty()) {
                (true, true) => String::new(),
                (false, true) => format!("Called {}", quoted(&in_title)),
                (true, false) => format!("Mentions {}", quoted(&in_text)),
                (false, false) => format!("Called {}, mentions {}", quoted(&in_title), quoted(&in_text)),
            };
            if score > 0.0 || wanted.is_empty() {
                found.push(Match { name, why, score });
            }
        }
        found.sort_by(|a, b| b.score.total_cmp(&a.score));
        // next to a good match, a file that only shares a passing word is noise
        let best = found.first().map_or(0.0, |m| m.score);
        found.retain(|m| m.score * 4.0 >= best);
        found
    }
}

/// Renames without ever replacing a file: making a second link fails if the new name is taken,
/// where a plain rename would write over it.
fn rename(from: &Path, to: &Path) -> std::io::Result<()> {
    match fs::hard_link(from, to) {
        Ok(()) => fs::remove_file(from),
        // on a Mac "lease.txt" and "Lease.txt" are one file, and only its capitals change
        Err(e) if e.kind() == ErrorKind::AlreadyExists && to.to_string_lossy().to_lowercase() == from.to_string_lossy().to_lowercase() && fs::symlink_metadata(from)?.ino() == fs::symlink_metadata(to)?.ino() => fs::rename(from, to),
        Err(e) => Err(e),
    }
}

impl Capability for Files {
    fn name(&self) -> &'static str {
        "files"
    }

    fn verbs(&self) -> Vec<Verb> {
        let name = json!({ "type": "string", "description": "The exact file name, with its ending." });
        vec![
            Verb::new(
                "find",
                Kind::Read,
                "Looking through your files",
                "Find files by words in their name or contents, best match first, and show the list. If they want one file and the first match is clearly it, call files_read next.",
                json!({ "type": "object", "properties": { "query": { "type": "string", "description": "What they said about it, in their words. Empty lists every file." } }, "required": ["query"], "additionalProperties": false }),
            ),
            Verb::new("read", Kind::Read, "Opening the file", "Open one file: shows it to the person and gives you its text. Long files are cut short.", json!({ "type": "object", "properties": { "name": name }, "required": ["name"], "additionalProperties": false })),
            Verb::new(
                "rename",
                Kind::Change,
                "Renaming it",
                "Give one file a new name. It never replaces another file.",
                json!({ "type": "object", "properties": { "name": name, "new_name": { "type": "string", "description": "The new name. Without an ending, the old one is kept." } }, "required": ["name", "new_name"], "additionalProperties": false }),
            ),
        ]
    }

    fn call(&mut self, verb: &str, args: &Value) -> Result<Outcome, String> {
        self.prepare()?;
        match verb {
            "find" => {
                let a: Find = input(args)?;
                let found = self.search(&a.query);
                let shown: Vec<Value> = found.iter().take(MOST).map(|m| json!({ "name": m.name, "why": m.why })).collect();
                Ok(Outcome::new(count(found.len()), json!(shown)).shows(format!("{FOUND}{}", a.query)))
            }
            "read" => {
                let a: Read = input(args)?;
                let text = self.text(&a.name)?;
                let (text, cut) = start(&text);
                let done = Outcome::new(format!("Opened {}", a.name), json!({ "name": a.name, "text": text, "cut_short": cut })).shows(OPEN);
                self.open = Some(a.name);
                Ok(done)
            }
            "rename" => {
                let a: Rename = input(args)?;
                let from = self.path(&a.name)?;
                let ending = from.extension().unwrap_or_default().to_string_lossy();
                let to = if plain(&a.new_name) { a.new_name } else { format!("{}.{ending}", a.new_name) };
                if !plain(&to) {
                    return Err(format!("“{to}” cannot be a file name here. Use plain words, with no slash and no dot at the start."));
                }
                if to == a.name {
                    return Err(format!("It is already called “{to}”."));
                }
                rename(&from, &self.root.join(&to)).map_err(|e| match e.kind() {
                    ErrorKind::AlreadyExists => format!("There is already something called “{to}”. Choose another name."),
                    _ => format!("I could not rename “{}” ({e}).", a.name),
                })?;
                let undo = json!({ "name": to, "new_name": a.name });
                let done = Outcome::new(format!("{} → {to}", a.name), json!({ "name": to })).undo("files.rename", undo).shows(OPEN);
                self.open = Some(to);
                Ok(done)
            }
            other => Err(format!("files has no verb called {other}.")),
        }
    }

    fn page(&self, name: &str) -> Option<Tree> {
        if let Some(query) = name.strip_prefix(FOUND) {
            let found = self.search(query);
            let meta = if query.trim().is_empty() { String::new() } else { format!("Looking for “{query}”") };
            let rows = found.iter().take(MOST).enumerate().map(|(i, m)| view::tap(view::item(&format!("file:{}", m.name), &(i + 1).to_string(), &m.name, &m.why), "files.read", json!({ "name": m.name })));
            let more = (found.len() > MOST).then(|| view::note("files.more", &format!("Showing the first {MOST}.")));
            return Some(view::page(&count(found.len()), &meta).kids(rows).kids(more));
        }
        let open = self.open.as_deref().filter(|_| name == OPEN)?;
        let text = self.text(open).ok()?;
        let (text, cut) = start(&text);
        let more = cut.then(|| view::note("files.more", "Only the start of this file is shown."));
        Some(view::page(open, "").kid(view::prose("files.text", text, true)).kids(more))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Files over a temporary copy of the samples, with room beside it for things to escape to.
    struct Rig {
        dir: PathBuf,
        files: Files,
    }

    impl Rig {
        fn new(test: &str) -> Rig {
            let dir = std::env::temp_dir().join(format!("luna-files-{}-{test}", std::process::id()));
            fs::create_dir_all(&dir).unwrap();
            let files = Files::at(dir.join("files"));
            files.prepare().unwrap();
            fs::write(dir.join("secret.txt"), "zeppelin").unwrap();
            Rig { files, dir }
        }
        fn found(&mut self, query: &str) -> Vec<String> {
            let found = self.files.call("find", &json!({ "query": query })).unwrap().result;
            found.as_array().unwrap().iter().map(|m| m["name"].as_str().unwrap().to_string()).collect()
        }
        fn rename(&mut self, name: &str, new_name: &str) -> Result<Outcome, String> {
            self.files.call("rename", &json!({ "name": name, "new_name": new_name }))
        }
        /// Everything in the folder: each name with its contents.
        fn disk(&self) -> Vec<(String, String)> {
            self.files.names().into_iter().map(|n| (n.clone(), self.files.text(&n).unwrap())).collect()
        }
    }

    impl Drop for Rig {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.dir);
        }
    }

    #[test]
    fn finds_the_right_file_from_ordinary_words() {
        let mut rig = Rig::new("find");
        for (said, name) in [
            ("find the lease", "Flat 4 lease.txt"),
            ("the lease thing from the landlord", "Flat 4 lease.txt"),
            ("that letter about the boiler", "Boiler inspection letter.txt"),
            ("the quarterly plan", "Q1 plan.md"),
            ("what do I pack for Lisbon", "Lisbon packing list.txt"),
            ("Northwind invoices", "Northwind invoice 0107.txt"),
            ("notes from the weekly meeting", "Weekly sync notes.md"),
            ("the thing with the lentils", "Lentil soup.txt"),
        ] {
            assert_eq!(rig.found(said).first().map(String::as_str), Some(name), "{said}");
        }
        assert_eq!(rig.found("zeppelin"), [""; 0]);
        assert_eq!(rig.found("").len(), 10);
    }

    #[test]
    fn matches_say_why_and_open_with_a_touch() {
        let mut rig = Rig::new("page");
        let page = rig.files.call("find", &json!({ "query": "lease from the landlord" })).unwrap().shows.unwrap();
        let tree = rig.files.page(&page).unwrap();
        assert_eq!(tree.kids[0].props["meta"], "Called “lease”, mentions “landlord”");
        let tap: Value = serde_json::from_str(tree.kids[0].props["tap"].as_str().unwrap()).unwrap();
        assert_eq!(tap["verb"], "files.read");
        let opened = rig.files.call("read", &tap["args"]).unwrap();
        let tree = rig.files.page(&opened.shows.unwrap()).unwrap();
        assert_eq!(tree.props["title"], "Flat 4 lease.txt");
        assert_eq!(tree.kids[0].props["text"], opened.result["text"]);
    }

    #[test]
    fn a_long_file_is_cut_and_says_so() {
        let mut rig = Rig::new("long");
        fs::write(rig.files.root.join("Long.txt"), "é".repeat(LONGEST + 1)).unwrap();
        let read = rig.files.call("read", &json!({ "name": "Long.txt" })).unwrap();
        assert_eq!(read.result["text"].as_str().unwrap().chars().count(), LONGEST);
        assert_eq!(read.result["cut_short"], true);
        assert_eq!(rig.files.page(OPEN).unwrap().kids.len(), 2);
    }

    #[test]
    fn a_rename_is_undone_and_redone_exactly_and_the_page_follows() {
        let mut rig = Rig::new("rename");
        let before = rig.disk();
        let done = rig.rename("Flat 4 lease.txt", "Home lease").unwrap();
        let after = rig.disk();
        assert_ne!(after, before);
        assert_eq!(rig.files.page(OPEN).unwrap().props["title"], "Home lease.txt");

        let (verb, undo) = done.undo.unwrap();
        assert_eq!(verb, "files.rename");
        rig.files.call("rename", &undo).unwrap();
        assert_eq!(rig.disk(), before);
        assert_eq!(rig.files.page(OPEN).unwrap().props["title"], "Flat 4 lease.txt");

        rig.rename("Flat 4 lease.txt", "Home lease").unwrap();
        assert_eq!(rig.disk(), after);
    }

    #[test]
    fn a_rename_can_change_only_the_capitals() {
        let mut rig = Rig::new("capitals");
        let undo = rig.rename("Q1 plan.md", "Q1 Plan.md").unwrap().undo.unwrap().1;
        assert!(rig.files.names().contains(&"Q1 Plan.md".to_string()));
        rig.files.call("rename", &undo).unwrap();
        assert!(rig.files.names().contains(&"Q1 plan.md".to_string()));
    }

    #[test]
    fn a_rename_never_replaces_anything() {
        let mut rig = Rig::new("replace");
        std::os::unix::fs::symlink(rig.dir.join("nowhere"), rig.files.root.join("Dangling.txt")).unwrap();
        fs::create_dir(rig.files.root.join("Folder.txt")).unwrap();
        let before = rig.disk();
        for taken in ["Lentil soup.txt", "lentil SOUP", "Dangling.txt", "Folder.txt", "Flat 4 lease.txt"] {
            assert!(rig.rename("Flat 4 lease.txt", taken).is_err(), "{taken}");
        }
        assert_eq!(rig.disk(), before);
    }

    #[test]
    fn nothing_outside_the_folder_can_be_read_or_changed() {
        let mut rig = Rig::new("fence");
        let secret = rig.dir.join("secret.txt");
        std::os::unix::fs::symlink(&secret, rig.files.root.join("Link.txt")).unwrap();
        std::os::unix::fs::symlink(&rig.dir, rig.files.root.join("Way out")).unwrap();
        let before = rig.disk();

        for name in ["../secret.txt", secret.to_str().unwrap(), "./../secret.txt", "Way out/secret.txt", "Link.txt", "..", "", "../files/Q1 plan.md"] {
            assert!(rig.files.call("read", &json!({ "name": name })).is_err(), "read {name}");
            assert!(rig.rename(name, "Mine.txt").is_err(), "renamed {name}");
        }
        for new_name in ["../out.txt", "../out", rig.dir.join("out.txt").to_str().unwrap(), "Way out/out.txt", "..", ".hidden", "", "a\0b"] {
            assert!(rig.rename("Q1 plan.md", new_name).is_err(), "renamed to {new_name}");
        }
        assert_eq!(rig.found("zeppelin secret link"), [""; 0]);
        assert_eq!(rig.disk(), before);
        assert_eq!(fs::read_to_string(&secret).unwrap(), "zeppelin");
        assert!(!rig.dir.join("out.txt").exists());
    }

    #[test]
    fn a_folder_that_is_a_link_is_refused() {
        let rig = Rig::new("root");
        let link = rig.dir.join("link");
        std::os::unix::fs::symlink(&rig.files.root, &link).unwrap();
        assert!(Files::at(link).call("find", &json!({ "query": "lease" })).is_err());
    }

    #[test]
    fn input_that_does_not_fit_is_refused() {
        let mut rig = Rig::new("input");
        for (verb, args) in [("find", json!({})), ("read", json!({ "name": "Q1 plan.md", "path": "/" })), ("rename", json!({ "name": "Q1 plan.md" }))] {
            assert!(rig.files.call(verb, &args).is_err(), "{verb} took {args}");
        }
    }
}
