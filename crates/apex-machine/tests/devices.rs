//! The console and timer as a guest sees them.

use apex_cpu::{Bus, BusError, Interrupt, Width};
use apex_machine::{Board, Image, Limits, Machine, Stop, TIMER_BASE, UART_BASE};

const RAM: usize = 64 << 10;
const LINE_STATUS: u32 = UART_BASE + 5;
const LINE_CONTROL: u32 = UART_BASE + 3;
const INPUT_READY: u32 = 0x01;
const OUTPUT_READY: u32 = 0x20;
const MTIMECMP: u32 = TIMER_BASE + 0x4000;
const MTIME: u32 = TIMER_BASE + 0xbff8;

fn machine(words: &[u32]) -> Machine {
    let bytes = words.iter().flat_map(|w| w.to_le_bytes()).collect();
    Machine::new(Image::from_raw(bytes), RAM).unwrap()
}

/// Sets the timer to go off at tick 1000 with interrupts on, then sleeps in a
/// loop. The handler, at offset 0x40, is an endless loop.
fn sleeper() -> Machine {
    let mut words = vec![
        0x0000_0297, // auipc x5, 0
        0x0402_8293, // addi  x5, x5, 0x40
        0x3052_9073, // csrw  mtvec, x5
        0x0200_4337, // lui   x6, 0x2004     the address of mtimecmp
        0x3e80_0393, // li    x7, 1000
        0x0003_2223, // sw    x0, 4(x6)
        0x0073_2023, // sw    x7, 0(x6)
        0x0800_0393, // li    x7, 0x80
        0x3043_a073, // csrs  mie, x7
        0x3004_6073, // csrsi mstatus, 8
        0x1050_0073, // wfi
        0xffdf_f06f, // j     back to the wfi
    ];
    words.resize(16, 0);
    words.push(0x0000_006f); // j .
    machine(&words)
}

#[test]
fn printed_bytes_come_out_in_order() {
    let mut board = Board::new(RAM);
    for b in b"hi\n" {
        assert_eq!(board.store(UART_BASE, Width::Byte, u32::from(*b)), Ok(()));
    }
    assert_eq!(board.uart.take_output(), b"hi\n");
    assert_eq!(board.uart.take_output(), b"");
}

#[test]
fn typed_bytes_arrive_once_each() {
    let mut board = Board::new(RAM);
    let ready = |b: &mut Board| b.load(LINE_STATUS, Width::Byte).unwrap() & INPUT_READY != 0;
    assert!(!ready(&mut board));
    board.uart.push_input(b"ok");
    for b in b"ok" {
        assert!(ready(&mut board));
        assert_eq!(board.load(UART_BASE, Width::Byte), Ok(u32::from(*b)));
    }
    assert!(!ready(&mut board));
}

/// Drivers set the speed by switching the first two registers to another
/// meaning for a moment. Those writes must not be printed.
#[test]
fn setting_the_baud_rate_prints_nothing() {
    let mut board = Board::new(RAM);
    board.store(LINE_CONTROL, Width::Byte, 0x80).unwrap();
    board.store(UART_BASE, Width::Byte, 3).unwrap();
    assert_eq!(board.load(UART_BASE, Width::Byte), Ok(3));
    board.store(LINE_CONTROL, Width::Byte, 0x03).unwrap();
    board.store(UART_BASE, Width::Byte, u32::from(b'A')).unwrap();
    assert_eq!(board.uart.take_output(), b"A");
}

#[test]
fn endless_output_cannot_fill_host_memory() {
    let mut board = Board::new(RAM);
    for _ in 0..200_000 {
        board.store(UART_BASE, Width::Byte, 0x41).unwrap();
    }
    let busy = board.load(LINE_STATUS, Width::Byte).unwrap() & OUTPUT_READY == 0;
    assert!(busy, "a well-behaved guest waits here");
    assert_eq!(board.uart.take_output().len(), 64 << 10);
    assert_ne!(board.load(LINE_STATUS, Width::Byte).unwrap() & OUTPUT_READY, 0);
}

