//! Connecting the models to a running program.

use crate::{Cache, CacheConfig, CacheStats, Op, Pipeline, Predictor, PredictorKind};
use crate::{Redirect, Replacement, Timing, WritePolicy};
use apex_cpu::{CsrSource, Instr, MulOp, Reg, Step};
use apex_machine::RAM_BASE;

/// One hardware design.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Config {
    /// `None` is a perfect memory that always answers in one cycle.
    pub icache: Option<CacheConfig>,
    pub dcache: Option<CacheConfig>,
    /// Extra cycles to get a line from memory, or to reach a device.
    pub miss_penalty: u32,
    pub forwarding: bool,
    pub predictor: PredictorKind,
    /// Cycles a multiplication and a division spend in EX.
    pub multiply: u32,
    pub divide: u32,
}

impl Default for Config {
    /// Roughly a small embedded processor.
    fn default() -> Config {
        let cache = CacheConfig {
            size: 4096,
            line: 32,
            ways: 2,
            replacement: Replacement::Lru,
            write: WritePolicy::Back,
        };
        Config {
            icache: Some(cache),
            dcache: Some(cache),
            miss_penalty: 20,
            forwarding: true,
            predictor: PredictorKind::TwoBit { entries: 256 },
            multiply: 3,
            divide: 20,
        }
    }
}

/// Everything measured so far. All numbers describe the modelled design, not
/// the computer the model runs on.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Report {
    /// Instructions that completed.
    pub instructions: u64,
    /// Instructions that caused an exception instead.
    pub exceptions: u64,
    pub interrupts: u64,
    pub cycles: u64,
    /// Lost cycles, in the order of [`crate::Cause::ALL`].
    pub lost: [u64; 5],
    pub icache: Option<CacheStats>,
    pub dcache: Option<CacheStats>,
    /// Loads and stores that went to a device instead of memory.
    pub device_accesses: u64,
    pub branches: u64,
    pub taken: u64,
    pub mispredicted: u64,
}

impl Report {
    /// Cycles per completed instruction. `None` if there were none.
    pub fn cpi(&self) -> Option<f64> {
        (self.instructions > 0).then(|| self.cycles as f64 / self.instructions as f64)
    }

    /// Share of conditional branches guessed correctly.
    pub fn accuracy(&self) -> Option<f64> {
        (self.branches > 0).then(|| 1.0 - self.mispredicted as f64 / self.branches as f64)
    }
}

#[derive(Clone, Debug)]
pub struct Lab {
    config: Config,
    icache: Option<Cache>,
    dcache: Option<Cache>,
    predictor: Predictor,
    pipeline: Pipeline,
    report: Report,
}

impl Lab {
    pub fn new(config: Config) -> Result<Lab, String> {
        for (what, cycles) in [("multiply", config.multiply), ("divide", config.divide)] {
            if !(1..=1000).contains(&cycles) {
                return Err(format!("{what} must take from 1 to 1000 cycles, not {cycles}"));
            }
        }
        if config.miss_penalty > 100_000 {
            return Err(format!(
                "miss penalty must be at most 100000, not {}",
                config.miss_penalty
            ));
        }
        Ok(Lab {
            config,
            icache: config.icache.map(Cache::new).transpose()?,
            dcache: config.dcache.map(Cache::new).transpose()?,
            predictor: Predictor::new(config.predictor)?,
            pipeline: Pipeline::new(config.forwarding),
            report: Report::default(),
        })
    }

    pub fn config(&self) -> &Config {
        &self.config
    }

    pub fn report(&self) -> Report {
        Report {
            cycles: self.pipeline.cycles(),
            lost: self.pipeline.lost(),
            icache: self.icache.as_ref().map(|c| *c.stats()),
            dcache: self.dcache.as_ref().map(|c| *c.stats()),
            ..self.report
        }
    }

