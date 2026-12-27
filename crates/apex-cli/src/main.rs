//! `apex`: run, trace and debug guest programs from a terminal.

mod console;
mod debugger;
mod lab;
mod show;

use apex_cpu::decode;
use apex_machine::{Image, Limits, Machine, Stop, RAM_BASE};
use std::io::{BufWriter, Write};
use std::process::ExitCode;
use std::time::Instant;

/// Built from guest/kernel by scripts/kernel.py.
const APEX_OS: &[u8] = include_bytes!("../../../guest/prebuilt/apex-os.elf");

const USAGE: &str = "\
apex - the APEX Core RISC-V computer

usage:
  apex os                       start APEX OS and its shell
  apex demo                     run a three-instruction program, explained
  apex run <program> [options]  run a guest program
  apex console <program>        run a program and type to it, in real time
  apex debug <program>          step through a program interactively
  apex dis <program>            list a program's instructions
  apex lab <program> [options]  measure it on a modelled hardware design

options for run:
  --max <n>          stop after n instructions (default 100000000)
  --input <file>     what the guest reads from its console
  --ram <MiB>        guest memory size, 1 to 1024 (default 16)
  --trace <n>        print the first n instructions as they execute
  --regs             print the registers at the end
  --stats            print instruction count and host speed
  --state-log <file> write pc and registers before every instruction

options for lab (the values shown are the defaults):
  --icache 4k:32:2           size:line:ways, or none for a perfect memory;
  --dcache 4k:32:2             add :fifo or :through to change the policy
  --miss 20                  extra cycles to reach memory
  --predictor two-bit:256    or not-taken, taken, backward, one-bit:<entries>
  --multiply 3 --divide 20   cycles in the execute stage
  --no-forwarding            results must go through the registers
  --from <symbol|address>    start measuring there, for example at main
  --timeline <n>             draw the first n instructions, at most 60
  --json                     machine-readable result
  --accesses <file>          write every load and store: r or w, address, bytes
  --max <n>, --input <file>  as for run

A program is an ELF file, or the word os for the built-in APEX OS. A file ending
in .bin is loaded as raw instructions at the start of RAM. What the guest prints
goes to standard output; messages from apex itself go to standard error.
";

struct Options {
    max: u64,
    input: Option<String>,
    ram_mib: usize,
    trace: u64,
    regs: bool,
    stats: bool,
    state_log: Option<String>,
}

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let args: Vec<&str> = args.iter().map(String::as_str).collect();
    let result = match args.as_slice() {
        ["os"] => load("os", 16).and_then(console::run),
        ["demo"] => demo(),
        ["run", program, options @ ..] => parse_options(options).and_then(|o| run(program, &o)),
        ["console", program] => load(program, 16).and_then(console::run),
        ["debug", program] => load(program, 16).and_then(debugger::run),
        ["lab", program, options @ ..] => lab::run(program, options),
        ["dis", program] => load(program, 16).map(|m| dis(&m)),
        [] | ["help" | "--help" | "-h"] => {
            print!("{USAGE}");
            Ok(ExitCode::SUCCESS)
        }
        _ => Err(format!("cannot understand: apex {}\n\n{USAGE}", args.join(" "))),
    };
    result.unwrap_or_else(|message| {
        eprintln!("apex: {message}");
        ExitCode::from(2)
    })
}

fn parse_options(args: &[&str]) -> Result<Options, String> {
    let mut o = Options {
        max: 100_000_000,
        input: None,
        ram_mib: 16,
        trace: 0,
        regs: false,
        stats: false,
        state_log: None,
    };
    let mut args = args.iter();
    while let Some(&arg) = args.next() {
        let mut value = || args.next().copied().ok_or(format!("{arg} needs a value"));
        let number = |v: &str| v.parse::<u64>().map_err(|_| format!("{arg}: not a number: {v}"));
        match arg {
            "--max" => o.max = number(value()?)?,
            "--trace" => o.trace = number(value()?)?,
            "--input" => o.input = Some(value()?.to_string()),
            "--ram" => {
                o.ram_mib = match number(value()?)? {
                    n @ 1..=1024 => n as usize,
                    n => return Err(format!("--ram must be from 1 to 1024, not {n}")),
                }
            }
            "--regs" => o.regs = true,
            "--stats" => o.stats = true,
            "--state-log" => o.state_log = Some(value()?.to_string()),
            _ => return Err(format!("unknown option {arg}")),
        }
    }
    Ok(o)
}

