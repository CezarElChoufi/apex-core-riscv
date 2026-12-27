//! What each group of instructions computes, with emphasis on edge cases.

mod common;
use apex_cpu::Width;
use common::*;

const MIN: u32 = 0x8000_0000;
const MAX: u32 = 0x7fff_ffff;
const NEG1: u32 = 0xffff_ffff;

/// Run `x3 = x1 op x2` and return x3.
fn op(f7: u32, f3: u32, a: u32, b: u32) -> u32 {
    let mut rig = Rig::new(&[r(f7, 2, 1, f3, 3, 0x33)]).with(&[(1, a), (2, b)]);
    rig.steps(1).reg(3)
}

/// Run `x3 = x1 op imm` and return x3.
fn op_imm(f3: u32, a: u32, imm: i32) -> u32 {
    Rig::new(&[i(imm, 1, f3, 3, 0x13)]).with(&[(1, a)]).steps(1).reg(3)
}

#[test]
fn five_plus_seven() {
    let mut rig = Rig::new(&[addi(1, 0, 5), addi(2, 0, 7), r(0, 2, 1, 0, 3, 0x33)]);
    rig.steps(3);
    assert_eq!((rig.reg(1), rig.reg(2), rig.reg(3)), (5, 7, 12));
    assert_eq!(rig.cpu.pc(), BASE + 12);
}

#[test]
fn x0_is_always_zero() {
    let mut rig = Rig::new(&[addi(0, 0, 5), jal(4, 0), addi(1, 0, 1)]);
    let step = rig.step();
    assert_eq!(step.write, None, "a discarded write is not reported as a change");
    rig.steps(2);
    assert_eq!((rig.reg(0), rig.reg(1)), (0, 1));
}

#[test]
fn arithmetic_wraps_around() {
    assert_eq!(op(0x00, 0, MAX, 1), MIN);
    assert_eq!(op(0x00, 0, NEG1, 1), 0);
    assert_eq!(op(0x20, 0, 0, 1), NEG1);
    assert_eq!(op(0x20, 0, MIN, 1), MAX);
    assert_eq!(op_imm(0, 0, -2048), 0xffff_f800);
}

#[test]
fn comparisons_respect_signedness() {
    assert_eq!(op(0, 2, NEG1, 0), 1, "-1 < 0 when signed");
    assert_eq!(op(0, 3, NEG1, 0), 0, "but the same bits are the largest unsigned number");
    assert_eq!(op(0, 2, MIN, MAX), 1);
    assert_eq!(op(0, 3, MIN, MAX), 0);
    // SLTIU sign-extends its constant and only then compares unsigned.
    assert_eq!(op_imm(3, 5, -1), 1);
    assert_eq!(op_imm(2, 5, -1), 0);
}

#[test]
fn shifts() {
    assert_eq!(op(0x00, 1, 1, 31), MIN);
    assert_eq!(op(0x00, 5, MIN, 31), 1);
    assert_eq!(op(0x20, 5, MIN, 31), NEG1, "arithmetic shift copies the sign");
    assert_eq!(op(0x20, 5, MAX, 30), 1);
    // Only the low five bits of the amount count.
    assert_eq!(op(0x00, 1, 1, 32), 1);
    assert_eq!(op(0x00, 5, MIN, 33), 0x4000_0000);
}

#[test]
fn upper_immediates() {
    let mut rig = Rig::new(&[0xabcd_e0b7, 0xffff_f117]); // lui x1; auipc x2
    rig.steps(2);
    assert_eq!(rig.reg(1), 0xabcd_e000);
    assert_eq!(rig.reg(2), (BASE + 4).wrapping_sub(0x1000));
}

#[test]
fn multiplication_high_halves() {
    let mul = |f3, a, b| op(1, f3, a, b);
    assert_eq!(mul(0, NEG1, NEG1), 1);
    assert_eq!(mul(1, NEG1, NEG1), 0, "-1 * -1 = 1");
    assert_eq!(mul(3, NEG1, NEG1), 0xffff_fffe, "largest unsigned square");
    assert_eq!(mul(2, NEG1, NEG1), NEG1, "-1 times the largest unsigned number");
    assert_eq!(mul(2, 1, NEG1), 0, "mulhsu is not symmetric");
    assert_eq!(mul(1, MIN, MIN), 0x4000_0000);
    assert_eq!(mul(2, MIN, NEG1), MIN);
}

