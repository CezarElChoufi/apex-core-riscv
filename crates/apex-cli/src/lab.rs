//! `apex lab`: run a program and measure it on a modelled design.

use crate::{load, show};
use apex_archlab::{
    CacheConfig, CacheStats, Cause, Config, Lab, PredictorKind, Replacement, Report, Timing,
    WritePolicy,
};
use apex_cpu::Step;
use apex_machine::{Image, Limits, Stop, RAM_BASE};
use std::io::{BufWriter, Write};
use std::process::ExitCode;

const MAX_TIMELINE: usize = 60;

struct Options {
    design: Config,
    from: Option<String>,
    timeline: usize,
    json: bool,
    max: u64,
    input: Option<String>,
    accesses: Option<String>,
}

pub fn run(program: &str, args: &[&str]) -> Result<ExitCode, String> {
    let options = parse(args)?;
    let mut lab = Lab::new(options.design)?;
    let mut machine = load(program, 16)?;
    if let Some(path) = &options.input {
        let input = std::fs::read(path).map_err(|e| format!("{path}: {e}"))?;
        machine.board.uart.push_input(&input);
    }
    let start = match &options.from {
        Some(place) => Some(place_of(place, machine.image())?),
        None => None,
    };

    let mut log = match &options.accesses {
        Some(path) => {
            let file = std::fs::File::create(path).map_err(|e| format!("{path}: {e}"))?;
            Some(BufWriter::new(file))
        }
        None => None,
    };
    let mut written = Ok(());

    let mut measuring = start.is_none();
    let mut timeline: Vec<(Step, Option<Timing>)> = Vec::new();
    let mut executed = 0;
    let stop = loop {
        let slice = Limits::steps((options.max - executed).min(1_000_000));
        let stop = machine.run(slice, |step| {
            executed += 1;
            measuring |= start == Some(step.pc);
            if measuring {
                let timing = lab.observe(step);
                if let (Some(log), Some(m)) = (&mut log, step.mem.filter(|m| m.addr >= RAM_BASE)) {
                    let kind = if m.is_store { 'w' } else { 'r' };
                    let line = writeln!(log, "{kind} {:x} {}", m.addr, m.width.bytes());
                    written = std::mem::replace(&mut written, Ok(())).and(line);
                }
                if timeline.len() < options.timeline {
                    timeline.push((*step, timing));
                }
            }
        });
        // In JSON mode, standard output is for the result alone.
        let text = machine.board.uart.take_output();
        if !options.json {
            show::terminal(&text);
        }
        if stop != Stop::Budget || executed == options.max {
            break stop;
        }
    };

    if let Some(log) = &mut log {
        written.and(log.flush()).map_err(|e| format!("writing the accesses: {e}"))?;
    }

    let report = lab.report();
    if options.json {
        println!("{}", json(&report, stop));
    } else {
        println!("[{stop}]\n");
        if !timeline.is_empty() {
            println!("{}", draw(&timeline));
        }
        print!("{}", describe(lab.config(), &report));
    }
    Ok(if stop == Stop::Exited(0) { ExitCode::SUCCESS } else { ExitCode::FAILURE })
}

/// A symbol such as `main`, or an address such as `0x80000588`.
fn place_of(text: &str, image: &Image) -> Result<u32, String> {
    let hex = text.strip_prefix("0x").and_then(|hex| u32::from_str_radix(hex, 16).ok());
    image.symbol(text).or(hex).ok_or(format!("no symbol or address {text}"))
}

// ---- Options ---------------------------------------------------------------

fn parse(args: &[&str]) -> Result<Options, String> {
    let mut o = Options {
        design: Config::default(),
        from: None,
        timeline: 0,
        json: false,
        max: 100_000_000,
        input: None,
        accesses: None,
    };
    let mut args = args.iter();
    while let Some(&arg) = args.next() {
        let mut value = || args.next().copied().ok_or(format!("{arg} needs a value"));
        match arg {
            "--icache" => o.design.icache = cache(value()?)?,
            "--dcache" => o.design.dcache = cache(value()?)?,
            "--miss" => o.design.miss_penalty = number(value()?)?,
            "--predictor" => o.design.predictor = predictor(value()?)?,
            "--multiply" => o.design.multiply = number(value()?)?,
            "--divide" => o.design.divide = number(value()?)?,
            "--no-forwarding" => o.design.forwarding = false,
            "--from" => o.from = Some(value()?.to_string()),
            "--timeline" => o.timeline = (number(value()?)? as usize).min(MAX_TIMELINE),
            "--json" => o.json = true,
            "--max" => o.max = number(value()?)?.into(),
            "--input" => o.input = Some(value()?.to_string()),
            "--accesses" => o.accesses = Some(value()?.to_string()),
            _ => return Err(format!("unknown option {arg}")),
        }
    }
    Ok(o)
}

