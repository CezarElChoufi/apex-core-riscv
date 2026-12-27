//! Instruction definitions and the decoder.
//!
//! Decoding turns a 32-bit word into an [`Instr`]: a plain description of what
//! to do, with registers and immediates already extracted. Execution never
//! looks at raw bits again.

/// A register number, always in `0..32`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Reg(u8);

impl Reg {
    pub const ZERO: Reg = Reg(0);

    /// Returns `None` when `n` is not a register number.
    pub const fn new(n: u32) -> Option<Reg> {
        if n < 32 {
            Some(Reg(n as u8))
        } else {
            None
        }
    }

    pub const fn index(self) -> usize {
        self.0 as usize
    }

    /// The 5-bit field of `word` that starts at bit `shift`.
    const fn field(word: u32, shift: u32) -> Reg {
        Reg(((word >> shift) & 0x1f) as u8)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AluOp {
    Add,
    Sub,
    Sll,
    Slt,
    Sltu,
    Xor,
    Srl,
    Sra,
    Or,
    And,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MulOp {
    Mul,
    Mulh,
    Mulhsu,
    Mulhu,
    Div,
    Divu,
    Rem,
    Remu,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BranchOp {
    Eq,
    Ne,
    Lt,
    Ge,
    Ltu,
    Geu,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LoadOp {
    Byte,
    Half,
    Word,
    ByteUnsigned,
    HalfUnsigned,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CsrOp {
    /// Replace the whole register.
    Write,
    /// Set the bits that are 1 in the source.
    Set,
    /// Clear the bits that are 1 in the source.
    Clear,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CsrSource {
    Reg(Reg),
    /// A 5-bit unsigned constant held in the instruction itself.
    Imm(u8),
}

/// A decoded instruction. Immediates are already sign-extended to 32 bits, so
/// adding one with wrapping arithmetic is always correct.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Instr {
    Lui { rd: Reg, imm: u32 },
    Auipc { rd: Reg, imm: u32 },
    Jal { rd: Reg, offset: u32 },
    Jalr { rd: Reg, rs1: Reg, offset: u32 },
    Branch { op: BranchOp, rs1: Reg, rs2: Reg, offset: u32 },
    Load { op: LoadOp, rd: Reg, rs1: Reg, offset: u32 },
    Store { width: crate::Width, rs1: Reg, rs2: Reg, offset: u32 },
    OpImm { op: AluOp, rd: Reg, rs1: Reg, imm: u32 },
    Op { op: AluOp, rd: Reg, rs1: Reg, rs2: Reg },
    MulDiv { op: MulOp, rd: Reg, rs1: Reg, rs2: Reg },
    Fence,
    FenceI,
    Ecall,
    Ebreak,
    Mret,
    Wfi,
    Csr { op: CsrOp, rd: Reg, csr: u16, src: CsrSource },
}

// Immediates. RISC-V scatters immediate bits around the word so that the
// register fields and the sign bit (always bit 31) never move. Shifting the
// word right as a *signed* number copies bit 31 downwards: that is the sign
// extension.

const fn imm_i(w: u32) -> u32 {
    (w as i32 >> 20) as u32
}

const fn imm_s(w: u32) -> u32 {
    ((w as i32 >> 25) << 5) as u32 | ((w >> 7) & 0x1f)
}

const fn imm_b(w: u32) -> u32 {
    ((w as i32 >> 31) << 12) as u32 // bit 12 and the sign
        | ((w << 4) & 0x800) // bit 11 comes from bit 7
        | ((w >> 20) & 0x7e0) // bits 10:5
        | ((w >> 7) & 0x1e) // bits 4:1; bit 0 is always 0
}

const fn imm_u(w: u32) -> u32 {
    w & 0xffff_f000
}

const fn imm_j(w: u32) -> u32 {
    ((w as i32 >> 31) << 20) as u32 // bit 20 and the sign
        | (w & 0x000f_f000) // bits 19:12 are already in place
        | ((w >> 9) & 0x800) // bit 11 comes from bit 20
        | ((w >> 20) & 0x7fe) // bits 10:1; bit 0 is always 0
}

/// Decode one instruction word. `None` means the word is not an instruction
/// this processor implements; the CPU raises an illegal-instruction exception.
pub fn decode(word: u32) -> Option<Instr> {
    let rd = Reg::field(word, 7);
    let rs1 = Reg::field(word, 15);
    let rs2 = Reg::field(word, 20);
    let funct3 = (word >> 12) & 0x7;
    let funct7 = word >> 25;

    Some(match word & 0x7f {
        0x37 => Instr::Lui { rd, imm: imm_u(word) },
        0x17 => Instr::Auipc { rd, imm: imm_u(word) },
        0x6f => Instr::Jal { rd, offset: imm_j(word) },
        0x67 if funct3 == 0 => Instr::Jalr { rd, rs1, offset: imm_i(word) },
        0x63 => {
            let op = match funct3 {
                0 => BranchOp::Eq,
                1 => BranchOp::Ne,
                4 => BranchOp::Lt,
                5 => BranchOp::Ge,
                6 => BranchOp::Ltu,
                7 => BranchOp::Geu,
                _ => return None,
            };
            Instr::Branch { op, rs1, rs2, offset: imm_b(word) }
        }
        0x03 => {
            let op = match funct3 {
                0 => LoadOp::Byte,
                1 => LoadOp::Half,
                2 => LoadOp::Word,
                4 => LoadOp::ByteUnsigned,
                5 => LoadOp::HalfUnsigned,
                _ => return None,
            };
            Instr::Load { op, rd, rs1, offset: imm_i(word) }
        }
        0x23 => {
            let width = match funct3 {
                0 => crate::Width::Byte,
                1 => crate::Width::Half,
                2 => crate::Width::Word,
                _ => return None,
            };
            Instr::Store { width, rs1, rs2, offset: imm_s(word) }
        }
        0x13 => {
            // Shifts keep the shift amount in the rs2 field and use funct7 to
            // tell a logical right shift from an arithmetic one. For every
            // other operation those bits are part of the immediate.
            let shamt = rs2.index() as u32;
            let (op, imm) = match (funct3, funct7) {
                (0, _) => (AluOp::Add, imm_i(word)),
                (1, 0x00) => (AluOp::Sll, shamt),
                (2, _) => (AluOp::Slt, imm_i(word)),
                (3, _) => (AluOp::Sltu, imm_i(word)),
                (4, _) => (AluOp::Xor, imm_i(word)),
                (5, 0x00) => (AluOp::Srl, shamt),
                (5, 0x20) => (AluOp::Sra, shamt),
                (6, _) => (AluOp::Or, imm_i(word)),
                (7, _) => (AluOp::And, imm_i(word)),
                _ => return None,
            };
            Instr::OpImm { op, rd, rs1, imm }
        }
        0x33 => match funct7 {
            0x00 | 0x20 => {
                let op = match (funct3, funct7) {
                    (0, 0x00) => AluOp::Add,
                    (0, 0x20) => AluOp::Sub,
                    (1, 0x00) => AluOp::Sll,
                    (2, 0x00) => AluOp::Slt,
                    (3, 0x00) => AluOp::Sltu,
                    (4, 0x00) => AluOp::Xor,
                    (5, 0x00) => AluOp::Srl,
                    (5, 0x20) => AluOp::Sra,
                    (6, 0x00) => AluOp::Or,
                    (7, 0x00) => AluOp::And,
                    _ => return None,
                };
                Instr::Op { op, rd, rs1, rs2 }
            }
            0x01 => {
                let op = match funct3 {
                    0 => MulOp::Mul,
                    1 => MulOp::Mulh,
                    2 => MulOp::Mulhsu,
                    3 => MulOp::Mulhu,
                    4 => MulOp::Div,
                    5 => MulOp::Divu,
                    6 => MulOp::Rem,
                    _ => MulOp::Remu,
                };
                Instr::MulDiv { op, rd, rs1, rs2 }
            }
            _ => return None,
        },
        // The unused fields of FENCE and FENCE.I are reserved for future use
        // and the specification tells implementations to ignore them.
        0x0f => match funct3 {
            0 => Instr::Fence,
            1 => Instr::FenceI,
            _ => return None,
        },
        0x73 => {
            let op = match funct3 & 0x3 {
                0 => {
                    return match word {
                        0x0000_0073 => Some(Instr::Ecall),
                        0x0010_0073 => Some(Instr::Ebreak),
                        0x3020_0073 => Some(Instr::Mret),
                        0x1050_0073 => Some(Instr::Wfi),
                        _ => None,
                    }
                }
                1 => CsrOp::Write,
                2 => CsrOp::Set,
                _ => CsrOp::Clear,
            };
            let src = if funct3 & 0x4 == 0 {
                CsrSource::Reg(rs1)
            } else {
                CsrSource::Imm(rs1.index() as u8)
            };
            Instr::Csr { op, rd, csr: (word >> 20) as u16, src }
        }
        _ => return None,
    })
}
