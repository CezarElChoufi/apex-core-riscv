//! Loading and running whole programs, and surviving broken ones.

use apex_cpu::Exception;
use apex_machine::{Image, Limits, LoadError, Machine, Stop, EXIT_BASE, RAM_BASE};

const RAM: usize = 64 << 10;

fn raw(words: &[u32]) -> Image {
    Image::from_raw(words.iter().flat_map(|w| w.to_le_bytes()).collect())
}

fn machine(words: &[u32]) -> Machine {
    Machine::new(raw(words), RAM).unwrap()
}

/// `lui x1, exit device; li x2, code; sw x2, 0(x1)`
fn exit_with(value: u32) -> [u32; 4] {
    let low = value << 20;
    let high = value.wrapping_add(0x800) & 0xffff_f000;
    [EXIT_BASE | 0x0b7, high | 0x137, low | 0x0001_0113, 0x0020_a023]
}

/// A tiny ELF file: one loadable segment holding `code`, then `bss` zero bytes.
fn elf(code: &[u8], bss: u32) -> Vec<u8> {
    let mut f = Vec::new();
    f.extend(b"\x7fELF\x01\x01\x01");
    f.extend([0; 9]);
    f.extend(2u16.to_le_bytes()); // executable
    f.extend(243u16.to_le_bytes()); // RISC-V
    let size = code.len() as u32;
    // version, entry, program headers at 52, no section headers, flags
    for w in [1, RAM_BASE, 52, 0, 0] {
        f.extend(w.to_le_bytes());
    }
    for h in [52u16, 32, 1, 40, 0, 0] {
        f.extend(h.to_le_bytes());
    }
    // PT_LOAD, file offset, virtual and physical address, sizes, flags, align
    for w in [1, 84, RAM_BASE, RAM_BASE, size, size + bss, 7, 4] {
        f.extend(w.to_le_bytes());
    }
    f.extend(code);
    f
}

#[test]
fn the_exit_device_ends_the_run() {
    assert_eq!(machine(&exit_with(0x5555)).run(Limits::steps(100), |_, _| {}), Stop::Exited(0));
    assert_eq!(
        machine(&exit_with(7 << 16 | 0x3333)).run(Limits::steps(100), |_, _| {}),
        Stop::Exited(7)
    );
}

#[test]
fn an_endless_loop_uses_up_its_budget() {
    let mut m = machine(&[0x0000_006f]); // jal x0, 0
    let mut executed = 0;
    assert_eq!(m.run(Limits::steps(1000), |_, _| executed += 1), Stop::Budget);
    assert_eq!(executed, 1000);
}

#[test]
fn a_fault_without_a_handler_stops_with_the_original_cause() {
    let mut m = machine(&[0x0000_0013, 0x0000_0000]); // nop, then not an instruction
    let Stop::NoTrapHandler { pc, trap } = m.run(Limits::steps(100), |_, _| {}) else { panic!() };
    assert_eq!((pc, trap.cause), (RAM_BASE + 4, Exception::IllegalInstruction));
    assert_eq!(m.stopped(), Some(Stop::NoTrapHandler { pc, trap }));
}

#[test]
fn breakpoints_stop_before_the_instruction_and_can_be_passed() {
    // addi x1, x1, 1; jal x0, -4
    let mut m = machine(&[0x0010_8093, 0xffdf_f06f]);
    let at = RAM_BASE + 4;
    let limits = Limits { breakpoints: &[at], ..Limits::steps(100) };
    for round in 1..=3 {
        assert_eq!(m.run(limits, |_, _| {}), Stop::Breakpoint(at));
        assert_eq!(m.cpu.regs()[1], round);
    }
}

#[test]
fn reset_restores_memory_and_registers() {
    let [a, b, c, d] = exit_with(0x5555);
    // First overwrite the program's own first word, then exit.
    let mut m = machine(&[0x0000_0297, 0x0002_a023, a, b, c, d]); // auipc x5, 0; sw x0, 0(x5)
    let before = m.board.ram(RAM_BASE, 24).unwrap().to_vec();
    assert_eq!(m.run(Limits::steps(100), |_, _| {}), Stop::Exited(0));
    assert_ne!(m.board.ram(RAM_BASE, 24).unwrap(), before);
    m.reset();
    assert_eq!(m.board.ram(RAM_BASE, 24).unwrap(), before);
    assert_eq!((m.cpu.pc(), m.cpu.regs()), (RAM_BASE, &[0; 32]));
    assert_eq!(m.run(Limits::steps(100), |_, _| {}), Stop::Exited(0));
}

