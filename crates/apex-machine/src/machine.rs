//! A whole computer: CPU, board and a loaded program.

use crate::{Board, Image, LoadError};
use apex_cpu::{Cpu, Exception, Step, Trap};

/// Why [`Machine::run`] returned.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Stop {
    /// The guest asked to stop. Zero means success.
    Exited(u32),
    /// The instruction budget ran out.
    Budget,
    /// Execution reached a breakpoint; that instruction has not run yet.
    Breakpoint(u32),
    /// The guest trapped at `pc` with no usable trap handler. Real hardware
    /// would fault on the handler address forever.
    NoTrapHandler { pc: u32, trap: Trap },
}

#[derive(Clone, Debug)]
pub struct Machine {
    pub cpu: Cpu,
    pub board: Board,
    image: Image,
    /// Address that official RISC-V tests write their result to.
    tohost: Option<u32>,
    stopped: Option<Stop>,
}

impl Machine {
    /// Build a machine and place `image` in its RAM.
    pub fn new(image: Image, ram_bytes: usize) -> Result<Machine, LoadError> {
        let board = load(&image, ram_bytes)?;
        let tohost = image.symbol("tohost");
        Ok(Machine { cpu: Cpu::new(image.entry), board, image, tohost, stopped: None })
    }

    /// Return to the state just after loading.
    pub fn reset(&mut self) {
        self.board = load(&self.image, self.board.ram_size())
            .expect("the image fitted in this much RAM when the machine was built");
        self.cpu = Cpu::new(self.image.entry);
        self.stopped = None;
    }

    pub fn image(&self) -> &Image {
        &self.image
    }

    /// Set once the guest has finished. A finished machine must be reset
    /// before it can run again.
    pub fn stopped(&self) -> Option<Stop> {
        self.stopped
    }

    /// Execute a single instruction.
    pub fn step(&mut self) -> Step {
        let step = self.cpu.step(&mut self.board);
        self.stopped = self.stop_reason(&step);
        step
    }

    fn stop_reason(&mut self, step: &Step) -> Option<Stop> {
        if let Some(code) = self.board.exit_code() {
            return Some(Stop::Exited(code));
        }
        if let Some(trap) = step.trap {
            // If the handler's own address cannot be fetched, the next step
            // would trap to the same place, and so on without end.
            let handler = step.next_pc;
            if self.board.ram(handler, 4).is_none() {
                return Some(Stop::NoTrapHandler { pc: step.pc, trap });
            }
        }
        // Official tests store 1 for a pass, or (test number << 1) | 1.
        let store = step.mem.filter(|m| m.is_store && m.value != 0)?;
        (Some(store.addr) == self.tohost).then_some(Stop::Exited(store.value >> 1))
    }

    /// Run until something stops the guest, for at most `budget` steps.
    /// `observe` sees every step.
    pub fn run(
        &mut self,
        budget: u64,
        breakpoints: &[u32],
        mut observe: impl FnMut(&Step),
    ) -> Stop {
        for executed in 0..budget {
            if let Some(stop) = self.stopped {
                return stop;
            }
            // Not checked on the first step, so that running again after
            // hitting a breakpoint moves past it.
            if executed > 0 && breakpoints.contains(&self.cpu.pc()) {
                return Stop::Breakpoint(self.cpu.pc());
            }
            observe(&self.step());
        }
        self.stopped.unwrap_or(Stop::Budget)
    }
}

fn load(image: &Image, ram_bytes: usize) -> Result<Board, LoadError> {
    let mut board = Board::new(ram_bytes);
    for s in &image.segments {
        let outside = LoadError::OutsideRam { addr: s.addr, size: s.mem_size };
        let ram = board.ram_mut(s.addr, s.mem_size as usize).ok_or(outside)?;
        ram[..s.data.len()].copy_from_slice(&s.data);
    }
    Ok(board)
}

/// Short human-readable description of an exception.
fn explain(trap: Trap) -> String {
    let what = match trap.cause {
        Exception::InstructionMisaligned => "jump to misaligned address",
        Exception::InstructionAccessFault => "no executable memory at",
        Exception::IllegalInstruction => "illegal instruction",
        Exception::LoadMisaligned => "misaligned load from",
        Exception::LoadAccessFault => "load from unmapped address",
        Exception::StoreMisaligned => "misaligned store to",
        Exception::StoreAccessFault => "store to unmapped address",
        Exception::Breakpoint => return "breakpoint instruction".into(),
        Exception::EnvironmentCall => return "environment call".into(),
    };
    format!("{what} {:#010x}", trap.value)
}

impl std::fmt::Display for Stop {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Stop::Exited(0) => write!(f, "guest exited successfully"),
            Stop::Exited(code) => write!(f, "guest exited with code {code}"),
            Stop::Budget => write!(f, "instruction budget used up"),
            Stop::Breakpoint(pc) => write!(f, "breakpoint at {pc:#010x}"),
            Stop::NoTrapHandler { pc, trap } => {
                write!(f, "{} (at pc {pc:#010x}, no trap handler set)", explain(*trap))
            }
        }
    }
}
