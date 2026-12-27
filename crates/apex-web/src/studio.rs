//! One machine and everything the interface wants to know about it.

use crate::{explain, fields};
use apex_archlab::{Config, Lab};
use apex_cpu::{decode, disassemble, Step};
use apex_machine::{builtin, Image, Limits, Machine, Stop, BUILTINS};
use std::fmt::Write;

const RAM: usize = 16 << 20;
/// Enough for every built-in program, and still only seconds in a browser.
const LAB_STEPS: u64 = 50_000_000;
const MAX_TIMELINE: usize = 60;

// Where a task keeps its id and the address of its name. The kernel promises
// these positions; see "Debug interface" in docs/os-design.md.
const TASK_ID: u32 = 128;
const TASK_NAME: u32 = 136;

/// Why [`Studio::run`] returned.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u32)]
pub enum Pause {
    Time = 0,
    Steps = 1,
    Breakpoint = 2,
    Finished = 3,
}

pub struct Studio {
    machine: Machine,
    breakpoints: Vec<u32>,
    steps: u64,
    interrupts: u64,
    exceptions: u64,
    last: Option<Step>,
    /// Address of the kernel's `current` variable, if this is APEX OS.
    current_task: Option<u32>,
    /// (time, id, name) of each task that got the processor.
    switches: Vec<(u64, u32, String)>,
}

impl Studio {
    pub fn new(program: &str) -> Result<Studio, String> {
        let program = builtin(program).ok_or(format!("no program named {program}"))?;
        let image = Image::from_elf(program.elf).map_err(|e| e.to_string())?;
        let current_task = if program.name == "os" { image.symbol("current") } else { None };
        let machine = Machine::new(image, RAM).map_err(|e| e.to_string())?;
        Ok(Studio {
            machine,
            breakpoints: Vec::new(),
            steps: 0,
            interrupts: 0,
            exceptions: 0,
            last: None,
            current_task,
            switches: Vec::new(),
        })
    }

    pub fn reset(&mut self) {
        self.machine.reset();
        self.steps = 0;
        self.interrupts = 0;
        self.exceptions = 0;
        self.last = None;
        self.switches.clear();
    }

    pub fn type_keys(&mut self, keys: &[u8]) {
        self.machine.board.uart.push_input(keys);
    }

    pub fn console(&mut self) -> Vec<u8> {
        self.machine.board.uart.take_output()
    }

    pub fn toggle_breakpoint(&mut self, addr: u32) {
        match self.breakpoints.iter().position(|b| *b == addr) {
            Some(i) => {
                self.breakpoints.remove(i);
            }
            None => self.breakpoints.push(addr),
        }
    }

    /// Run until guest time `until`, for at most `steps` steps.
    pub fn run(&mut self, until: u64, steps: u64) -> Pause {
        let limits = Limits { steps, time: until, breakpoints: &self.breakpoints };
        let stop = self.machine.run(limits, |step, board| {
            self.steps += 1;
            self.interrupts += u64::from(step.interrupt.is_some());
            self.exceptions += u64::from(step.trap.is_some());
            self.last = Some(*step);
            let Some(mem) = step.mem.filter(|m| m.is_store && Some(m.addr) == self.current_task)
            else {
                return;
            };
            let word = |addr| {
                board.ram(addr, 4).map_or(0, |b| u32::from_le_bytes([b[0], b[1], b[2], b[3]]))
            };
            let id = word(mem.value.wrapping_add(TASK_ID));
            if self.switches.last().is_none_or(|(_, last, _)| *last != id) {
                let name = board.ram(word(mem.value.wrapping_add(TASK_NAME)), 16).unwrap_or(&[]);
                let name = name.split(|b| *b == 0).next().unwrap_or_default();
                let name = String::from_utf8_lossy(name).into_owned();
                self.switches.push((board.timer.now(), id, name));
            }
        });
        match stop {
            Stop::Budget => Pause::Steps,
            Stop::TimeLimit => Pause::Time,
            Stop::Breakpoint(_) => Pause::Breakpoint,
            Stop::Exited(_) | Stop::NoTrapHandler { .. } => Pause::Finished,
        }
    }