#[test]
fn division_never_traps() {
    let (div, divu, rem, remu) = (4, 5, 6, 7);
    for a in [0, 1, NEG1, MIN, 12345] {
        assert_eq!(op(1, div, a, 0), NEG1);
        assert_eq!(op(1, divu, a, 0), NEG1);
        assert_eq!(op(1, rem, a, 0), a);
        assert_eq!(op(1, remu, a, 0), a);
    }
    assert_eq!(op(1, div, MIN, NEG1), MIN, "the one overflowing quotient");
    assert_eq!(op(1, rem, MIN, NEG1), 0);
    // Quotients round towards zero, and remainders take the dividend's sign.
    let neg = |n: i32| n as u32;
    assert_eq!(op(1, div, neg(-7), 2), neg(-3));
    assert_eq!(op(1, rem, neg(-7), 2), neg(-1));
    assert_eq!(op(1, rem, 7, neg(-2)), 1);
    assert_eq!(op(1, divu, neg(-7), 2), 0x7fff_fffc);
}

#[test]
fn memory_is_little_endian_and_loads_extend() {
    let data = 0x3000;
    let mut rig = Rig::new(&[
        s(0, 2, 1, 2),       // sw  x2, 0(x1)
        i(0, 1, 0, 3, 0x03), // lb  x3, 0(x1)
        i(0, 1, 4, 4, 0x03), // lbu x4, 0(x1)
        i(2, 1, 1, 5, 0x03), // lh  x5, 2(x1)
        i(2, 1, 5, 6, 0x03), // lhu x6, 2(x1)
        i(3, 1, 4, 7, 0x03), // lbu x7, 3(x1)
    ])
    .with(&[(1, data), (2, 0x8765_43f1)]);
    rig.steps(6);
    assert_eq!(rig.reg(3), 0xffff_fff1);
    assert_eq!(rig.reg(4), 0x0000_00f1, "the lowest byte is at the lowest address");
    assert_eq!(rig.reg(5), 0xffff_8765);
    assert_eq!(rig.reg(6), 0x0000_8765);
    assert_eq!(rig.reg(7), 0x0000_0087);
}

#[test]
fn narrow_stores_leave_neighbours_alone() {
    let mut rig = Rig::new(&[
        s(0, 2, 1, 2),       // sw x2, 0(x1)
        s(1, 3, 1, 0),       // sb x3, 1(x1)
        s(6, 3, 1, 1),       // sh x3, 6(x1)
        i(0, 1, 2, 4, 0x03), // lw x4, 0(x1)
        i(4, 1, 2, 5, 0x03), // lw x5, 4(x1)
    ])
    .with(&[(1, 0x3000), (2, 0x1111_1111), (3, 0xaabb_ccdd)]);
    let store = rig.steps(1).step().mem.unwrap();
    assert_eq!((store.addr, store.width, store.is_store), (0x3001, Width::Byte, true));
    rig.steps(3);
    assert_eq!(rig.reg(4), 0x1111_dd11);
    assert_eq!(rig.reg(5), 0xccdd_0000);
}

#[test]
fn branches_compare_and_jump_relative_to_themselves() {
    // (function code, a, b, taken)
    for (f3, a, b_, taken) in [
        (0, 1, 1, true),
        (0, 1, 2, false),
        (1, 1, 2, true),
        (1, 1, 1, false),
        (4, NEG1, 0, true),
        (4, 0, 0, false),
        (5, 0, 0, true),
        (5, NEG1, 0, false),
        (6, 0, NEG1, true),
        (6, NEG1, 0, false),
        (7, NEG1, 0, true),
        (7, 0, NEG1, false),
    ] {
        let mut rig = Rig::new(&[jal(8, 0), 0, b(-4, 2, 1, f3)]).with(&[(1, a), (2, b_)]);
        rig.steps(2);
        let expected = if taken { BASE + 4 } else { BASE + 12 };
        assert_eq!(rig.cpu.pc(), expected, "function code {f3} with {a:#x}, {b_:#x}");
    }
}

#[test]
fn jumps_save_the_return_address() {
    let mut rig = Rig::new(&[jal(8, 1), 0, i(-3, 5, 0, 5, 0x67)]).with(&[(5, BASE + 0x104)]);
    rig.steps(1);
    assert_eq!((rig.cpu.pc(), rig.reg(1)), (BASE + 8, BASE + 4));
    // jalr x5, -3(x5): the target uses the old x5, and its lowest bit is dropped.
    rig.steps(1);
    assert_eq!((rig.cpu.pc(), rig.reg(5)), (BASE + 0x100, BASE + 12));
}

#[test]
fn a_loop_adds_one_to_ten() {
    let mut rig = Rig::new(&[
        addi(1, 0, 10),
        r(0, 1, 2, 0, 2, 0x33), // add  x2, x2, x1
        addi(1, 1, -1),
        b(-8, 0, 1, 1), // bne  x1, x0, back to the add
    ]);
    rig.steps(1 + 3 * 10);
    assert_eq!(rig.reg(2), 55);
    assert_eq!(rig.cpu.pc(), BASE + 16);
}
