//! Processor state and instruction execution.

use crate::csr::Csrs;
use crate::isa::{decode, AluOp, BranchOp, CsrOp, CsrSource, Instr, LoadOp, MulOp, Reg};
use crate::{Bus, Width};

/// Reasons an instruction can fail to complete, with their standard codes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u32)]
pub enum Exception {
    InstructionMisaligned = 0,
    InstructionAccessFault = 1,
    IllegalInstruction = 2,
    Breakpoint = 3,
    LoadMisaligned = 4,
    LoadAccessFault = 5,
    StoreMisaligned = 6,
    StoreAccessFault = 7,
    EnvironmentCall = 11,
}

/// Requests from devices, with their standard codes. They arrive between
/// instructions and have nothing to do with the instruction they interrupt.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u32)]
pub enum Interrupt {
    Software = 3,
    Timer = 7,
}

/// An exception plus the detail the guest finds in `mtval`: the offending
/// address, or the instruction word for an illegal instruction.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Trap {
    pub cause: Exception,
    pub value: u32,
}

impl Trap {
    const fn new(cause: Exception, value: u32) -> Trap {
        Trap { cause, value }
    }
}

/// One data access made by a load or store.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct MemAccess {
    pub addr: u32,
    pub width: Width,
    /// The value read (after extension) or the register value written.
    pub value: u32,
    pub is_store: bool,
}

/// Everything one call to [`Cpu::step`] did.
///
/// Debuggers, traces and the timing models are all driven by this record, so
/// none of them has to re-implement the instruction set.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Step {
    pub pc: u32,
    /// Set if this step took an interrupt instead of running an instruction.
    pub interrupt: Option<Interrupt>,
    /// `None` if nothing was fetched: the fetch failed or was interrupted.
    pub word: Option<u32>,
    /// `None` if the word was not a valid instruction.
    pub instr: Option<Instr>,
    /// The register changed, and its new value. Never `x0`.
    pub write: Option<(Reg, u32)>,
    pub mem: Option<MemAccess>,
    pub trap: Option<Trap>,
    pub next_pc: u32,
}

/// What a successful instruction wants to change.
struct Effect {
    write: Option<(Reg, u32)>,
    mem: Option<MemAccess>,
    next_pc: u32,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Cpu {
    x: [u32; 32],
    pc: u32,
    csr: Csrs,
}

impl Cpu {
    /// A processor in its reset state, about to execute at `pc`.
    pub fn new(pc: u32) -> Cpu {
        Cpu { x: [0; 32], pc, csr: Csrs::default() }
    }

    pub fn pc(&self) -> u32 {
        self.pc
    }

    pub fn reg(&self, r: Reg) -> u32 {
        self.x[r.index()]
    }

    /// All registers, `x0` first.
    pub fn regs(&self) -> &[u32; 32] {
        &self.x
    }

    /// Writes to `x0` are discarded: it reads as zero forever.
    pub fn set_reg(&mut self, r: Reg, value: u32) {
        if r != Reg::ZERO {
            self.x[r.index()] = value;
        }
    }

    pub fn csrs(&self) -> &Csrs {
        &self.csr
    }

    /// Tell the processor which interrupt lines are on. Devices keep a line on
    /// until the guest deals with its cause.
    pub fn set_interrupt_lines(&mut self, software: bool, timer: bool) {
        self.csr.set_interrupt_lines(software, timer);
    }