    /// Account for one step of the program. Returns when the instruction was
    /// where, or `None` if the step was an interrupt.
    pub fn observe(&mut self, step: &Step) -> Option<Timing> {
        if step.interrupt.is_some() {
            self.report.interrupts += 1;
            self.pipeline.interrupt();
            return None;
        }
        let (sources, execute) = step.instr.map_or(([Reg::ZERO; 2], 1), |i| self.needs(i));
        let op = Op {
            sources,
            dest: step.write.map_or(Reg::ZERO, |(rd, _)| rd),
            is_load: step.mem.is_some_and(|m| !m.is_store),
            fetch: 1 + self.fetch_delay(step),
            execute,
            memory: 1 + self.memory_delay(step),
            redirect: self.redirect(step),
        };
        match step.trap {
            None => self.report.instructions += 1,
            Some(_) => self.report.exceptions += 1,
        }
        Some(self.pipeline.push(&op))
    }

    /// Registers an instruction reads and how long it executes.
    fn needs(&self, instr: Instr) -> ([Reg; 2], u32) {
        const NONE: Reg = Reg::ZERO;
        match instr {
            Instr::Lui { .. } | Instr::Auipc { .. } | Instr::Jal { .. } => ([NONE; 2], 1),
            Instr::Jalr { rs1, .. } | Instr::Load { rs1, .. } | Instr::OpImm { rs1, .. } => {
                ([rs1, NONE], 1)
            }
            Instr::Branch { rs1, rs2, .. }
            | Instr::Store { rs1, rs2, .. }
            | Instr::Op { rs1, rs2, .. } => ([rs1, rs2], 1),
            Instr::MulDiv { op, rs1, rs2, .. } => {
                let cycles = match op {
                    MulOp::Mul | MulOp::Mulh | MulOp::Mulhsu | MulOp::Mulhu => self.config.multiply,
                    MulOp::Div | MulOp::Divu | MulOp::Rem | MulOp::Remu => self.config.divide,
                };
                ([rs1, rs2], cycles)
            }
            Instr::Csr { src: CsrSource::Reg(rs1), .. } => ([rs1, NONE], 1),
            Instr::Csr { src: CsrSource::Imm(_), .. } => ([NONE; 2], 1),
            Instr::Fence
            | Instr::FenceI
            | Instr::Ecall
            | Instr::Ebreak
            | Instr::Mret
            | Instr::Wfi => ([NONE; 2], 1),
        }
    }

    fn fetch_delay(&mut self, step: &Step) -> u32 {
        let Some(cache) = &mut self.icache else { return 0 };
        // Nothing arrives from an address where there is no memory.
        if step.word.is_some() && cache.read(step.pc).filled {
            self.config.miss_penalty
        } else {
            0
        }
    }

    fn memory_delay(&mut self, step: &Step) -> u32 {
        let Some(access) = step.mem else { return 0 };
        if access.addr < RAM_BASE {
            // Device registers change by themselves and must not be cached.
            self.report.device_accesses += 1;
            return self.config.miss_penalty;
        }
        let Some(cache) = &mut self.dcache else { return 0 };
        let outcome = if access.is_store {
            cache.write(access.addr, access.width.bytes())
        } else {
            cache.read(access.addr)
        };
        if outcome.filled {
            self.config.miss_penalty
        } else {
            0
        }
    }

    fn redirect(&mut self, step: &Step) -> Redirect {
        if step.trap.is_some() {
            return Redirect::Memory;
        }
        match step.instr {
            Some(Instr::Jal { .. }) => Redirect::Decode,
            Some(Instr::Jalr { .. } | Instr::Mret) => Redirect::Execute,
            Some(Instr::Branch { offset, .. }) => {
                let predicted = self.predictor.predict(step.pc, offset);
                let taken = step.next_pc != step.pc.wrapping_add(4);
                self.predictor.update(step.pc, taken);
                self.report.branches += 1;
                self.report.taken += u64::from(taken);
                self.report.mispredicted += u64::from(predicted != taken);
                match (predicted, taken) {
                    (false, false) => Redirect::None,
                    (true, true) => Redirect::Decode,
                    _ => Redirect::Execute,
                }
            }
            _ => Redirect::None,
        }
    }
}
