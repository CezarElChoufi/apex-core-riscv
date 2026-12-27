//! The whole lab, watching real programs.

use apex_archlab::{Cause, Config, Lab, Predictor, PredictorKind, Report};
use apex_machine::{Image, Limits, Machine, Stop};

const APEX_OS: &[u8] = include_bytes!("../../../guest/prebuilt/apex-os.elf");

/// No caches and one-cycle multiplication: only the pipeline itself.
fn bare() -> Config {
    Config { icache: None, dcache: None, multiply: 1, divide: 1, ..Config::default() }
}

fn measure(config: Config, words: &[u32]) -> Report {
    let bytes = words.iter().flat_map(|w| w.to_le_bytes()).collect();
    let mut machine = Machine::new(Image::from_raw(bytes), 64 << 10).unwrap();
    let mut lab = Lab::new(config).unwrap();
    machine.run(Limits::steps(words.len() as u64 * 100), |step, _| {
        lab.observe(step);
    });
    lab.report()
}

/// Exit with success: lui x1, 0x100; lui x2, 5; addi x2, x2, 0x555; sw x2, 0(x1)
const EXIT: [u32; 4] = [0x0010_00b7, 0x0000_5137, 0x5551_0113, 0x0020_a023];

fn program(body: &[u32]) -> Vec<u32> {
    [body, &EXIT].concat()
}

/// A loop that runs ten times:
/// li x5, 10; loop: addi x5, x5, -1; bne x5, x0, loop
const LOOP: [u32; 3] = [0x00a0_0293, 0xfff2_8293, 0xfe02_9ee3];

#[test]
fn a_loop_is_measured_correctly() {
    let config = Config { predictor: PredictorKind::NotTaken, ..bare() };
    let r = measure(config, &program(&LOOP));
    assert_eq!(r.instructions, 1 + 2 * 10 + 4);
    assert_eq!((r.branches, r.taken, r.mispredicted), (10, 9, 9));
    // Nine wrong guesses at two cycles each. The exit device is a slow store.
    assert_eq!(r.lost[Cause::Control as usize], 18);
    assert_eq!(r.device_accesses, 1);
    assert_eq!(r.lost[Cause::Memory as usize], 20);
    assert_eq!(r.lost[Cause::Data as usize], 0);
    assert_eq!(r.cycles, 25 + 4 + 18 + 20);
    assert_eq!(r.cpi(), Some(67.0 / 25.0));
}

#[test]
fn each_predictor_behaves_as_described_on_a_loop() {
    // Nine times taken, then once not.
    for (kind, wrong) in [
        (PredictorKind::NotTaken, 9),
        (PredictorKind::Taken, 1),
        (PredictorKind::Backward, 1),
        (PredictorKind::OneBit { entries: 16 }, 2),
        (PredictorKind::TwoBit { entries: 16 }, 2),
    ] {
        let r = measure(Config { predictor: kind, ..bare() }, &program(&LOOP));
        assert_eq!(r.mispredicted, wrong, "{kind:?}");
    }
}

/// The point of the second bit: when the loop runs again, the one-bit
/// predictor is wrong twice (at the end and at the new beginning), the
/// two-bit predictor only once.
#[test]
fn two_bits_forgive_a_single_surprise() {
    for (kind, expected) in [
        (PredictorKind::OneBit { entries: 16 }, 2 * 5),
        (PredictorKind::TwoBit { entries: 16 }, 1 + 5),
    ] {
        let mut p = Predictor::new(kind).unwrap();
        let mut wrong = 0;
        for _ in 0..5 {
            for i in 0..10 {
                let taken = i < 9;
                wrong += u32::from(p.predict(0x100, 0) != taken);
                p.update(0x100, taken);
            }
        }
        assert_eq!(wrong, expected, "{kind:?}");
    }
}

#[test]
fn branches_share_an_entry_when_the_table_is_too_small() {
    let mut p = Predictor::new(PredictorKind::OneBit { entries: 4 }).unwrap();
    p.update(0x100, true);
    assert!(p.predict(0x110, 0), "0x100 and 0x110 are four instructions apart");
    assert!(!p.predict(0x104, 0));
}

#[test]
fn caches_see_the_right_accesses() {
    // lui x6, 0x80001; then lw x7, 0(x6) twice and sw x7, 4(x6)
    let body = [0x8000_1337, 0x0003_2383, 0x0003_2383, 0x0073_2223];
    let r = measure(
        Config { predictor: PredictorKind::NotTaken, ..Config::default() },
        &program(&body),
    );
    let (i, d) = (r.icache.unwrap(), r.dcache.unwrap());
    assert_eq!((i.reads, i.read_misses), (8, 1), "eight instructions fit in one line");
    assert_eq!((d.reads, d.read_misses, d.writes, d.write_misses), (2, 1, 1, 0));
    assert_eq!(r.device_accesses, 1, "devices are not cached");
    // One line for each cache, and one device access.
    assert_eq!(r.lost[Cause::Fetch as usize], 20);
    assert_eq!(r.lost[Cause::Memory as usize], 40);
}

