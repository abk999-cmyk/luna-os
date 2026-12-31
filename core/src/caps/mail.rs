//! Mail: made-up messages held in memory. "Sending" only adds to an in-memory outbox;
//! nothing leaves this machine. It is still treated as irreversible, because the real one will be.

use crate::capability::{Capability, Kind, Outcome, Preview, Verb, input, nothing};
use crate::decide::same_name;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

#[derive(Debug, Clone, Serialize)]
struct Message {
    id: String,
    from: String,
    subject: String,
}

#[derive(Debug, Clone, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct Send {
    to: String,
    subject: String,
    body: String,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Nothing {}

pub struct Mail {
    waiting: Vec<Message>,
    outbox: Vec<Send>,
}

/// The made-up address book: a name or an address in it becomes "Name <address>". Anything
/// else is kept as given.
fn address(to: &str) -> String {
    const CONTACTS: [(&str, &str); 3] = [("Brightsmile Dental", "front-desk@brightsmile.example"), ("Maya Chen", "maya@studio.example"), ("Hollis Lettings", "office@hollis.example")];
    let wanted = to.to_lowercase();
    match CONTACTS.iter().find(|(name, addr)| if to.contains('@') { wanted.contains(addr) } else { same_name(to, name) }) {
        Some((name, addr)) => format!("{name} <{addr}>"),
        None => to.to_string(),
    }
}

impl Mail {
    pub fn demo() -> Mail {
        let m = |id: &str, from: &str, subject: &str| Message { id: id.into(), from: from.into(), subject: subject.into() };
        Mail { waiting: vec![m("m-maya", "Maya Chen", "Thursday or Friday for the walkthrough?"), m("m-hollis", "Hollis Lettings", "Boiler inspection window")], outbox: Vec::new() }
    }
}

impl Capability for Mail {
    fn name(&self) -> &'static str {
        "mail"
    }

    fn verbs(&self) -> Vec<Verb> {
        let text = json!({ "type": "string" });
        vec![
            Verb::new("needs_reply", Kind::Read, "Looking for mail that needs a reply", "List the messages that are waiting for a reply.", nothing()),
            Verb::new(
                "send",
                Kind::Irreversible,
                "Sending it",
                "Send an email. `to` is a name or an address; a name is looked up in the person's contacts. The person is shown the exact message and must say yes before it goes.",
                json!({ "type": "object", "properties": { "to": text, "subject": text, "body": text }, "required": ["to", "subject", "body"], "additionalProperties": false }),
            )
            .streams("body"),
            Verb::new("sent", Kind::Read, "Checking what was sent", "List the emails sent so far.", nothing()),
        ]
    }

    fn call(&mut self, verb: &str, args: &Value) -> Result<Outcome, String> {
        match verb {
            "needs_reply" => {
                let _: Nothing = input(args)?;
                let n = self.waiting.len();
                Ok(Outcome::new(format!("{n} message{} waiting on you", if n == 1 { "" } else { "s" }), json!(self.waiting)))
            }
            "send" => {
                let mut a: Send = input(args)?;
                a.to = address(&a.to);
                let summary = format!("Sent to {}", a.to.split('<').next().unwrap_or(&a.to).trim());
                let sent = json!({ "sent": true, "to": a.to });
                self.outbox.push(a);
                Ok(Outcome::new(summary, sent))
            }
            "sent" => {
                let _: Nothing = input(args)?;
                Ok(Outcome::new(format!("{} sent", self.outbox.len()), json!(self.outbox)))
            }
            other => Err(format!("mail has no verb called {other}.")),
        }
    }

    fn preview(&self, _verb: &str, args: &Value) -> Preview {
        let field = |key: &str| args.get(key).and_then(Value::as_str).unwrap_or("").to_string();
        Preview {
            title: format!("Send this to {}?", address(&field("to")).split('<').next().unwrap_or_default().trim()),
            why: "An email cannot be pulled back, so I am holding it for your yes.".into(),
            fields: vec![("To".into(), address(&field("to"))), ("Subject".into(), field("subject"))],
            body: field("body").split("\n\n").map(String::from).collect(),
            yes: "Send".into(),
            no: "Not now".into(),
            practice: true,
        }
    }

    fn correction(&self, verb: &str, args: &Value) -> Option<Value> {
        let field = |key: &str| args.get(key).and_then(Value::as_str);
        let subject = field("subject")?;
        (verb == "send").then(|| {
            json!({
                "to": field("to"),
                "subject": format!("Re: {subject}"),
                "body": "Hello,\n\nPlease disregard my last message. Nothing needs to change.\n\nThank you, and sorry for the confusion.",
            })
        })
    }
}
