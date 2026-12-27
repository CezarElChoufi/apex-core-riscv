//! The emulator as the browser sees it.
//!
//! [`Studio`] holds one machine and answers questions about it in JSON.
//! `exports` makes it callable from JavaScript. Keeping the two apart means
//! that everything except the thin outer layer can be tested without a
//! browser.

mod explain;
mod exports;
pub mod studio;

pub use explain::{explain, fields, Field};
pub use studio::{Pause, Studio};