#[test]
fn slow_arithmetic_is_charged_to_execute() {
    let body = [0x0273_02b3, 0x0273_42b3]; // mul and div with unrelated operands
    let r = measure(Config { multiply: 3, divide: 20, ..bare() }, &program(&body));
    assert_eq!(r.lost[Cause::Execute as usize], 2 + 19);
}

/// What it costs when the next instruction is not the following one.
#[test]
fn each_kind_of_jump_costs_what_the_rules_say() {
    let jal = [0x0040_006f]; // jal x0, 4
    let jalr = [0x0000_0297, 0x0082_8067]; // auipc x5, 0; jalr x0, 8(x5)
                                           // auipc x5, 0; addi x5, x5, 16; csrw mepc, x5; mret
    let mret = [0x0000_0297, 0x0102_8293, 0x3412_9073, 0x3020_0073];
    // The same with mtvec and ecall.
    let ecall = [0x0000_0297, 0x0102_8293, 0x3052_9073, 0x0000_0073];
    for (what, body, cost) in [
        ("jal", &jal[..], 1),
        ("jalr", &jalr[..], 2),
        ("mret", &mret[..], 2),
        ("exception", &ecall[..], 3),
    ] {
        assert_eq!(measure(bare(), &program(body)).lost[Cause::Control as usize], cost, "{what}");
    }
    // Nine branches predicted taken at one cycle each, one wrong guess at two.
    let taken = Config { predictor: PredictorKind::Taken, ..bare() };
    assert_eq!(measure(taken, &program(&LOOP)).lost[Cause::Control as usize], 9 + 2);
}

/// An instruction right after a load waits one cycle if, and only if, it reads
/// the loaded register.
#[test]
fn every_instruction_waits_for_exactly_the_registers_it_reads() {
    for (what, word, waits) in [
        ("add, first operand", 0x0063_8433, 1),
        ("add, second operand", 0x0073_0433, 1),
        ("addi", 0x0013_8413, 1),
        ("mul", 0x0273_0433, 1),
        ("store, value", 0x0073_2023, 1),
        ("store, address", 0x0063_a023, 1),
        ("load, address", 0x0003_a403, 1),
        ("branch, first operand", 0x0063_8463, 1),
        ("branch, second operand", 0x0073_1263, 1),
        ("jalr", 0x0003_8067, 1),
        ("csrrw", 0x3403_9073, 1),
        // These contain the number 7 where others name a register.
        ("lui", 0x0000_7437, 0),
        ("lui, replacing the loaded value", 0x0000_73b7, 0),
        ("auipc", 0x0003_8417, 0),
        ("jal", 0x0040_046f, 0),
        ("csrrwi", 0x3403_d073, 0),
        ("addi with 7 as a constant", 0x0073_0413, 0),
        ("fence", 0x0ff0_000f, 0),
    ] {
        // lui x6, 0x80000; lw x7, 0(x6); then the instruction itself
        let r = measure(bare(), &[0x8000_0337, 0x0003_2383, word]);
        assert_eq!(r.lost[Cause::Data as usize], waits, "{what}");
    }
}

#[test]
fn an_empty_run_has_no_averages() {
    let r = Lab::new(Config::default()).unwrap().report();
    assert_eq!((r.cycles, r.cpi(), r.accuracy()), (0, None, None));
}

#[test]
fn bad_settings_are_refused() {
    assert!(Lab::new(Config { multiply: 0, ..bare() }).is_err());
    assert!(Lab::new(Config { predictor: PredictorKind::OneBit { entries: 3 }, ..bare() }).is_err());
}

/// The lab only watches. The operating system must print the same text whether
/// or not it is measured, and every cycle must be accounted for.
#[test]
fn measuring_changes_nothing() {
    let run = |lab: Option<&mut Lab>| {
        let mut m = Machine::new(Image::from_elf(APEX_OS).unwrap(), 16 << 20).unwrap();
        m.board.uart.push_input(b"primes 2000\ncrash\nregisters\nshutdown\n");
        let limit = Limits::steps(20_000_000);
        let stop = match lab {
            Some(lab) => m.run(limit, |step, _| {
                lab.observe(step);
            }),
            None => m.run(limit, |_, _| {}),
        };
        assert_eq!(stop, Stop::Exited(0));
        (m.board.uart.take_output(), *m.cpu.regs(), m.board.timer.now())
    };
    let mut lab = Lab::new(Config::default()).unwrap();
    assert!(run(Some(&mut lab)) == run(None));
    let r = lab.report();
    assert!(r.exceptions > 2000 && r.branches > 10_000);
    assert_eq!(r.cycles, r.instructions + r.exceptions + 4 + r.lost.iter().sum::<u64>());
}
