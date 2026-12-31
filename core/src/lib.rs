//! Luna's headless core.
//!
//! The back is built for the model, the front for the person. This crate is the back:
//! capabilities the model can call, the Stage those calls change, the journal that makes
//! every change undoable, and the session loop that ties them together. It draws nothing.

pub mod capability;
pub mod caps;
pub mod claude;
pub mod date;
pub mod decide;
pub mod journal;
pub mod model;
pub mod reflex;
pub mod session;
pub mod stage;
pub mod view;
