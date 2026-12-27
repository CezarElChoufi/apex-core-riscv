//! Instructions in plain words, for people who are seeing them for the first
//! time.

use apex_cpu::{
    csr_name, AluOp, BranchOp, Cpu, CsrOp, CsrSource, Instr, LoadOp, MulOp, Reg, Width,
};

/// A group of bits in an instruction word.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Field {
    pub name: &'static str,
    pub high: u32,
    pub low: u32,
}

/// How the 32 bits of `word` are divided, from left to right.
pub fn fields(word: u32) -> Vec<Field> {
    let layout: &[(&'static str, u32, u32)] = match word & 0x7f {
        0x37 | 0x17 => &[("constant", 31, 12), ("rd", 11, 7)],
        0x6f => &[("offset", 31, 12), ("rd", 11, 7)],
        0x63 | 0x23 => &[
            ("offset", 31, 25),
            ("rs2", 24, 20),
            ("rs1", 19, 15),
            ("funct3", 14, 12),
            ("offset", 11, 7),
        ],
        0x33 => &[
            ("funct7", 31, 25),
            ("rs2", 24, 20),
            ("rs1", 19, 15),
            ("funct3", 14, 12),
            ("rd", 11, 7),
        ],
        0x73 => &[("register or code", 31, 20), ("rs1", 19, 15), ("funct3", 14, 12), ("rd", 11, 7)],
        _ => &[("constant", 31, 20), ("rs1", 19, 15), ("funct3", 14, 12), ("rd", 11, 7)],
    };
    let field = |&(name, high, low): &(&'static str, u32, u32)| Field { name, high, low };
    layout.iter().chain(&[("opcode", 6, 0)]).map(field).collect()
}

/// What `instr` is about to do, with the values it will use.
pub fn explain(instr: Instr, cpu: &Cpu) -> String {
    let value = |r: Reg| cpu.reg(r) as i32;
    let pc = cpu.pc();
    // Results that go to x0 disappear, which is often the point.
    let put = |rd: Reg, what: String| {
        if rd == Reg::ZERO {
            "Does nothing.".into()
        } else {
            format!("Puts {what} in {rd}.")
        }
    };
    let link = |rd: Reg| {
        if rd == Reg::ZERO {
            String::new()
        } else {
            format!(" Saves the return address in {rd}.")
        }
    };
    match instr {
        Instr::Lui { rd, imm } => put(rd, format!("the constant {imm:#x}")),
        Instr::Auipc { rd, imm } => {
            put(rd, format!("this address plus {:#x}, which is {:#x},", imm, pc.wrapping_add(imm)))
        }
        Instr::Jal { rd, offset } => {
            format!("Jumps to {:#x}.{}", pc.wrapping_add(offset), link(rd))
        }
        Instr::Jalr { rd, rs1, offset } => {
            let target = cpu.reg(rs1).wrapping_add(offset) & !1;
            format!("Jumps to the address in {rs1}, {target:#x}.{}", link(rd))
        }
        Instr::Branch { op, rs1, rs2, offset } => {
            let (a, b) = (cpu.reg(rs1), cpu.reg(rs2));
            let (question, taken) = match op {
                BranchOp::Eq => ("equal", a == b),
                BranchOp::Ne => ("different from", a != b),
                BranchOp::Lt => ("less than", (a as i32) < b as i32),
                BranchOp::Ge => ("at least", a as i32 >= b as i32),
                BranchOp::Ltu => ("less than (unsigned)", a < b),
                BranchOp::Geu => ("at least (unsigned)", a >= b),
            };
            let question = if op == BranchOp::Eq { "equal to" } else { question };
            let unsigned = matches!(op, BranchOp::Ltu | BranchOp::Geu);
            let show = |v: u32| if unsigned { v.to_string() } else { (v as i32).to_string() };
            let answer = if taken {
                format!("Yes: jumps to {:#x}.", pc.wrapping_add(offset))
            } else {
                "No: carries on with the next instruction.".into()
            };
            format!("Is {rs1} ({}) {question} {rs2} ({})? {answer}", show(a), show(b))
        }
        Instr::Load { op, rd, rs1, offset } => {
            let what = match op {
                LoadOp::Byte => "a signed byte",
                LoadOp::ByteUnsigned => "a byte",
                LoadOp::Half => "a signed half-word",
                LoadOp::HalfUnsigned => "a half-word",
                LoadOp::Word => "a word",
            };
            let addr = cpu.reg(rs1).wrapping_add(offset);
            format!("Loads {what} from memory at {addr:#x} into {rd}.")
        }
        Instr::Store { width, rs1, rs2, offset } => {
            let what = match width {
                Width::Byte => "the lowest byte of ",
                Width::Half => "the lower half of ",
                Width::Word => "",
            };
            let addr = cpu.reg(rs1).wrapping_add(offset);
            format!("Stores {what}{rs2} ({}) in memory at {addr:#x}.", value(rs2))
        }
        Instr::OpImm { op: AluOp::Add, rd, rs1: Reg::ZERO, imm } => {
            put(rd, format!("the number {}", imm as i32))
        }
        Instr::OpImm { op: AluOp::Add, rd, rs1, imm: 0 } => {
            put(rd, format!("a copy of {rs1} ({})", value(rs1)))
        }
        Instr::OpImm { op, rd, rs1, imm } => {
            let a = format!("{rs1} ({})", value(rs1));
            put(rd, arithmetic(op, &a, &(imm as i32).to_string()))
        }
        Instr::Op { op, rd, rs1, rs2 } => {
            let (a, b) = (format!("{rs1} ({})", value(rs1)), format!("{rs2} ({})", value(rs2)));
            put(rd, arithmetic(op, &a, &b))
        }
        Instr::MulDiv { op, rd, rs1, rs2 } => {
            let (a, b) = (format!("{rs1} ({})", value(rs1)), format!("{rs2} ({})", value(rs2)));
            put(
                rd,
                match op {
                    MulOp::Mul => format!("{a} times {b}"),
                    MulOp::Mulh | MulOp::Mulhsu | MulOp::Mulhu => {
                        format!("the upper half of {a} times {b}")
                    }
                    MulOp::Div | MulOp::Divu => format!("{a} divided by {b}"),
                    MulOp::Rem | MulOp::Remu => format!("the remainder of {a} divided by {b}"),
                },
            )
        }
        Instr::Fence | Instr::FenceI => {
            "Makes earlier memory accesses finish first. They always have, here.".into()
        }
        Instr::Ecall => "Calls the operating system.".into(),
        Instr::Ebreak => "Stops for a debugger, by raising an exception.".into(),
        Instr::Mret => format!(
            "Returns from the trap handler to {:#x}.",
            cpu.csrs().read(0x341).unwrap_or_default()
        ),
        Instr::Wfi => "Sleeps until an interrupt is waiting.".into(),
        Instr::Csr { op, rd, csr, src } => {
            let name = csr_name(csr).map_or_else(|| format!("{csr:#x}"), str::to_string);
            let (source, zero) = match src {
                CsrSource::Reg(r) => (format!("{r} ({:#x})", cpu.reg(r)), r == Reg::ZERO),
                CsrSource::Imm(n) => (format!("{n:#x}"), n == 0),
            };
            let read = if rd == Reg::ZERO {
                String::new()
            } else {
                format!("Reads the control register {name} into {rd}. ")
            };
            let write = match op {
                CsrOp::Write => format!("Writes {source} to the control register {name}."),
                _ if zero => String::new(),
                CsrOp::Set => format!("Sets the bits {source} in the control register {name}."),
                CsrOp::Clear => format!("Clears the bits {source} in the control register {name}."),
            };
            format!("{read}{write}").trim().to_string()
        }
    }
}

fn arithmetic(op: AluOp, a: &str, b: &str) -> String {
    match op {
        AluOp::Add => format!("{a} plus {b}"),
        AluOp::Sub => format!("{a} minus {b}"),
        AluOp::And => format!("the bits that are 1 in both {a} and {b}"),
        AluOp::Or => format!("the bits that are 1 in {a} or {b}"),
        AluOp::Xor => format!("the bits that differ between {a} and {b}"),
        AluOp::Sll => format!("{a} shifted left by {b}"),
        AluOp::Srl => format!("{a} shifted right by {b}"),
        AluOp::Sra => format!("{a} shifted right by {b}, keeping its sign"),
        AluOp::Slt | AluOp::Sltu => format!("1 if {a} is less than {b}, otherwise 0,"),
    }
}
