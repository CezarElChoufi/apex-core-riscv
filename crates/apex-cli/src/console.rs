//! Running a guest in real time with the terminal as its console.

use crate::show;
use apex_machine::{Limits, Machine, Stop, TICKS_PER_SECOND};
use std::collections::VecDeque;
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

/// Removes the guest's echo of a line from its output.
///
/// The terminal already shows a line while it is being typed. A guest that also
/// repeats what it receives, as it must on a real serial line, would make every
/// line appear twice.
#[derive(Default)]
struct EchoFilter {
    expected: VecDeque<u8>,
    /// The part of the echo seen so far, in case it turns out to be something else.
    held: Vec<u8>,
}

impl EchoFilter {
    fn typed(&mut self, line: &[u8]) {
        for byte in line {
            match byte {
                b'\n' => self.expected.extend(b"\r\n"),
                b => self.expected.push_back(*b),
            }
        }
    }

    fn filter(&mut self, output: Vec<u8>) -> Vec<u8> {
        let mut shown = Vec::new();
        for byte in output {
            match self.expected.front() {
                None => shown.push(byte),
                Some(expected) if *expected == byte => {
                    self.expected.pop_front();
                    self.held.push(byte);
                }
                Some(_) => {
                    shown.append(&mut self.held);
                    shown.push(byte);
                    self.expected.clear();
                }
            }
            if self.expected.is_empty() {
                self.held.clear();
            }
        }
        shown
    }
}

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

    // A guest that echoes its input says so by defining this symbol.
    let guest_echoes = machine.image().symbol("console_echo").is_some();
    let mut echo = EchoFilter::default();
    let start = Instant::now();
    loop {
        for bytes in typed.try_iter() {
            machine.board.uart.push_input(&bytes);
            if guest_echoes {
                echo.typed(&bytes);
            }
        }
        // Let the guest's clock catch up with the real one, then wait.
        let now = start.elapsed().as_nanos() * u128::from(TICKS_PER_SECOND) / 1_000_000_000;
        let limits = Limits { time: now as u64, ..Limits::steps(STEPS_PER_FRAME) };
        let stop = machine.run(limits, |_, _| {});
        show::terminal(&echo.filter(machine.board.uart.take_output()));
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_echo_is_hidden_even_in_pieces() {
        let mut echo = EchoFilter::default();
        echo.typed(b"help\n");
        assert_eq!(echo.filter(b"he".to_vec()), b"");
        assert_eq!(echo.filter(b"lp\r\nCommands".to_vec()), b"Commands");
        assert_eq!(echo.filter(b"help\r\n".to_vec()), b"help\r\n", "only once");
    }

    #[test]
    fn other_output_is_never_lost() {
        let mut echo = EchoFilter::default();
        echo.typed(b"clear\n");
        assert_eq!(echo.filter(b"count 3\r\n".to_vec()), b"count 3\r\n");
    }
}
