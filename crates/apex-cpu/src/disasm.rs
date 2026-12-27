//! Turning decoded instructions back into assembly text.

use crate::isa::{AluOp, BranchOp, CsrOp, CsrSource, Instr, LoadOp, MulOp, Reg};
use crate::{csr_name, Width};
use std::fmt;

impl fmt::Display for Reg {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "x{}", self.index())
    }
}

/// Standard assembly for `instr` located at `pc`. Jump and branch targets are
/// shown as absolute addresses. No pseudo-instructions are used, so the text
/// always names the instruction that really executes.
pub fn disassemble(instr: Instr, pc: u32) -> String {
    match instr {
        Instr::Lui { rd, imm } => format!("lui {rd}, {:#x}", imm >> 12),
        Instr::Auipc { rd, imm } => format!("auipc {rd}, {:#x}", imm >> 12),
        Instr::Jal { rd, offset } => format!("jal {rd}, {:#x}", pc.wrapping_add(offset)),
        Instr::Jalr { rd, rs1, offset } => format!("jalr {rd}, {}({rs1})", offset as i32),
        Instr::Branch { op, rs1, rs2, offset } => {
            let name = match op {
                BranchOp::Eq => "beq",
                BranchOp::Ne => "bne",
                BranchOp::Lt => "blt",
                BranchOp::Ge => "bge",
                BranchOp::Ltu => "bltu",
                BranchOp::Geu => "bgeu",
            };
            format!("{name} {rs1}, {rs2}, {:#x}", pc.wrapping_add(offset))
        }
        Instr::Load { op, rd, rs1, offset } => {
            let name = match op {
                LoadOp::Byte => "lb",
                LoadOp::Half => "lh",
                LoadOp::Word => "lw",
                LoadOp::ByteUnsigned => "lbu",
                LoadOp::HalfUnsigned => "lhu",
            };
            format!("{name} {rd}, {}({rs1})", offset as i32)
        }
        Instr::Store { width, rs1, rs2, offset } => {
            let name = match width {
                Width::Byte => "sb",
                Width::Half => "sh",
                Width::Word => "sw",
            };
            format!("{name} {rs2}, {}({rs1})", offset as i32)
        }
        Instr::OpImm { op, rd, rs1, imm } => {
            // The only name that is not simply the register form plus "i".
            let name = if op == AluOp::Sltu { "sltiu" } else { &format!("{}i", alu_name(op)) };
            format!("{name} {rd}, {rs1}, {}", imm as i32)
        }
        Instr::Op { op, rd, rs1, rs2 } => format!("{} {rd}, {rs1}, {rs2}", alu_name(op)),
        Instr::MulDiv { op, rd, rs1, rs2 } => {
            let name = match op {
                MulOp::Mul => "mul",
                MulOp::Mulh => "mulh",
                MulOp::Mulhsu => "mulhsu",
                MulOp::Mulhu => "mulhu",
                MulOp::Div => "div",
                MulOp::Divu => "divu",
                MulOp::Rem => "rem",
                MulOp::Remu => "remu",
            };
            format!("{name} {rd}, {rs1}, {rs2}")
        }
        Instr::Fence => "fence".into(),
        Instr::FenceI => "fence.i".into(),
        Instr::Ecall => "ecall".into(),
        Instr::Ebreak => "ebreak".into(),
        Instr::Mret => "mret".into(),
        Instr::Wfi => "wfi".into(),
        Instr::Csr { op, rd, csr, src } => {
            let name = match op {
                CsrOp::Write => "csrrw",
                CsrOp::Set => "csrrs",
                CsrOp::Clear => "csrrc",
            };
            let csr = csr_name(csr).map_or_else(|| format!("{csr:#x}"), str::to_string);
            match src {
                CsrSource::Reg(rs1) => format!("{name} {rd}, {csr}, {rs1}"),
                CsrSource::Imm(n) => format!("{name}i {rd}, {csr}, {n}"),
            }
        }
    }
}

fn alu_name(op: AluOp) -> &'static str {
    match op {
        AluOp::Add => "add",
        AluOp::Sub => "sub",
        AluOp::Sll => "sll",
        AluOp::Slt => "slt",
        AluOp::Sltu => "sltu",
        AluOp::Xor => "xor",
        AluOp::Srl => "srl",
        AluOp::Sra => "sra",
        AluOp::Or => "or",
        AluOp::And => "and",
    }
}