#[test]
fn devices_accept_only_their_own_access_size() {
    let mut board = Board::new(RAM);
    assert_eq!(board.load(UART_BASE, Width::Word), Err(BusError));
    assert_eq!(board.store(UART_BASE + 8, Width::Byte, 0), Err(BusError));
    assert_eq!(board.load(MTIME, Width::Byte), Err(BusError));
    assert_eq!(board.load(TIMER_BASE + 8, Width::Word), Err(BusError));
    assert_eq!(board.fetch(UART_BASE), Err(BusError));
}

#[test]
fn the_clock_is_64_bits_wide() {
    let mut board = Board::new(RAM);
    board.store(MTIME, Width::Word, u32::MAX).unwrap();
    board.store(MTIME + 4, Width::Word, 7).unwrap();
    assert_eq!(board.timer.now(), 0x7_ffff_ffff);
    for _ in 0..10 {
        board.timer.advance();
    }
    assert_eq!(board.load(MTIME, Width::Word), Ok(0));
    assert_eq!(board.load(MTIME + 4, Width::Word), Ok(8));
}

#[test]
fn the_timer_line_follows_the_comparison() {
    let mut board = Board::new(RAM);
    assert!(!board.timer.timer_line(), "no interrupt is due after reset");
    board.store(MTIME, Width::Word, 100).unwrap();
    board.store(MTIMECMP + 4, Width::Word, 0).unwrap();
    for (compare, on) in [(99, true), (100, true), (101, false)] {
        board.store(MTIMECMP, Width::Word, compare).unwrap();
        assert_eq!(board.timer.timer_line(), on, "compare {compare} at time 100");
    }
}

#[test]
fn a_sleeping_guest_skips_to_its_timer() {
    let mut m = sleeper();
    let mut steps = 0;
    let mut woken_at = None;
    m.run(Limits::steps(100), |step, _| {
        steps += 1;
        if step.interrupt == Some(Interrupt::Timer) {
            woken_at = Some((steps, step.pc));
        }
    });
    // Eleven instructions, then the interrupt, instead of 10,000 steps of waiting.
    assert_eq!(woken_at, Some((12, apex_machine::RAM_BASE + 44)));
    assert!((1000..1020).contains(&m.board.timer.now()));
}

#[test]
fn a_time_limit_holds_even_while_sleeping() {
    let mut m = sleeper();
    let until = |time| Limits { time, ..Limits::steps(10_000) };
    assert_eq!(m.run(until(400), |s, _| assert_eq!(s.interrupt, None)), Stop::TimeLimit);
    assert_eq!(m.board.timer.now(), 400);
    let mut interrupts = 0;
    m.run(until(1010), |s, _| interrupts += u32::from(s.interrupt.is_some()));
    assert_eq!(interrupts, 1);
}

/// If the timer interrupt is off it cannot end the sleep, so the clock must not
/// jump to it. WFI then simply returns, which the specification allows.
#[test]
fn sleeping_without_a_timer_interrupt_does_not_move_the_clock() {
    let mut m = sleeper();
    m.run(Limits::steps(7), |_, _| {}); // stop before the interrupt is enabled
    let off = 0x0000_0393u32.to_le_bytes(); // li x7, 0
    m.board.ram_mut(apex_machine::RAM_BASE + 28, 4).unwrap().copy_from_slice(&off);
    m.run(Limits::steps(100), |s, _| assert_eq!(s.interrupt, None));
    assert_eq!(m.board.timer.now(), 10, "107 steps are 10 ticks");
}

/// Same program, same input, same result: every step of two runs is equal.
#[test]
fn runs_are_reproducible() {
    let record = || {
        let mut steps = Vec::new();
        sleeper().run(Limits::steps(500), |s, _| steps.push(*s));
        steps
    };
    assert_eq!(record(), record());
}
