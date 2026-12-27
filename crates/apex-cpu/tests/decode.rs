use apex_cpu::{decode, disassemble, Instr, Reg};

/// Decoding and printing must reproduce the text an independent assembler
/// started from, for every instruction and for extreme immediates.
#[test]
fn matches_the_llvm_assembler() {
    let table = include_str!("data/encodings.txt");
    let mut checked = 0;
    for line in table.lines().filter(|l| !l.starts_with('#')) {
        let (word, text) = line.split_once("  ").unwrap();
        let word = u32::from_str_radix(word, 16).unwrap();
        let instr = decode(word).unwrap_or_else(|| panic!("{text} was rejected"));
        assert_eq!(disassemble(instr, 0x8000_0000), text, "word {word:08x}");
        checked += 1;
    }
    assert_eq!(checked, 69);
}

/// Words whose two lowest bits are not 11 are 16-bit instructions, and those
/// ending in 11111 are longer than 32 bits. We support neither.
#[test]
fn rejects_other_instruction_lengths() {
    for high in 0..1 << 16 {
        let word = high * 0x1_0001; // spread the pattern over all 32 bits
        for low in [0b00, 0b01, 0b10] {
            assert_eq!(decode(word & !0b11 | low), None);
        }
        assert_eq!(decode(word | 0b11111), None);
    }
}

#[test]
fn rejects_words_that_are_almost_instructions() {
    for (word, why) in [
        (0x0000_0000, "all zeros, so running into empty memory is caught"),
        (0xffff_ffff, "all ones"),
        (0x0200_1013, "slli by 32 exists only on 64-bit processors"),
        (0x4000_1033, "sll has no alternate form"),
        (0x0000_3003, "ld is a 64-bit load"),
        (0x0000_3023, "sd is a 64-bit store"),
        (0x0000_2063, "unused branch condition"),
        (0x0000_1067, "jalr with a non-zero function code"),
        (0x0000_00f3, "ecall with a destination register"),
        (0x1020_0073, "sret needs supervisor mode"),
        (0x0000_202f, "atomic instructions are not implemented"),
    ] {
        assert_eq!(decode(word), None, "{word:08x}: {why}");
    }
}

/// The specification tells hardware to ignore the reserved parts of a fence.
#[test]
fn fences_ignore_reserved_fields() {
    assert_eq!(decode(0x0ff0_000f), Some(Instr::Fence));
    assert_eq!(decode(0xffff_8f8f), Some(Instr::Fence));
    assert_eq!(decode(0xffff_9f8f), Some(Instr::FenceI));
}

#[test]
fn there_are_exactly_32_registers() {
    assert_eq!(Reg::new(31).map(Reg::index), Some(31));
    assert_eq!(Reg::new(32), None);
}