    /// Task switches since the last call, as `[[time, id, name], ...]`. The
    /// last one is kept, because it is still going on.
    pub fn switches(&mut self) -> String {
        let list = self.switches.iter().map(|(t, id, name)| format!("[{t},{id},{}]", quote(name)));
        let json = array(list);
        self.switches.drain(..self.switches.len().saturating_sub(1));
        json
    }

    /// Everything that changes while a program runs.
    pub fn state(&self) -> String {
        let cpu = &self.machine.cpu;
        let mut out = String::from("{");
        let _ = write!(
            out,
            "\"pc\":{},\"regs\":{},\"time\":{},\"steps\":{},\"interrupts\":{},\"exceptions\":{}",
            cpu.pc(),
            array(cpu.regs().iter().map(u32::to_string)),
            self.machine.board.timer.now(),
            self.steps,
            self.interrupts,
            self.exceptions,
        );
        let place = self.machine.image().describe(cpu.pc());
        let stopped = self.machine.stopped().map(|s| s.to_string());
        let _ = write!(out, ",\"place\":{},\"stopped\":{}", optional(place), optional(stopped));
        let _ =
            write!(out, ",\"breakpoints\":{}", array(self.breakpoints.iter().map(u32::to_string)));
        let _ = write!(out, ",\"next\":{},\"last\":{}}}", self.next(), self.last());
        out
    }

    /// The instruction about to run, taken apart.
    fn next(&self) -> String {
        let cpu = &self.machine.cpu;
        let Some(word) = self.word(cpu.pc()) else { return "null".into() };
        let instr = decode(word);
        let text = instr.map_or("not an instruction".into(), |i| disassemble(i, cpu.pc()));
        let meaning =
            instr.map_or("Raises an illegal-instruction exception.".into(), |i| explain(i, cpu));
        let fields = fields(word).into_iter().map(|f| {
            let bits = (word >> f.low) & (u32::MAX >> (31 - (f.high - f.low)));
            let width = (f.high - f.low + 1) as usize;
            format!("{{\"name\":{},\"bits\":\"{bits:0width$b}\"}}", quote(f.name))
        });
        format!(
            "{{\"word\":{word},\"text\":{},\"meaning\":{},\"fields\":{}}}",
            quote(&text),
            quote(&meaning),
            array(fields)
        )
    }

    /// What the previous step changed.
    fn last(&self) -> String {
        let Some(step) = self.last else { return "null".into() };
        let write = step.write.map_or("null".into(), |(r, v)| format!("[{},{v}]", r.index()));
        let mem = step.mem.map_or("null".into(), |m| {
            format!(
                "{{\"addr\":{},\"bytes\":{},\"store\":{}}}",
                m.addr,
                m.width.bytes(),
                m.is_store
            )
        });
        let event = match (step.trap, step.interrupt) {
            (Some(trap), _) => Some(format!("{:?} exception", trap.cause)),
            (_, Some(interrupt)) => Some(format!("{interrupt:?} interrupt")),
            _ => None,
        };
        format!(
            "{{\"pc\":{},\"write\":{write},\"mem\":{mem},\"event\":{}}}",
            step.pc,
            optional(event)
        )
    }

    fn word(&self, addr: u32) -> Option<u32> {
        let b = self.machine.board.ram(addr, 4)?;
        Some(u32::from_le_bytes([b[0], b[1], b[2], b[3]]))
    }

    /// `count` instructions from `addr`, as `[[addr, word, text, label], ...]`.
    pub fn listing(&self, addr: u32, count: u32) -> String {
        let image = self.machine.image();
        let rows = (0..count).map_while(|i| {
            let addr = addr.checked_add(4 * i)?;
            let word = self.word(addr)?;
            let text = decode(word).map_or("-".into(), |i| disassemble(i, addr));
            let label = image.describe(addr).filter(|s| !s.contains('+'));
            Some(format!("[{addr},{word},{},{}]", quote(&text), optional(label)))
        });
        array(rows)
    }

