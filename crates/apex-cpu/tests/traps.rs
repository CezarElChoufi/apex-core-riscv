//! Exceptions, control registers and counters.

mod common;
use apex_cpu::{Exception, Trap};
use common::*;

const MSTATUS: u16 = 0x300;
const MISA: u16 = 0x301;
const MIE: u16 = 0x304;
const MTVEC: u16 = 0x305;
const MSCRATCH: u16 = 0x340;
const MEPC: u16 = 0x341;
const MCAUSE: u16 = 0x342;
const MTVAL: u16 = 0x343;
const MCYCLE: u16 = 0xb00;
const MINSTRET: u16 = 0xb02;
const MINSTRETH: u16 = 0xb82;
const MHARTID: u16 = 0xf14;

const ECALL: u32 = 0x0000_0073;
const EBREAK: u32 = 0x0010_0073;
const MRET: u32 = 0x3020_0073;

/// Execute `word` with a handler installed. Checks everything an exception
/// must do, and that the instruction itself changed nothing.
fn expect_trap(word: u32, regs: &[(u32, u32)], cause: Exception, value: u32) {
    let mut rig = Rig::new(&[csrrw(0, MTVEC, 31), word]).with(&[(31, HANDLER)]).with(regs);
    rig.steps(1);
    let regs_before = *rig.cpu.regs();
    let mem_before = rig.mem.0.clone();

    let step = rig.step();
    assert_eq!(step.trap, Some(Trap { cause, value }), "word {word:08x}");
    assert_eq!((step.write, step.mem), (None, None));
    assert_eq!(step.next_pc, HANDLER);
    assert_eq!(rig.cpu.pc(), HANDLER);
    assert_eq!(rig.csr(MEPC), BASE + 4);
    assert_eq!(rig.csr(MCAUSE), cause as u32);
    assert_eq!(rig.csr(MTVAL), value);
    assert_eq!(*rig.cpu.regs(), regs_before);
    assert!(rig.mem.0 == mem_before);
}

#[test]
fn every_exception_is_reported_precisely() {
    use Exception::*;
    expect_trap(ECALL, &[], EnvironmentCall, 0);
    expect_trap(EBREAK, &[], Breakpoint, 0);
    expect_trap(0xffff_ffff, &[], IllegalInstruction, 0xffff_ffff);
    // The return address must not be written when the jump itself faults.
    expect_trap(jal(6, 1), &[], InstructionMisaligned, BASE + 10);
    expect_trap(i(2, 5, 0, 5, 0x67), &[(5, 0x3000)], InstructionMisaligned, 0x3002);
    expect_trap(b(6, 0, 0, 0), &[], InstructionMisaligned, BASE + 10);
    expect_trap(i(1, 1, 2, 2, 0x03), &[(1, 0x3000)], LoadMisaligned, 0x3001);
    expect_trap(i(1, 1, 1, 2, 0x03), &[(1, 0x3000)], LoadMisaligned, 0x3001);
    expect_trap(s(2, 2, 1, 2), &[(1, 0x3000)], StoreMisaligned, 0x3002);
    expect_trap(i(0, 0, 2, 2, 0x03), &[], LoadAccessFault, 0);
    expect_trap(s(-4, 2, 0, 2), &[], StoreAccessFault, 0xffff_fffc);
}

#[test]
fn a_branch_not_taken_cannot_fault() {
    let mut rig = Rig::new(&[b(6, 0, 0, 1)]); // bne x0, x0, misaligned
    rig.steps(1);
    assert_eq!(rig.cpu.pc(), BASE + 4);
}

#[test]
fn a_failed_fetch_faults_at_the_target() {
    let mut rig = Rig::new(&[i(0, 1, 0, 0, 0x67)]).with(&[(1, 0x9000_0000)]);
    rig.steps(1); // the jump succeeds; fetching from its target does not
    let step = rig.step();
    assert_eq!(step.word, None);
    let trap = Trap { cause: Exception::InstructionAccessFault, value: 0x9000_0000 };
    assert_eq!(step.trap, Some(trap));
    assert_eq!(rig.csr(MEPC), 0x9000_0000);
}

#[test]
fn a_handler_can_skip_the_faulting_instruction_and_return() {
    let mut rig = Rig::new(&[csrrw(0, MTVEC, 31), ECALL, addi(1, 0, 42)]).with(&[(31, HANDLER)]);
    let handler = [csrrs(5, MEPC, 0), addi(5, 5, 4), csrrw(0, MEPC, 5), MRET];
    for (n, word) in handler.iter().enumerate() {
        let at = (HANDLER - BASE) as usize + 4 * n;
        rig.mem.0[at..at + 4].copy_from_slice(&word.to_le_bytes());
    }
    rig.steps(1);
    assert!(rig.step().trap.is_some());
    rig.steps(5);
    assert_eq!(rig.reg(1), 42);
    assert_eq!(rig.cpu.pc(), BASE + 12);
}

