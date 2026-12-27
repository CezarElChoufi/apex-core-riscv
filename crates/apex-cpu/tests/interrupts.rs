//! Interrupts: when they are taken, in which order, and what they save.

mod common;
use apex_cpu::Interrupt;
use common::*;

const NOP: u32 = 0x0000_0013;
const ON: u32 = 1 << 3; // mstatus.MIE
const SOFTWARE: u32 = 1 << 3;
const TIMER: u32 = 1 << 7;

/// A processor that has executed its setup: `mstatus`, `mie` and `mtvec` hold
/// the given values and the next instructions are NOPs.
fn ready(mstatus: u32, mie: u32, mtvec: u32) -> Rig {
    let mut rig =
        Rig::new(&[csrrw(0, MTVEC, 3), csrrw(0, MIE, 2), csrrw(0, MSTATUS, 1), NOP, NOP, NOP])
            .with(&[(1, mstatus), (2, mie), (3, mtvec)]);
    rig.steps(3);
    rig
}

#[test]
fn an_interrupt_is_taken_between_two_instructions() {
    let mut rig = ready(ON, TIMER, HANDLER);
    rig.steps(1);
    let regs = *rig.cpu.regs();
    let (cycles, retired) = (rig.csr(MCYCLE), rig.csr(MINSTRET));
    rig.cpu.set_interrupt_lines(false, true);

    let step = rig.step();
    assert_eq!(step.interrupt, Some(Interrupt::Timer));
    assert_eq!((step.word, step.instr, step.trap), (None, None, None));
    assert_eq!(rig.cpu.pc(), HANDLER);
    assert_eq!(rig.csr(MEPC), BASE + 16, "the instruction that has not run yet");
    assert_eq!(rig.csr(MCAUSE), 0x8000_0007);
    assert_eq!(rig.csr(MTVAL), 0);
    assert_eq!(*rig.cpu.regs(), regs);
    assert_eq!((rig.csr(MCYCLE), rig.csr(MINSTRET)), (cycles + 1, retired));
}

#[test]
fn an_interrupt_needs_both_enables() {
    for (mstatus, mie, taken) in
        [(0, 0, false), (ON, 0, false), (0, TIMER, false), (ON, SOFTWARE, false), (ON, TIMER, true)]
    {
        let mut rig = ready(mstatus, mie, HANDLER);
        rig.cpu.set_interrupt_lines(false, true);
        assert_eq!(rig.step().interrupt.is_some(), taken, "mstatus {mstatus:#x}, mie {mie:#x}");
    }
}

#[test]
fn software_goes_before_timer() {
    let mut rig = ready(ON, SOFTWARE | TIMER, HANDLER);
    rig.cpu.set_interrupt_lines(true, true);
    assert_eq!(rig.csr(MIP), SOFTWARE | TIMER);
    assert_eq!(rig.step().interrupt, Some(Interrupt::Software));
    assert_eq!(rig.csr(MCAUSE), 0x8000_0003);
}

#[test]
fn vectored_mode_gives_each_interrupt_its_own_entry() {
    for (software, timer, entry) in [(true, false, 12), (false, true, 28)] {
        let mut rig = ready(ON, SOFTWARE | TIMER, HANDLER | 1);
        rig.cpu.set_interrupt_lines(software, timer);
        assert_eq!(rig.step().next_pc, HANDLER + entry);
    }
}

/// The line stays on until the guest deals with the device, so the handler
/// must not be interrupted by the very thing it is handling.
#[test]
fn a_handler_is_not_interrupted_until_it_returns() {
    let mut rig = ready(ON, TIMER, HANDLER);
    let at = (HANDLER - BASE) as usize;
    rig.mem.0[at..at + 4].copy_from_slice(&NOP.to_le_bytes());
    rig.mem.0[at + 4..at + 8].copy_from_slice(&MRET.to_le_bytes());
    rig.cpu.set_interrupt_lines(false, true);

    assert!(rig.step().interrupt.is_some());
    assert!(rig.step().instr.is_some());
    assert!(rig.step().instr.is_some()); // MRET switches interrupts back on
    assert_eq!(rig.cpu.pc(), BASE + 12);
    assert!(rig.step().interrupt.is_some(), "nothing was dealt with, so it fires again");
    assert_eq!(rig.csr(MEPC), BASE + 12, "no instruction was lost or repeated");
}

#[test]
fn software_cannot_clear_a_pending_interrupt_in_mip() {
    let mut rig = Rig::new(&[csrrw(0, MIP, 0), csrrs(5, MIP, 0)]);
    rig.cpu.set_interrupt_lines(false, true);
    rig.steps(2);
    assert_eq!(rig.reg(5), TIMER);
}
