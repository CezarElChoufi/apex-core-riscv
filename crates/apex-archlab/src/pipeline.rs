//! A classic five-stage, in-order pipeline.
//!
//! Instructions move through fetch (IF), decode (ID), execute (EX), memory
//! (MEM) and write-back (WB). Each stage holds one instruction. Rather than
//! simulating every clock cycle, the model computes the cycle in which each
//! instruction enters each stage: the earliest moment at which it is ready
//! and the stage is free.

use apex_cpu::Reg;

/// What the pipeline needs to know about one instruction.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Op {
    /// Registers read. `x0` means none.
    pub sources: [Reg; 2],
    /// Register written. `x0` means none.
    pub dest: Reg,
    /// The result comes from memory, so it exists one stage later.
    pub is_load: bool,
    /// Cycles needed in IF, EX and MEM; at least 1.
    pub fetch: u32,
    pub execute: u32,
    pub memory: u32,
    pub redirect: Redirect,
}

/// When the address of the following instruction becomes known, if it is not
/// the one the processor would have fetched anyway. Everything fetched in the
/// meantime is thrown away.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Redirect {
    None,
    /// In decode, for jumps to a fixed address: costs one cycle.
    Decode,
    /// After execute, for wrong predictions and computed jumps: two cycles.
    Execute,
    /// After memory, for exceptions and interrupts: three cycles.
    Memory,
}

/// Why the pipeline lost a cycle.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Cause {
    /// Waiting for the result of an earlier instruction.
    Data,
    /// The wrong instructions were fetched after a branch, jump or trap.
    Control,
    /// Waiting for an instruction from memory.
    Fetch,
    /// Waiting for a load or store.
    Memory,
    /// A multiplication or division taking several cycles.
    Execute,
}

impl Cause {
    pub const ALL: [Cause; 5] =
        [Cause::Data, Cause::Control, Cause::Fetch, Cause::Memory, Cause::Execute];
}

/// The cycle (counting from 1) in which an instruction entered each stage.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Timing {
    pub fetch: u64,
    pub decode: u64,
    pub execute: u64,
    pub memory: u64,
    pub write_back: u64,
    /// Cycles lost just before this instruction finished, by [`Cause`].
    pub lost: [u64; 5],
}

#[derive(Clone, Debug)]
pub struct Pipeline {
    forwarding: bool,
    /// Earliest cycle in which an instruction reading register n can execute.
    ready: [u64; 32],
    /// Earliest cycle in which the next instruction can be fetched.
    fetch_from: u64,
    last: Timing,
    lost: [u64; 5],
    count: u64,
}

impl Pipeline {
    pub fn new(forwarding: bool) -> Pipeline {
        // As if an instruction had finished just before the start.
        let last =
            Timing { fetch: 0, decode: 1, execute: 2, memory: 3, write_back: 4, lost: [0; 5] };
        Pipeline { forwarding, ready: [0; 32], fetch_from: 1, last, lost: [0; 5], count: 0 }
    }

    /// Cycles until the last instruction has left the pipeline.
    pub fn cycles(&self) -> u64 {
        if self.count == 0 {
            0
        } else {
            self.last.write_back
        }
    }

    /// Lost cycles in the order of [`Cause::ALL`]. Together with one cycle per
    /// instruction and four to fill the pipeline, they add up to `cycles`.
    pub fn lost(&self) -> [u64; 5] {
        self.lost
    }

    /// The next instruction belongs to a trap handler: nothing after the last
    /// instruction may finish, so fetching starts again once it is through MEM.
    pub fn interrupt(&mut self) {
        if self.count > 0 {
            self.fetch_from = self.last.write_back;
        }
    }

    pub fn push(&mut self, op: &Op) -> Timing {
        let last = self.last;
        // An instruction can enter a stage in the cycle in which the one
        // before it moves on.
        let fetch = self.fetch_from.max(last.decode);
        let decode = (fetch + u64::from(op.fetch)).max(last.execute);
        let in_order = (decode + 1).max(last.memory);
        let operands = op.sources.iter().map(|r| self.ready[r.index()]).max().unwrap_or(0);
        let execute = in_order.max(operands);
        let memory = (execute + u64::from(op.execute)).max(last.write_back);
        let write_back = memory + u64::from(op.memory);

        self.count += 1;
        let lost = self.explain(op, &last, [in_order, execute, memory, write_back]);
        for (total, n) in self.lost.iter_mut().zip(lost) {
            *total += n;
        }

        if op.dest != Reg::ZERO {
            self.ready[op.dest.index()] = match (self.forwarding, op.is_load) {
                // Written in the first half of WB, read in the second half of
                // ID, so the reader executes in the cycle after WB.
                (false, _) => write_back + 1,
                // Handed over directly from the end of MEM or EX.
                (true, true) => write_back,
                (true, false) => memory,
            };
        }
        self.fetch_from = match op.redirect {
            Redirect::None => 0,
            Redirect::Decode => decode + 1,
            Redirect::Execute => execute + u64::from(op.execute),
            Redirect::Memory => write_back,
        };
        self.last = Timing { fetch, decode, execute, memory, write_back, lost };
        self.last
    }

    /// Without delays, one instruction finishes per cycle. Divide the gap in
    /// front of this one among its causes, starting with the latest stage.
    /// A delay hidden behind a longer one costs nothing and is not counted.
    fn explain(&self, op: &Op, last: &Timing, entered: [u64; 4]) -> [u64; 5] {
        let [in_order, execute, _, write_back] = entered;
        let mut gap = write_back - last.write_back - 1;
        let mut lost = [0; 5];
        for (cause, at_most) in [
            (Cause::Memory, u64::from(op.memory) - 1),
            (Cause::Execute, u64::from(op.execute) - 1),
            (Cause::Data, execute - in_order),
            (Cause::Fetch, u64::from(op.fetch) - 1),
            (Cause::Control, u64::MAX),
        ] {
            let part = gap.min(at_most);
            lost[cause as usize] = part;
            gap -= part;
        }
        lost
    }
}
