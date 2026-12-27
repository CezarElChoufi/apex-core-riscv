//! The architecture lab: how long would a real design take?
//!
//! The processor in `apex-cpu` decides *what* every instruction does. This
//! crate watches the steps it executes and works out *when* each one would
//! happen in a chosen hardware design. Nothing here can influence the
//! program, so every configuration computes the same results.
//!
//! The rules of the model are written down in `docs/architecture-lab.md`.

mod branch;
mod cache;
mod lab;
mod options;
mod pipeline;

pub use branch::{Predictor, PredictorKind};
pub use cache::{Access, Cache, CacheConfig, CacheStats, Replacement, WritePolicy};
pub use lab::{Config, Lab, Report};
pub use options::parse_number;
pub use pipeline::{Cause, Op, Pipeline, Redirect, Timing};