    /// Execute one instruction, or take one interrupt or exception.
    pub fn step<B: Bus + ?Sized>(&mut self, bus: &mut B) -> Step {
        let pc = self.pc;
        let mut step = Step {
            pc,
            interrupt: None,
            word: None,
            instr: None,
            write: None,
            mem: None,
            trap: None,
            next_pc: pc,
        };

        if let Some(interrupt) = self.csr.interrupt_to_take() {
            self.pc = self.csr.enter_interrupt(interrupt, pc);
            self.csr.tick(false);
            step.interrupt = Some(interrupt);
            step.next_pc = self.pc;
            return step;
        }

        let outcome = match bus.fetch(pc) {
            Err(_) => Err(Trap::new(Exception::InstructionAccessFault, pc)),
            Ok(word) => {
                step.word = Some(word);
                step.instr = decode(word);
                match step.instr {
                    None => Err(Trap::new(Exception::IllegalInstruction, word)),
                    Some(instr) => self.execute(instr, word, bus),
                }
            }
        };

        // Registers and the PC change only here, after the instruction is
        // known to have succeeded. A trapping instruction therefore leaves no
        // half-finished work behind.
        match outcome {
            Ok(effect) => {
                if let Some((rd, value)) = effect.write {
                    self.set_reg(rd, value);
                    step.write = effect.write.filter(|(rd, _)| *rd != Reg::ZERO);
                }
                step.mem = effect.mem;
                self.pc = effect.next_pc;
            }
            Err(trap) => {
                step.trap = Some(trap);
                self.pc = self.csr.enter_trap(trap.cause as u32, pc, trap.value);
            }
        }
        self.csr.tick(step.trap.is_none());
        step.next_pc = self.pc;
        step
    }