fn load(path: &str, ram_mib: usize) -> Result<Machine, String> {
    let file = match path {
        "os" => APEX_OS.to_vec(),
        _ => std::fs::read(path).map_err(|e| format!("{path}: {e}"))?,
    };
    let image =
        if path.ends_with(".bin") { Ok(Image::from_raw(file)) } else { Image::from_elf(&file) };
    image.and_then(|i| Machine::new(i, ram_mib << 20)).map_err(|e| format!("{path}: {e}"))
}

fn run(program: &str, options: &Options) -> Result<ExitCode, String> {
    let mut machine = load(program, options.ram_mib)?;
    if let Some(path) = &options.input {
        let input = std::fs::read(path).map_err(|e| format!("{path}: {e}"))?;
        machine.board.uart.push_input(&input);
    }
    let mut executed = 0u64;
    let start = Instant::now();

    let stop = if let Some(path) = &options.state_log {
        let file = std::fs::File::create(path).map_err(|e| format!("{path}: {e}"))?;
        let mut log = BufWriter::new(file);
        let mut stop = Stop::Budget;
        while executed < options.max {
            let before = machine.cpu.clone();
            // Taking an interrupt is a step but not an instruction.
            if machine.step().interrupt.is_none() {
                show::state_line(&mut log, &before).map_err(|e| format!("{path}: {e}"))?;
            }
            executed += 1;
            if let Some(reason) = machine.stopped() {
                stop = reason;
                break;
            }
        }
        log.flush().map_err(|e| format!("{path}: {e}"))?;
        show::console(&mut machine);
        stop
    } else {
        let image = machine.image().clone();
        loop {
            // In slices, so that output appears while the guest is running.
            let slice = Limits::steps((options.max - executed).min(1_000_000));
            let stop = machine.run(slice, |step| {
                if executed < options.trace {
                    eprintln!("{}", show::step(step, &image));
                }
                executed += 1;
            });
            show::console(&mut machine);
            if stop != Stop::Budget || executed == options.max {
                break stop;
            }
        }
    };

    let elapsed = start.elapsed().as_secs_f64();
    if options.regs {
        eprint!("{}", show::registers(&machine.cpu));
    }
    eprintln!("{stop}");
    if options.stats {
        eprintln!(
            "{executed} instructions in {elapsed:.3} s of host time ({:.1} million per second)",
            executed as f64 / elapsed / 1e6
        );
    }
    Ok(match stop {
        Stop::Exited(0) => ExitCode::SUCCESS,
        _ => ExitCode::FAILURE,
    })
}

fn dis(machine: &Machine) -> ExitCode {
    let image = machine.image();
    for segment in &image.segments {
        for (i, bytes) in segment.data.as_chunks::<4>().0.iter().enumerate() {
            let addr = segment.addr.wrapping_add(4 * i as u32);
            let word = u32::from_le_bytes(*bytes);
            for (_, name) in image.symbols.iter().filter(|(a, _)| *a == addr) {
                show::line(&format!("{name}:"));
            }
            show::line(&format!("  {}", show::instruction(addr, word)));
        }
    }
    ExitCode::SUCCESS
}

/// 5 + 7, the way the processor sees it.
fn demo() -> Result<ExitCode, String> {
    let program: [u32; 3] = [
        0x0050_0093, // addi x1, x0, 5
        0x0070_0113, // addi x2, x0, 7
        0x0020_81b3, // add  x3, x1, x2
    ];
    let bytes = program.iter().flat_map(|w| w.to_le_bytes()).collect();
    let mut machine = Machine::new(Image::from_raw(bytes), 1 << 20).map_err(|e| e.to_string())?;
    let image = machine.image().clone();

    println!("Three instructions sit in memory at {RAM_BASE:#010x}:\n");
    for (i, word) in program.iter().enumerate() {
        println!("  {}", show::instruction(RAM_BASE + 4 * i as u32, *word));
    }
    println!("\nThe processor fetches, decodes and executes each one:\n");
    for word in program {
        println!("  {word:032b}  the 32 bits fetched");
        println!("  {:?}", decode(word).expect("the demo program is valid"));
        println!("  {}\n", show::step(&machine.step(), &image));
    }
    print!("{}", show::registers(&machine.cpu));
    Ok(ExitCode::SUCCESS)
}
