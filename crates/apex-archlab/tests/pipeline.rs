//! The pipeline model against hand calculation and against a second,
//! independently written model.

use apex_archlab::{Cause, Op, Pipeline, Redirect, Timing};
use apex_cpu::Reg;

fn r(n: u32) -> Reg {
    Reg::new(n).unwrap()
}

/// `rd = a op b`, one cycle in every stage.
fn alu(rd: u32, a: u32, b: u32) -> Op {
    Op {
        sources: [r(a), r(b)],
        dest: r(rd),
        is_load: false,
        fetch: 1,
        execute: 1,
        memory: 1,
        redirect: Redirect::None,
    }
}

fn load(rd: u32, base: u32) -> Op {
    Op { is_load: true, ..alu(rd, base, 0) }
}

/// Total cycles and lost cycles by cause.
fn run(forwarding: bool, ops: &[Op]) -> (u64, [u64; 5]) {
    let mut p = Pipeline::new(forwarding);
    for op in ops {
        p.push(op);
    }
    (p.cycles(), p.lost())
}

fn only(cause: Cause, cycles: u64) -> [u64; 5] {
    let mut lost = [0; 5];
    lost[cause as usize] = cycles;
    lost
}

#[test]
fn independent_instructions_finish_one_per_cycle() {
    let ops: Vec<Op> = (1..=10).map(|n| alu(n, 0, 0)).collect();
    assert_eq!(run(true, &ops), (14, [0; 5]), "ten instructions and four cycles to fill up");
    assert_eq!(run(true, &[]), (0, [0; 5]));
}

/// The standard textbook cases: distance between producer and consumer, and
/// the stalls each one causes.
#[test]
fn data_hazards() {
    let filler = alu(9, 0, 0);
    let user = alu(4, 3, 5);
    for (what, producer, gap, with_forwarding, without) in [
        ("result used at once", alu(3, 1, 2), 0, 0, 2),
        ("one instruction between", alu(3, 1, 2), 1, 0, 1),
        ("two instructions between", alu(3, 1, 2), 2, 0, 0),
        ("loaded value used at once", load(3, 1), 0, 1, 2),
        ("load, one instruction between", load(3, 1), 1, 0, 1),
    ] {
        let mut ops = vec![producer];
        ops.extend(vec![filler; gap]);
        ops.push(user);
        let ideal = ops.len() as u64 + 4;
        for (forwarding, stalls) in [(true, with_forwarding), (false, without)] {
            let expected = (ideal + stalls, only(Cause::Data, stalls));
            assert_eq!(run(forwarding, &ops), expected, "{what}, forwarding {forwarding}");
        }
    }
}

#[test]
fn x0_never_causes_a_hazard() {
    assert_eq!(run(false, &[alu(0, 1, 2), alu(3, 0, 0)]), (6, [0; 5]));
}

#[test]
fn redirects_cost_what_the_diagram_says() {
    for (redirect, cost) in
        [(Redirect::None, 0), (Redirect::Decode, 1), (Redirect::Execute, 2), (Redirect::Memory, 3)]
    {
        let ops = [Op { redirect, ..alu(0, 1, 2) }, alu(3, 0, 0)];
        assert_eq!(run(true, &ops), (6 + cost, only(Cause::Control, cost)));
    }
}

#[test]
fn slow_stages_hold_up_everything_behind_them() {
    let slow = Op { execute: 20, ..alu(3, 1, 2) };
    assert_eq!(run(true, &[slow, alu(4, 0, 0)]), (6 + 19, only(Cause::Execute, 19)));
    let miss = Op { memory: 21, ..load(3, 1) };
    assert_eq!(run(true, &[miss, alu(4, 0, 0)]), (6 + 20, only(Cause::Memory, 20)));
    let fetch = Op { fetch: 21, ..alu(3, 1, 2) };
    assert_eq!(run(true, &[alu(4, 0, 0), fetch]), (6 + 20, only(Cause::Fetch, 20)));
}

/// While a load waits 20 cycles for memory, the next instruction can wait for
/// its own fetch at no extra cost, up to the time the load needs.
#[test]
fn overlapping_delays_are_counted_once() {
    let ops = [Op { memory: 21, ..load(3, 1) }, Op { fetch: 11, ..alu(4, 0, 0) }];
    let (cycles, lost) = run(true, &ops);
    assert_eq!(cycles, 6 + 20);
    assert_eq!(lost, only(Cause::Memory, 20));
}

#[test]
fn an_interrupt_empties_the_pipeline() {
    let mut p = Pipeline::new(true);
    p.push(&alu(1, 0, 0));
    p.interrupt();
    p.push(&alu(2, 0, 0));
    assert_eq!((p.cycles(), p.lost()), (6 + 3, only(Cause::Control, 3)));
}

// ---- A second model ------------------------------------------------------