/// A number, optionally with k for 1024.
fn number(text: &str) -> Result<u32, String> {
    let (digits, factor) = match text.strip_suffix(['k', 'K']) {
        Some(digits) => (digits, 1024),
        None => (text, 1),
    };
    let n = digits.parse::<u32>().ok().and_then(|n| n.checked_mul(factor));
    n.ok_or(format!("not a suitable number: {text}"))
}

fn cache(text: &str) -> Result<Option<CacheConfig>, String> {
    if text == "none" {
        return Ok(None);
    }
    let parts: Vec<&str> = text.split(':').collect();
    let [size, line, ways, policies @ ..] = parts.as_slice() else {
        return Err(format!("a cache is written size:line:ways, not {text}"));
    };
    let mut config = CacheConfig {
        size: number(size)?,
        line: number(line)?,
        ways: number(ways)?,
        replacement: Replacement::Lru,
        write: WritePolicy::Back,
    };
    for policy in policies {
        match *policy {
            "lru" => config.replacement = Replacement::Lru,
            "fifo" => config.replacement = Replacement::Fifo,
            "back" => config.write = WritePolicy::Back,
            "through" => config.write = WritePolicy::Through,
            _ => return Err(format!("unknown cache policy {policy}")),
        }
    }
    Ok(Some(config))
}

fn predictor(text: &str) -> Result<PredictorKind, String> {
    let (name, entries) = match text.split_once(':') {
        Some((name, n)) => (name, number(n)?),
        None => (text, 256),
    };
    Ok(match name {
        "not-taken" => PredictorKind::NotTaken,
        "taken" => PredictorKind::Taken,
        "backward" => PredictorKind::Backward,
        "one-bit" => PredictorKind::OneBit { entries },
        "two-bit" => PredictorKind::TwoBit { entries },
        _ => return Err(format!("unknown predictor {name}")),
    })
}

// ---- Results ---------------------------------------------------------------

/// 1234567 as 1,234,567.
fn grouped(n: u64) -> String {
    let digits = n.to_string();
    let mut out = String::new();
    for (i, d) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i).is_multiple_of(3) {
            out.push(',');
        }
        out.push(d);
    }
    out
}

fn percent(part: u64, whole: u64) -> String {
    if whole == 0 {
        return "-".into();
    }
    format!("{:.1}%", 100.0 * part as f64 / whole as f64)
}

fn describe_cache(config: Option<CacheConfig>, writes: bool) -> String {
    let Some(c) = config else { return "none; memory answers in one cycle".into() };
    let shape = match c.ways {
        1 => "direct-mapped".into(),
        w if w == c.size / c.line => "fully associative".into(),
        w => format!("{w}-way"),
    };
    let write = match c.write {
        WritePolicy::Back => ", write-back",
        WritePolicy::Through => ", write-through",
    };
    let (replacement, write) = (format!("{:?}", c.replacement), if writes { write } else { "" });
    format!(
        "{} bytes, {}-byte lines, {shape}, {}{write}",
        c.size,
        c.line,
        replacement.to_uppercase()
    )
}