#[test]
fn traps_save_and_restore_the_interrupt_enable() {
    const MIE_BIT: u32 = 1 << 3;
    const MPIE_BIT: u32 = 1 << 7;
    const MPP: u32 = 3 << 11; // always machine mode
    for enabled in [0, MIE_BIT] {
        let mut rig = Rig::new(&[csrrw(0, MSTATUS, 1), csrrw(0, MTVEC, 31), ECALL])
            .with(&[(1, enabled), (31, HANDLER)]);
        let at = (HANDLER - BASE) as usize;
        rig.mem.0[at..at + 4].copy_from_slice(&MRET.to_le_bytes());
        rig.steps(2);
        rig.step();
        let saved = if enabled != 0 { MPIE_BIT } else { 0 };
        assert_eq!(rig.csr(MSTATUS), MPP | saved, "interrupts are off inside the handler");
        rig.steps(1);
        assert_eq!(rig.csr(MSTATUS), MPP | MPIE_BIT | enabled);
    }
}

#[test]
fn csr_instructions_return_the_old_value() {
    let imm = |f3: u32, rd, n| i(i32::from(MSCRATCH), n, f3, rd, 0x73);
    let mut rig = Rig::new(&[
        csrrw(1, MSCRATCH, 10),
        csrrs(2, MSCRATCH, 11),
        i(i32::from(MSCRATCH), 12, 3, 3, 0x73), // csrrc x3, mscratch, x12
        imm(5, 4, 31),                          // csrrwi
        imm(7, 5, 1),                           // csrrci
        imm(6, 6, 1),                           // csrrsi
        csrrw(10, MSCRATCH, 10),                // swap in one instruction
    ])
    .with(&[(10, 0xf0f0), (11, 0x0f00), (12, 0x00f0)]);
    rig.steps(7);
    let seen: Vec<u32> = (1..=6).map(|n| rig.reg(n)).collect();
    assert_eq!(seen, [0, 0xf0f0, 0xfff0, 0xff00, 31, 30]);
    assert_eq!((rig.reg(10), rig.csr(MSCRATCH)), (31, 0xf0f0));
}

#[test]
fn read_only_and_missing_csrs_trap() {
    let illegal = |word| expect_trap(word, &[], Exception::IllegalInstruction, word);
    illegal(csrrw(1, MHARTID, 0));
    illegal(csrrs(1, MHARTID, 2)); // x2 holds zero, but it still counts as a write
    illegal(csrrs(1, 0x180, 0)); // satp belongs to supervisor mode
    Rig::new(&[csrrs(1, MHARTID, 0)]).steps(1); // reading is fine
}

#[test]
fn csr_fields_only_hold_legal_values() {
    let write_ones = |csr| {
        let mut rig = Rig::new(&[csrrw(0, csr, 1)]).with(&[(1, u32::MAX)]);
        rig.steps(1).csr(csr)
    };
    assert_eq!(write_ones(MISA), 0x4000_1100, "RV32 with I and M, and cannot be changed");
    assert_eq!(write_ones(MSTATUS), 0x1888);
    assert_eq!(write_ones(MIE), 0x888);
    assert_eq!(write_ones(MEPC), 0xffff_fffc);
    assert_eq!(write_ones(MTVEC), 0, "a reserved mode leaves the register as it was");
}

/// Vectored mode spreads out interrupts; exceptions still go to the base.
#[test]
fn exceptions_ignore_vectored_mode() {
    let mut rig = Rig::new(&[csrrw(0, MTVEC, 1), ECALL]).with(&[(1, HANDLER | 1)]);
    rig.steps(1);
    assert_eq!(rig.step().next_pc, HANDLER);
}

#[test]
fn counters() {
    let mut rig = Rig::new(&[csrrw(0, MTVEC, 31), addi(0, 0, 0), ECALL]).with(&[(31, HANDLER)]);
    rig.steps(2);
    rig.step();
    assert_eq!(rig.csr(MCYCLE), 3);
    assert_eq!(rig.csr(MINSTRET), 2, "an instruction that traps does not retire");
}

#[test]
fn a_written_counter_does_not_also_increment() {
    let mut rig = Rig::new(&[
        csrrw(0, MINSTRET, 1),
        csrrw(0, MINSTRETH, 2),
        csrrs(3, MINSTRET, 0),
        csrrs(4, MINSTRET, 0),
        csrrs(5, MINSTRETH, 0),
    ])
    .with(&[(1, u32::MAX), (2, 7)]);
    rig.steps(5);
    assert_eq!(rig.reg(3), u32::MAX);
    assert_eq!((rig.reg(4), rig.reg(5)), (0, 8), "the low half carries into the high half");
}