#[test]
fn ram_has_hard_edges() {
    let m = machine(&[0]);
    let end = RAM_BASE + RAM as u32;
    assert!(m.board.ram(end - 4, 4).is_some());
    assert!(m.board.ram(end - 3, 4).is_none());
    assert!(m.board.ram(RAM_BASE - 1, 4).is_none());
    assert!(m.board.ram(u32::MAX, 4).is_none());
    assert!(m.board.ram(RAM_BASE, usize::MAX).is_none());
}

#[test]
fn elf_programs_load_and_run() {
    let code: Vec<u8> = exit_with(0x5555).iter().flat_map(|w| w.to_le_bytes()).collect();
    let image = Image::from_elf(&elf(&code, 100)).unwrap();
    assert_eq!((image.entry, image.segments[0].mem_size), (RAM_BASE, 116));
    assert_eq!(
        Machine::new(image, RAM).unwrap().run(Limits::steps(100), |_, _| {}),
        Stop::Exited(0)
    );
}

#[test]
fn unsuitable_elf_files_are_explained() {
    let good = elf(&[0; 16], 0);
    let with = |at: usize, value: u8| {
        let mut f = good.clone();
        f[at] = value;
        Image::from_elf(&f).unwrap_err()
    };
    assert!(matches!(with(0, 0), LoadError::Malformed(_)));
    assert!(matches!(with(4, 2), LoadError::Unsupported("not a 32-bit program")));
    assert!(matches!(with(18, 62), LoadError::Unsupported("not a RISC-V program")));
    assert!(matches!(with(36, 1), LoadError::Unsupported(_)), "compressed instructions");
    assert!(matches!(with(24, 2), LoadError::Malformed(_)), "misaligned entry point");
    assert!(matches!(Image::from_elf(&good[..80]), Err(LoadError::Malformed(_))));
}

#[test]
fn a_file_cannot_multiply_itself_in_memory() {
    let mut f = elf(&[0; 16], 0);
    f[42] = 0; // every program header entry now reads the same bytes
    f[44..46].copy_from_slice(&u16::MAX.to_le_bytes());
    assert_eq!(Image::from_elf(&f), Err(LoadError::Unsupported("too many segments")));
}

#[test]
fn programs_that_do_not_fit_are_refused() {
    let image = Image::from_elf(&elf(&[0; 16], RAM as u32)).unwrap();
    let error = Machine::new(image, RAM).unwrap_err();
    assert_eq!(error, LoadError::OutsideRam { addr: RAM_BASE, size: RAM as u32 + 16 });
}

/// Damage a valid file in thousands of ways. Any answer is acceptable except
/// a crash or running without end.
#[test]
fn damaged_programs_never_crash_the_emulator() {
    let code: Vec<u8> = exit_with(0x5555).iter().flat_map(|w| w.to_le_bytes()).collect();
    let good = elf(&code, 8);
    let mut state = 0x2545_f491_4f6c_dd1du64; // xorshift, fixed seed
    let mut random = |limit: usize| {
        state ^= state << 13;
        state ^= state >> 7;
        state ^= state << 17;
        (state % limit as u64) as usize
    };
    let mut loaded = 0;
    for _ in 0..20_000 {
        let mut file = good.clone();
        for _ in 0..=random(4) {
            let at = random(file.len());
            file[at] = random(256) as u8;
        }
        if random(4) == 0 {
            file.truncate(random(file.len()));
        }
        if let Ok(mut m) = Image::from_elf(&file).and_then(|i| Machine::new(i, RAM)) {
            m.run(Limits::steps(200), |_, _| {});
            loaded += 1;
        }
    }
    assert!(loaded > 1000, "enough files must get past the loader to test the rest: {loaded}");
}
