//! Text formatting shared by the runner and the debugger.

use apex_cpu::{decode, disassemble, Cpu, Step};
use apex_machine::{Image, Machine};
use std::fmt::Write as _;
use std::io::{self, Write as _};

/// The names the RISC-V calling convention gives to x0..x31.
const ABI_NAMES: [&str; 32] = [
    "zero", "ra", "sp", "gp", "tp", "t0", "t1", "t2", "s0", "s1", "a0", "a1", "a2", "a3", "a4",
    "a5", "a6", "a7", "s2", "s3", "s4", "s5", "s6", "s7", "s8", "s9", "s10", "s11", "t3", "t4",
    "t5", "t6",
];

/// Print one line of a long listing. When the reader has gone away, as with
/// `apex dis program | head`, there is nothing left to do, so stop quietly.
pub fn line(text: &str) {
    if writeln!(io::stdout(), "{text}").is_err() {
        std::process::exit(0);
    }
}

pub fn instruction(pc: u32, word: u32) -> String {
    let text = decode(word).map_or("(not an instruction)".into(), |i| disassemble(i, pc));
    format!("{pc:08x}  {word:08x}  {text}")
}

/// One executed instruction and what it changed.
pub fn step(step: &Step, image: &Image) -> String {
    if let Some(interrupt) = step.interrupt {
        let place = image.describe(step.next_pc).unwrap_or_default();
        return format!(
            "{:08x}  -- {interrupt:?} interrupt --  -> {:#x} <{place}>",
            step.pc, step.next_pc
        );
    }
    let mut line = match step.word {
        Some(word) => format!("{:<48}", instruction(step.pc, word)),
        None => format!("{:08x}  (nothing to fetch)", step.pc),
    };
    if let Some((rd, value)) = step.write {
        let _ = write!(line, "  {rd} = {value:#x}");
    }
    if let Some(m) = step.mem.filter(|m| m.is_store) {
        let mask = u32::MAX >> (32 - 8 * m.width.bytes());
        let _ = write!(line, "  mem[{:#x}] = {:#x}", m.addr, m.value & mask);
    }
    if let Some(trap) = step.trap {
        let _ = write!(line, "  trap: {:?} (mtval {:#x})", trap.cause, trap.value);
    }
    if step.next_pc != step.pc.wrapping_add(4) {
        let place = image.describe(step.next_pc).map_or(String::new(), |s| format!(" <{s}>"));
        let _ = write!(line, "  -> {:#x}{place}", step.next_pc);
    }
    line
}

pub fn registers(cpu: &Cpu) -> String {
    let mut out = format!("pc  {:08x}\n", cpu.pc());
    for (i, value) in cpu.regs().iter().enumerate() {
        let name = format!("x{i}/{}", ABI_NAMES[i]);
        let end = if i % 4 == 3 { "\n" } else { "   " };
        let _ = write!(out, "{name:<8} {value:08x}{end}");
    }
    out
}

/// Pass on what the guest printed since the last call.
pub fn console(machine: &mut Machine) {
    terminal(&machine.board.uart.take_output());
}

/// Send the guest's text to the terminal.
pub fn terminal(text: &[u8]) {
    let mut out = io::stdout();
    if out.write_all(text).and_then(|()| out.flush()).is_err() {
        std::process::exit(0);
    }
}

/// `pc x1 .. x31` in hexadecimal, for comparison with other emulators.
pub fn state_line(out: &mut impl io::Write, cpu: &Cpu) -> io::Result<()> {
    write!(out, "{:08x}", cpu.pc())?;
    for value in &cpu.regs()[1..] {
        write!(out, " {value:08x}")?;
    }
    writeln!(out)
}
