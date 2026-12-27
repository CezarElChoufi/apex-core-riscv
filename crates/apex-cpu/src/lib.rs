//! The APEX CPU: a functional model of a 32-bit RISC-V processor.
//!
//! It implements RV32IM with Zicsr, Zifencei and the machine privilege mode.
//! "Functional" means it gets the *results* of every instruction right, but
//! says nothing about how long real hardware would take.
//!
//! The crate knows nothing about RAM sizes, devices or files. It reaches the
//! outside world only through the [`Bus`] trait.

mod bus;
mod cpu;
mod csr;
mod disasm;
mod isa;

pub use bus::{Bus, BusError, Width};
pub use cpu::{Cpu, Exception, Interrupt, MemAccess, Step, Trap};
pub use csr::{csr_name, Csrs};
pub use disasm::disassemble;
pub use isa::{decode, AluOp, BranchOp, CsrOp, CsrSource, Instr, LoadOp, MulOp, Reg};