    /// Raw memory. Empty unless all of it is RAM: reading a device could
    /// change its state.
    pub fn memory(&self, addr: u32, count: u32) -> &[u8] {
        self.machine.board.ram(addr, count as usize).unwrap_or(&[])
    }

    /// The address of a symbol, or of a number such as `0x80000000`.
    pub fn find(&self, text: &str) -> Option<u32> {
        let hex = text.strip_prefix("0x").unwrap_or(text);
        self.machine.image().symbol(text).or_else(|| u32::from_str_radix(hex, 16).ok())
    }
}

/// The built-in programs as `[[name, about], ...]`.
pub fn programs() -> String {
    array(BUILTINS.iter().map(|b| format!("[{},{}]", quote(b.name), quote(b.about))))
}

/// Measure a program. The request has one `name=value` per line: `program`,
/// `from` (a symbol), `timeline` (how many instructions to list), `skip` (how
/// many to pass over before that), and any setting that [`Config::set`] knows.
pub fn measure(request: &str) -> Result<String, String> {
    let mut design = Config::default();
    let (mut program, mut from, mut length, mut skip) = ("sum", None, 0, 0);
    for line in request.lines().filter(|l| !l.is_empty()) {
        let (name, value) = line.split_once('=').ok_or(format!("not name=value: {line}"))?;
        match name {
            "program" => program = value,
            "from" => from = Some(value),
            "timeline" => length = value.parse().map_err(|_| format!("not a number: {value}"))?,
            "skip" => skip = value.parse().map_err(|_| format!("not a number: {value}"))?,
            _ => design.set(name, value)?,
        }
    }
    let mut lab = Lab::new(design)?;
    let elf = builtin(program).ok_or(format!("no program named {program}"))?.elf;
    let image = Image::from_elf(elf).map_err(|e| e.to_string())?;
    let start = match from {
        Some(name) => Some(image.symbol(name).ok_or(format!("no symbol named {name}"))?),
        None => None,
    };
    let mut machine = Machine::new(image, RAM).map_err(|e| e.to_string())?;

    let mut measuring = start.is_none();
    let mut timeline = Vec::new();
    let stop = machine.run(Limits::steps(LAB_STEPS), |step, _| {
        measuring |= start == Some(step.pc);
        if !measuring {
            return;
        }
        let timing = lab.observe(step);
        if let (Some(t), Some(instr)) = (timing, step.instr) {
            if skip > 0 {
                skip -= 1;
            } else if timeline.len() < length.min(MAX_TIMELINE) {
                timeline.push(format!(
                    "[{},{},{},{},{},{},{}]",
                    step.pc,
                    quote(&disassemble(instr, step.pc)),
                    t.fetch,
                    t.decode,
                    t.execute,
                    t.memory,
                    t.write_back
                ));
            }
        }
    });
    let report = lab.report().to_json(stop == Stop::Exited(0));
    Ok(format!("{{\"report\":{report},\"timeline\":{}}}", array(timeline.into_iter())))
}

fn array(items: impl Iterator<Item = String>) -> String {
    format!("[{}]", items.collect::<Vec<_>>().join(","))
}

fn optional(text: Option<String>) -> String {
    text.map_or("null".into(), |t| quote(&t))
}

/// A JSON string.
pub fn quote(text: &str) -> String {
    let mut out = String::from("\"");
    for c in text.chars() {
        match c {
            '"' | '\\' => {
                out.push('\\');
                out.push(c);
            }
            c if c < ' ' => {
                let _ = write!(out, "\\u{:04x}", c as u32);
            }
            c => out.push(c),
        }
    }
    out.push('"');
    out
}
