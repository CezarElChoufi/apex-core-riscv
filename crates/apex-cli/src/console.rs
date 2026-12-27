//! Running a guest in real time with the terminal as its console.

use crate::show;
use apex_machine::{Limits, Machine, Stop, TICKS_PER_SECOND};
use std::io;
use std::process::ExitCode;
use std::sync::mpsc;
use std::thread;
use std::time::{Duration, Instant};

/// How often input and output are passed on.
const FRAME: Duration = Duration::from_millis(5);
/// Keeps one frame short even if the guest cannot keep up with real time.
const STEPS_PER_FRAME: u64 = 2_000_000;
/// What a terminal sends for Ctrl-D: "no more input".
const END_OF_INPUT: u8 = 4;

pub fn run(mut machine: Machine) -> Result<ExitCode, String> {
    // Reading a line blocks, so it happens on its own thread.
    let (sender, typed) = mpsc::channel();
    thread::spawn(move || {
        for line in io::stdin().lines().map_while(Result::ok) {
            if sender.send(format!("{line}\n").into_bytes()).is_err() {
                return;
            }
        }
        let _ = sender.send(vec![END_OF_INPUT]);
    });

    let start = Instant::now();
    loop {
        for bytes in typed.try_iter() {
            machine.board.uart.push_input(&bytes);
        }
        // Let the guest's clock catch up with the real one, then wait.
        let now = start.elapsed().as_nanos() * u128::from(TICKS_PER_SECOND) / 1_000_000_000;
        let limits = Limits { time: now as u64, ..Limits::steps(STEPS_PER_FRAME) };
        let stop = machine.run(limits, |_| {});
        show::console(&mut machine);
        match stop {
            Stop::Budget => {}
            Stop::TimeLimit => thread::sleep(FRAME),
            Stop::Exited(0) => return Ok(ExitCode::SUCCESS),
            _ => {
                eprintln!("{stop}");
                return Ok(ExitCode::FAILURE);
            }
        }
    }
}
