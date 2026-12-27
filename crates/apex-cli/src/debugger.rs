//! A small interactive debugger. It only looks at the guest; no command can
//! change a register or memory behind the program's back.

use crate::show;
use apex_machine::{Limits, Machine};
use std::io::{self, BufRead, Write};
use std::process::ExitCode;

const HELP: &str = "\
  s [n]          execute n instructions (default 1)
  r [n]          run to a breakpoint, the end, or n instructions
  b <addr|name>  set or remove a breakpoint
  i <text>       type a line on the guest's console
  regs           show the registers
  m <addr> [n]   show n bytes of memory (default 64)
  l [n]          list the next n instructions (default 8)
  reset          start the program again
  q              quit
An empty line repeats the last command.
";

const RUN_BUDGET: u64 = 100_000_000;

pub fn run(mut machine: Machine) -> Result<ExitCode, String> {
    let mut breakpoints: Vec<u32> = Vec::new();
    let mut last = String::new();
    println!("APEX debugger. Type h for help.");
    println!("{}", next_instruction(&machine));

    for line in prompt_lines() {
        let line = line.map_err(|e| e.to_string())?;
        if !line.trim().is_empty() {
            last = line;
        }
        let words: Vec<&str> = last.split_whitespace().collect();
        let outcome = match words.as_slice() {
            [] => Ok(()),
            ["q" | "quit"] => break,
            ["h" | "help"] => {
                print!("{HELP}");
                Ok(())
            }
            ["s" | "step"] => step(&mut machine, 1),
            ["s" | "step", n] => number(n).and_then(|n| step(&mut machine, n.into())),
            ["r" | "run"] => go(&mut machine, RUN_BUDGET, &breakpoints),
            ["r" | "run", n] => number(n).and_then(|n| go(&mut machine, n.into(), &breakpoints)),
            ["b" | "break", place] => {
                address(&machine, place).map(|addr| toggle(&mut breakpoints, addr))
            }
            ["i" | "input", ..] => {
                let text = last.trim_start().split_once(' ').map_or("", |(_, text)| text);
                machine.board.uart.push_input(format!("{text}\n").as_bytes());
                Ok(())
            }
            ["regs"] => {
                print!("{}", show::registers(&machine.cpu));
                Ok(())
            }
            ["m" | "mem", place] => memory(&machine, place, 64),
            ["m" | "mem", place, n] => number(n).and_then(|n| memory(&machine, place, n)),
            ["l" | "list"] => list(&machine, 8),
            ["l" | "list", n] => number(n).and_then(|n| list(&machine, n)),
            ["reset"] => {
                machine.reset();
                println!("{}", next_instruction(&machine));
                Ok(())
            }
            _ => Err("unknown command; type h for help".into()),
        };
        if let Err(message) = outcome {
            println!("{message}");
        }
    }
    Ok(ExitCode::SUCCESS)
}

fn prompt_lines() -> impl Iterator<Item = io::Result<String>> {
    let mut lines = io::stdin().lock().lines();
    std::iter::from_fn(move || {
        print!("apex> ");
        io::stdout().flush().ok()?;
        lines.next()
    })
}

fn number(text: &str) -> Result<u32, String> {
    let parsed = match text.strip_prefix("0x") {
        Some(hex) => u32::from_str_radix(hex, 16),
        None => text.parse(),
    };
    parsed.map_err(|_| format!("not a number: {text}"))
}

fn address(machine: &Machine, place: &str) -> Result<u32, String> {
    machine.image().symbol(place).map_or_else(|| number(place), Ok)
}

fn next_instruction(machine: &Machine) -> String {
    let pc = machine.cpu.pc();
    let place = machine.image().describe(pc).map_or(String::new(), |s| format!("   <{s}>"));
    match word_at(machine, pc) {
        Some(word) => format!("next: {}{place}", show::instruction(pc, word)),
        None => format!("next: {pc:08x}  (no memory here)"),
    }
}

fn word_at(machine: &Machine, addr: u32) -> Option<u32> {
    let bytes = machine.board.ram(addr, 4)?;
    Some(u32::from_le_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]))
}

fn step(machine: &mut Machine, count: u64) -> Result<(), String> {
    for _ in 0..count {
        if let Some(stop) = machine.stopped() {
            return Err(format!("{stop}; use reset to start again"));
        }
        let step = machine.step();
        println!("{}", show::step(&step, machine.image()));
    }
    show::console(machine);
    println!("{}", machine.stopped().map_or_else(|| next_instruction(machine), |s| s.to_string()));
    Ok(())
}

fn go(machine: &mut Machine, budget: u64, breakpoints: &[u32]) -> Result<(), String> {
    if let Some(stop) = machine.stopped() {
        return Err(format!("{stop}; use reset to start again"));
    }
    let mut executed = 0u64;
    let limits = Limits { breakpoints, ..Limits::steps(budget) };
    let stop = machine.run(limits, |_, _| executed += 1);
    show::console(machine);
    println!("{executed} instructions executed: {stop}");
    if machine.stopped().is_none() {
        println!("{}", next_instruction(machine));
    }
    Ok(())
}

fn toggle(breakpoints: &mut Vec<u32>, addr: u32) {
    if let Some(i) = breakpoints.iter().position(|b| *b == addr) {
        breakpoints.remove(i);
        println!("breakpoint removed at {addr:#010x}");
    } else {
        breakpoints.push(addr);
        println!("breakpoint set at {addr:#010x}");
    }
}

fn memory(machine: &Machine, place: &str, count: u32) -> Result<(), String> {
    let start = address(machine, place)?;
    let bytes = machine
        .board
        .ram(start, count as usize)
        .ok_or(format!("{start:#010x} to +{count} is not all RAM"))?;
    for (i, row) in bytes.chunks(16).enumerate() {
        let hex: Vec<String> = row.iter().map(|b| format!("{b:02x}")).collect();
        let text: String =
            row.iter().map(|b| if b.is_ascii_graphic() { *b as char } else { '.' }).collect();
        println!("{:08x}  {:<47}  {text}", start + 16 * i as u32, hex.join(" "));
    }
    Ok(())
}

fn list(machine: &Machine, count: u32) -> Result<(), String> {
    let mut addr = machine.cpu.pc();
    for _ in 0..count {
        let Some(word) = word_at(machine, addr) else { break };
        println!("  {}", show::instruction(addr, word));
        addr = addr.wrapping_add(4);
    }
    Ok(())
}