fn describe(design: &Config, r: &Report) -> String {
    let mut out = String::from("Design\n");
    let mut row = |name: &str, text: String| out.push_str(&format!("  {name:<22}{text}\n"));
    row("instruction cache", describe_cache(design.icache, false));
    row("data cache", describe_cache(design.dcache, true));
    row("memory", format!("{} extra cycles", design.miss_penalty));
    row("forwarding", if design.forwarding { "yes" } else { "no" }.into());
    let prediction = match design.predictor {
        PredictorKind::NotTaken => "never taken".into(),
        PredictorKind::Taken => "always taken".into(),
        PredictorKind::Backward => "taken if backward".into(),
        PredictorKind::OneBit { entries } => format!("one bit, {entries} entries"),
        PredictorKind::TwoBit { entries } => format!("two bits, {entries} entries"),
    };
    row("branch prediction", prediction);
    row("multiply, divide", format!("{} and {} cycles", design.multiply, design.divide));

    let per_instruction = r.cpi().map_or("-".into(), |cpi| format!("{cpi:.3} per instruction"));
    out.push_str("\nResult\n");
    let mut row = |name: &str, n: u64, note: String| {
        out.push_str(format!("  {name:<22}{:>13}  {note}", grouped(n)).trim_end());
        out.push('\n');
    };
    row("instructions", r.instructions, String::new());
    row("cycles", r.cycles, per_instruction);
    for (cause, name) in Cause::ALL.iter().zip([
        "  waiting for a result",
        "  wrong path fetched",
        "  instruction memory",
        "  data memory",
        "  multiply, divide",
    ]) {
        let lost = r.lost[*cause as usize];
        row(name, lost, percent(lost, r.cycles));
    }
    row("branches", r.branches, format!("{} taken", percent(r.taken, r.branches)));
    row("  guessed wrong", r.mispredicted, percent(r.mispredicted, r.branches));
    for (name, stats) in [("instruction fetches", r.icache), ("loads and stores", r.dcache)] {
        let Some(s) = stats else { continue };
        row(name, s.accesses(), String::new());
        row("  misses", s.misses(), percent(s.misses(), s.accesses()));
        row("  bytes moved", s.traffic, format!("{} lines written back", grouped(s.writebacks)));
    }
    if r.device_accesses + r.exceptions + r.interrupts > 0 {
        row("device accesses", r.device_accesses, String::new());
        row("exceptions", r.exceptions, String::new());
        row("interrupts", r.interrupts, String::new());
    }
    out
}

fn json(r: &Report, stop: Stop) -> String {
    let cache = |stats: Option<CacheStats>| {
        stats.map_or("null".into(), |s| {
            format!(
                "{{\"reads\":{},\"read_misses\":{},\"writes\":{},\"write_misses\":{},\
                 \"evictions\":{},\"writebacks\":{},\"traffic\":{}}}",
                s.reads,
                s.read_misses,
                s.writes,
                s.write_misses,
                s.evictions,
                s.writebacks,
                s.traffic
            )
        })
    };
    let lost = |cause: Cause| r.lost[cause as usize];
    format!(
        "{{\"finished\":{},\"instructions\":{},\"cycles\":{},\"lost\":{{\"data\":{},\"control\":{},\
         \"fetch\":{},\"memory\":{},\"execute\":{}}},\"branches\":{},\"taken\":{},\
         \"mispredicted\":{},\"device_accesses\":{},\"exceptions\":{},\"interrupts\":{},\
         \"icache\":{},\"dcache\":{}}}",
        stop == Stop::Exited(0),
        r.instructions,
        r.cycles,
        lost(Cause::Data),
        lost(Cause::Control),
        lost(Cause::Fetch),
        lost(Cause::Memory),
        lost(Cause::Execute),
        r.branches,
        r.taken,
        r.mispredicted,
        r.device_accesses,
        r.exceptions,
        r.interrupts,
        cache(r.icache),
        cache(r.dcache),
    )
}

/// The classic pipeline diagram: one row per instruction, one column per
/// cycle. Dots mean that an instruction has to stay where it is.
fn draw(timeline: &[(Step, Option<Timing>)]) -> String {
    let Some(first) = timeline.iter().find_map(|(_, t)| t.map(|t| t.fetch)) else {
        return String::new();
    };
    let last = timeline.iter().filter_map(|(_, t)| t.map(|t| t.write_back)).max().unwrap_or(first);
    let mut out = format!("{:<36}", "cycle");
    for cycle in first..=last {
        out.push_str(&format!("{:<4}", cycle % 1000));
    }
    for (step, timing) in timeline {
        out.push('\n');
        let Some(t) = timing else {
            out.push_str("-- interrupt --");
            continue;
        };
        let text = step.instr.map_or("(fault)".into(), |i| apex_cpu::disassemble(i, step.pc));
        out.push_str(&format!("{:08x}  {text:<26.25}", step.pc));
        out.push_str(&"    ".repeat((t.fetch - first) as usize));
        let entered = [t.fetch, t.decode, t.execute, t.memory, t.write_back, t.write_back + 1];
        for (stage, name) in ["IF", "ID", "EX", "MEM", "WB"].iter().enumerate() {
            out.push_str(&format!("{name:<4}"));
            out.push_str(&"..  ".repeat((entered[stage + 1] - entered[stage] - 1) as usize));
        }
        out.truncate(out.trim_end().len());
    }
    out.push('\n');
    out
}
