//! The APEX board: the computer built around the APEX CPU.
//!
//! The memory map follows QEMU's `virt` machine, so a guest program built for
//! one runs unchanged on the other.

mod board;
mod elf;
mod machine;

pub use board::{Board, EXIT_BASE, RAM_BASE};
pub use elf::{Image, LoadError, Segment};
pub use machine::{Machine, Stop};