/// Simulates every clock cycle and tracks which instruction sits in which
/// stage. Slow and simple, and shares no logic with the real model: hazards
/// are found by looking at the stages, not by calculating times.
fn clock_by_clock(forwarding: bool, ops: &[Op]) -> Vec<Timing> {
    #[derive(Clone, Copy)]
    struct Slot {
        n: usize,
        left: u32, // cycles of work still to do in this stage
    }
    let mut timing = vec![Timing::default(); ops.len()];
    let [mut fetch, mut decode, mut execute, mut memory, mut write_back] = [None::<Slot>; 5];
    let mut next = 0;
    let mut waiting_for: Option<(usize, Redirect)> = None;
    let mut cycle = 0;

    while next < ops.len()
        || [fetch, decode, execute, memory, write_back].iter().any(Option::is_some)
    {
        cycle += 1;
        assert!(cycle < 1_000_000, "the pipeline is stuck");

        // Does the redirect allow fetching in this cycle? Decided from where
        // the instruction was at the end of the previous cycle.
        if let Some((n, redirect)) = waiting_for {
            let finished = |slot: Option<Slot>| slot.is_some_and(|s| s.n == n && s.left == 0);
            let in_later = |slots: &[Option<Slot>]| slots.iter().flatten().any(|s| s.n == n);
            let gone = !in_later(&[fetch, decode, execute, memory, write_back]);
            let resolved = match redirect {
                Redirect::None => true,
                Redirect::Decode => finished(decode) || in_later(&[execute, memory, write_back]),
                Redirect::Execute => finished(execute) || in_later(&[memory, write_back]),
                Redirect::Memory => finished(memory) || in_later(&[write_back]),
            };
            if resolved || gone {
                waiting_for = None;
            }
        }

        // Move instructions forward, last stage first.
        write_back = None;
        if let Some(s) = memory.filter(|s| s.left == 0) {
            write_back = Some(Slot { n: s.n, left: 1 });
            timing[s.n].write_back = cycle;
            memory = None;
        }
        if let (Some(s), None) = (execute.filter(|s| s.left == 0), memory) {
            memory = Some(Slot { n: s.n, left: ops[s.n].memory });
            timing[s.n].memory = cycle;
            execute = None;
        }
        if let (Some(s), None) = (decode.filter(|s| s.left == 0), execute) {
            let writes = |slot: Option<Slot>| {
                slot.is_some_and(|p| {
                    ops[p.n].dest != Reg::ZERO && ops[s.n].sources.contains(&ops[p.n].dest)
                })
            };
            // The youngest older instruction decides, but an older one with
            // the same destination is always further along, so checking all
            // of them gives the same answer.
            let blocked = if forwarding {
                writes(memory) && ops[memory.unwrap().n].is_load
            } else {
                writes(memory) || writes(write_back)
            };
            if !blocked {
                execute = Some(Slot { n: s.n, left: ops[s.n].execute });
                timing[s.n].execute = cycle;
                decode = None;
            }
        }
        if let (Some(s), None) = (fetch.filter(|s| s.left == 0), decode) {
            decode = Some(Slot { n: s.n, left: 1 });
            timing[s.n].decode = cycle;
            fetch = None;
        }
        if fetch.is_none() && next < ops.len() && waiting_for.is_none() {
            fetch = Some(Slot { n: next, left: ops[next].fetch });
            timing[next].fetch = cycle;
            if ops[next].redirect != Redirect::None {
                waiting_for = Some((next, ops[next].redirect));
            }
            next += 1;
        }

        for slot in [&mut fetch, &mut decode, &mut execute, &mut memory].into_iter().flatten() {
            slot.left = slot.left.saturating_sub(1);
        }
    }
    timing
}

/// A repeatable stream of numbers.
struct Random(u64);

impl Random {
    fn below(&mut self, limit: u64) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0 % limit
    }

    fn one_in(&mut self, n: u64) -> bool {
        self.below(n) == 0
    }

    /// Few registers, so that dependencies are common.
    fn op(&mut self) -> Op {
        let memory_op = self.one_in(3);
        let mut op = alu(self.below(5) as u32, self.below(5) as u32, self.below(5) as u32);
        op.is_load = memory_op && self.one_in(2);
        op.fetch = if self.one_in(8) { 1 + self.below(12) as u32 } else { 1 };
        op.execute = if self.one_in(8) { 1 + self.below(12) as u32 } else { 1 };
        op.memory = if memory_op && self.one_in(3) { 1 + self.below(12) as u32 } else { 1 };
        op.redirect = match self.below(16) {
            0 => Redirect::Decode,
            1 | 2 => Redirect::Execute,
            3 => Redirect::Memory,
            _ => Redirect::None,
        };
        op
    }
}

#[test]
fn both_models_agree_on_every_stage_of_every_instruction() {
    let mut random = Random(0x9e37_79b9_7f4a_7c15);
    for round in 0..2000 {
        let ops: Vec<Op> = (0..100).map(|_| random.op()).collect();
        for forwarding in [true, false] {
            let mut p = Pipeline::new(forwarding);
            let reference = clock_by_clock(forwarding, &ops);
            for (n, op) in ops.iter().enumerate() {
                let ours = Timing { lost: [0; 5], ..p.push(op) };
                assert_eq!(ours, reference[n], "round {round}, instruction {n}: {op:?}");
            }
        }
    }
}

/// Every cycle is accounted for, and no cause is blamed for something that is
/// not in the program.
#[test]
fn the_causes_add_up() {
    let mut random = Random(42);
    for round in 0..2000 {
        let mut ops: Vec<Op> = (0..100).map(|_| random.op()).collect();
        let absent = Cause::ALL[round % 5];
        for op in &mut ops {
            match absent {
                Cause::Data => op.sources = [Reg::ZERO; 2],
                Cause::Control => op.redirect = Redirect::None,
                Cause::Fetch => op.fetch = 1,
                Cause::Memory => op.memory = 1,
                Cause::Execute => op.execute = 1,
            }
        }
        let (cycles, lost) = run(round % 2 == 0, &ops);
        assert_eq!(cycles, 100 + 4 + lost.iter().sum::<u64>());
        assert_eq!(lost[absent as usize], 0, "{absent:?} was blamed without reason");
    }
}
