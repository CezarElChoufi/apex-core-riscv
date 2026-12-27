//! The APEX board: the computer built around the APEX CPU.
//!
//! The memory map follows QEMU's `virt` machine, so a guest program built for
//! one runs unchanged on the other.

mod board;
mod builtin;
mod elf;
mod machine;
mod timer;
mod uart;

pub use board::{Board, EXIT_BASE, RAM_BASE, TIMER_BASE, UART_BASE};
pub use builtin::{builtin, Builtin, BUILTINS};
pub use elf::{Image, LoadError, Segment};
pub use machine::{Limits, Machine, Stop};
pub use timer::{Timer, TICKS_PER_SECOND};
pub use uart::Uart;