    fn execute<B: Bus + ?Sized>(
        &mut self,
        instr: Instr,
        word: u32,
        bus: &mut B,
    ) -> Result<Effect, Trap> {
        let pc = self.pc;
        let mut fx = Effect { write: None, mem: None, next_pc: pc.wrapping_add(4) };

        match instr {
            Instr::Lui { rd, imm } => fx.write = Some((rd, imm)),
            Instr::Auipc { rd, imm } => fx.write = Some((rd, pc.wrapping_add(imm))),
            Instr::OpImm { op, rd, rs1, imm } => fx.write = Some((rd, alu(op, self.reg(rs1), imm))),
            Instr::Op { op, rd, rs1, rs2 } => {
                fx.write = Some((rd, alu(op, self.reg(rs1), self.reg(rs2))));
            }
            Instr::MulDiv { op, rd, rs1, rs2 } => {
                fx.write = Some((rd, muldiv(op, self.reg(rs1), self.reg(rs2))));
            }

            Instr::Jal { rd, offset } => {
                fx.write = Some((rd, fx.next_pc));
                fx.next_pc = jump_target(pc.wrapping_add(offset))?;
            }
            Instr::Jalr { rd, rs1, offset } => {
                fx.write = Some((rd, fx.next_pc));
                // The lowest bit of the computed address is always cleared.
                fx.next_pc = jump_target(self.reg(rs1).wrapping_add(offset) & !1)?;
            }
            Instr::Branch { op, rs1, rs2, offset } => {
                if branch_taken(op, self.reg(rs1), self.reg(rs2)) {
                    fx.next_pc = jump_target(pc.wrapping_add(offset))?;
                }
            }

            Instr::Load { op, rd, rs1, offset } => {
                let addr = self.reg(rs1).wrapping_add(offset);
                let width = match op {
                    LoadOp::Byte | LoadOp::ByteUnsigned => Width::Byte,
                    LoadOp::Half | LoadOp::HalfUnsigned => Width::Half,
                    LoadOp::Word => Width::Word,
                };
                if addr % width.bytes() != 0 {
                    return Err(Trap::new(Exception::LoadMisaligned, addr));
                }
                let raw = bus
                    .load(addr, width)
                    .map_err(|_| Trap::new(Exception::LoadAccessFault, addr))?;
                let value = match op {
                    LoadOp::Byte => raw as u8 as i8 as u32,
                    LoadOp::Half => raw as u16 as i16 as u32,
                    _ => raw,
                };
                fx.write = Some((rd, value));
                fx.mem = Some(MemAccess { addr, width, value, is_store: false });
            }
            Instr::Store { width, rs1, rs2, offset } => {
                let addr = self.reg(rs1).wrapping_add(offset);
                if addr % width.bytes() != 0 {
                    return Err(Trap::new(Exception::StoreMisaligned, addr));
                }
                let value = self.reg(rs2);
                bus.store(addr, width, value)
                    .map_err(|_| Trap::new(Exception::StoreAccessFault, addr))?;
                fx.mem = Some(MemAccess { addr, width, value, is_store: true });
            }

            // One processor, executing in order, with no instruction cache:
            // memory is always up to date, so there is nothing to wait for.
            Instr::Fence | Instr::FenceI => {}
            // The specification allows WFI to return immediately. The machine
            // around the processor may use the pause to skip idle time.
            Instr::Wfi => {}

            Instr::Ecall => return Err(Trap::new(Exception::EnvironmentCall, 0)),
            // The specification allows zero or the PC here. Zero matches QEMU,
            // and the guest already has the PC in `mepc`.
            Instr::Ebreak => return Err(Trap::new(Exception::Breakpoint, 0)),
            Instr::Mret => fx.next_pc = self.csr.leave_trap(),
            Instr::Csr { op, rd, csr, src } => {
                let illegal = Trap::new(Exception::IllegalInstruction, word);
                let old = self.csr.read(csr).ok_or(illegal)?;
                let (operand, is_zero_operand) = match src {
                    CsrSource::Reg(r) => (self.reg(r), r == Reg::ZERO),
                    CsrSource::Imm(n) => (u32::from(n), n == 0),
                };
                // Setting or clearing bits "from x0" is how software reads a
                // CSR, and must not count as a write.
                let new = match op {
                    CsrOp::Write => Some(operand),
                    _ if is_zero_operand => None,
                    CsrOp::Set => Some(old | operand),
                    CsrOp::Clear => Some(old & !operand),
                };
                if let Some(new) = new {
                    self.csr.write(csr, new).ok_or(illegal)?;
                }
                fx.write = Some((rd, old));
            }
        }
        Ok(fx)
    }
}

/// A jump to an address that is not a multiple of four faults on the jump
/// itself, before the return address is written.
fn jump_target(target: u32) -> Result<u32, Trap> {
    if target.is_multiple_of(4) {
        Ok(target)
    } else {
        Err(Trap::new(Exception::InstructionMisaligned, target))
    }
}

fn branch_taken(op: BranchOp, a: u32, b: u32) -> bool {
    match op {
        BranchOp::Eq => a == b,
        BranchOp::Ne => a != b,
        BranchOp::Lt => (a as i32) < (b as i32),
        BranchOp::Ge => (a as i32) >= (b as i32),
        BranchOp::Ltu => a < b,
        BranchOp::Geu => a >= b,
    }
}

fn alu(op: AluOp, a: u32, b: u32) -> u32 {
    // Shifts use only the low five bits of the amount.
    let shamt = b & 0x1f;
    match op {
        AluOp::Add => a.wrapping_add(b),
        AluOp::Sub => a.wrapping_sub(b),
        AluOp::Sll => a << shamt,
        AluOp::Slt => u32::from((a as i32) < (b as i32)),
        AluOp::Sltu => u32::from(a < b),
        AluOp::Xor => a ^ b,
        AluOp::Srl => a >> shamt,
        AluOp::Sra => (a as i32 >> shamt) as u32,
        AluOp::Or => a | b,
        AluOp::And => a & b,
    }
}

fn muldiv(op: MulOp, a: u32, b: u32) -> u32 {
    let (sa, sb) = (a as i32, b as i32);
    match op {
        MulOp::Mul => a.wrapping_mul(b),
        MulOp::Mulh => ((i64::from(sa) * i64::from(sb)) >> 32) as u32,
        MulOp::Mulhsu => ((i64::from(sa) * i64::from(b)) >> 32) as u32,
        MulOp::Mulhu => ((u64::from(a) * u64::from(b)) >> 32) as u32,
        // RISC-V division never traps. Dividing by zero gives all ones and
        // leaves the dividend as the remainder. The one overflowing case,
        // -2^31 / -1, wraps back to -2^31 with remainder 0.
        MulOp::Div if b == 0 => u32::MAX,
        MulOp::Div => sa.wrapping_div(sb) as u32,
        MulOp::Divu => a.checked_div(b).unwrap_or(u32::MAX),
        MulOp::Rem if b == 0 => a,
        MulOp::Rem => sa.wrapping_rem(sb) as u32,
        MulOp::Remu => a.checked_rem(b).unwrap_or(a),
    }
}
