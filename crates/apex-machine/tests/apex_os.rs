//! Boots the prebuilt APEX OS. scripts/kernel.py tests the kernel in depth;
//! this needs nothing but Rust.

use apex_machine::{Image, Limits, Machine, Stop};

const APEX_OS: &[u8] = include_bytes!("../../../guest/prebuilt/apex-os.elf");

/// Type everything at once, run until the machine stops, return the output.
fn session(typed: &str) -> (Stop, u64, String) {
    let mut machine = Machine::new(Image::from_elf(APEX_OS).unwrap(), 16 << 20).unwrap();
    machine.board.uart.push_input(typed.as_bytes());
    let mut steps = 0;
    let stop = machine.run(Limits::steps(100_000_000), |_, _| steps += 1);
    let output = String::from_utf8(machine.board.uart.take_output()).unwrap();
    (stop, steps, output.replace("\r\n", "\n"))
}

#[test]
fn it_boots_and_runs_commands() {
    let (stop, _, output) = session("echo hello\nprimes 100\nshutdown\n");
    assert_eq!(stop, Stop::Exited(0));
    let expected = "\nAPEX OS 0.1\nArchitecture: RV32IM\nBoot complete.\n\n\
                    apex> echo hello\nhello\n\
                    apex> primes 100\n25 primes below 100\n\
                    apex> shutdown\nGoodbye.\n";
    assert_eq!(output, expected);
}

#[test]
fn a_crashing_program_does_not_stop_the_system() {
    let (stop, _, output) = session("crash\necho still here\nshutdown\n");
    assert_eq!(stop, Stop::Exited(0));
    assert!(output.contains("(crash) stopped: load from an address where nothing exists"));
    assert!(output.contains("\nstill here\n"));
}

/// Two tasks fight over a counter without a lock. The number of lost updates
/// depends on exactly where the timer interrupts them, and yet every run of
/// the machine must give the same number.
#[test]
fn even_a_race_is_reproducible() {
    let first = session("race\nshutdown\n");
    assert!(first.2.contains("with a lock: counted to 1000000, 0 lost"));
    assert!(!first.2.contains("without a lock: counted to 1000000"));
    assert_eq!(first, session("race\nshutdown\n"));
}
