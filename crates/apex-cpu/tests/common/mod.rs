//! A minimal machine for processor tests: 64 KiB of memory at address 0x1000.
#![allow(dead_code)] // each test file uses a different subset

use apex_cpu::{Bus, BusError, Cpu, Reg, Step, Width};

pub const BASE: u32 = 0x1000;
/// Tests that expect exceptions point `mtvec` here.
pub const HANDLER: u32 = 0x2000;

pub struct Memory(pub Vec<u8>);

impl Memory {
    fn range(&self, addr: u32, len: u32) -> Result<std::ops::Range<usize>, BusError> {
        assert_eq!(addr % len, 0, "the CPU must only issue aligned accesses");
        let start = addr.checked_sub(BASE).ok_or(BusError)? as usize;
        let end = start + len as usize;
        if end <= self.0.len() {
            Ok(start..end)
        } else {
            Err(BusError)
        }
    }
}

impl Bus for Memory {
    fn fetch(&mut self, addr: u32) -> Result<u32, BusError> {
        self.load(addr, Width::Word)
    }

    fn load(&mut self, addr: u32, width: Width) -> Result<u32, BusError> {
        let range = self.range(addr, width.bytes())?;
        Ok(self.0[range].iter().rev().fold(0, |v, b| v << 8 | u32::from(*b)))
    }

    fn store(&mut self, addr: u32, width: Width, value: u32) -> Result<(), BusError> {
        let range = self.range(addr, width.bytes())?;
        for (i, b) in self.0[range].iter_mut().enumerate() {
            *b = (value >> (8 * i)) as u8;
        }
        Ok(())
    }
}

pub struct Rig {
    pub cpu: Cpu,
    pub mem: Memory,
}

impl Rig {
    pub fn new(program: &[u32]) -> Rig {
        let mut mem = Memory(vec![0; 0x10000]);
        for (i, w) in program.iter().enumerate() {
            mem.store(BASE + 4 * i as u32, Width::Word, *w).unwrap();
        }
        Rig { cpu: Cpu::new(BASE), mem }
    }

    pub fn with(mut self, regs: &[(u32, u32)]) -> Rig {
        for (n, v) in regs {
            self.cpu.set_reg(x(*n), *v);
        }
        self
    }

    pub fn step(&mut self) -> Step {
        self.cpu.step(&mut self.mem)
    }

    pub fn steps(&mut self, n: usize) -> &mut Rig {
        for _ in 0..n {
            let step = self.step();
            assert_eq!(step.trap, None, "unexpected exception at {:#x}", step.pc);
        }
        self
    }

    pub fn reg(&self, n: u32) -> u32 {
        self.cpu.reg(x(n))
    }

    pub fn csr(&self, addr: u16) -> u32 {
        self.cpu.csrs().read(addr).unwrap()
    }
}

pub fn x(n: u32) -> Reg {
    Reg::new(n).unwrap()
}

// Encoders for the six instruction formats.

pub fn r(f7: u32, rs2: u32, rs1: u32, f3: u32, rd: u32, op: u32) -> u32 {
    f7 << 25 | rs2 << 20 | rs1 << 15 | f3 << 12 | rd << 7 | op
}

pub fn i(imm: i32, rs1: u32, f3: u32, rd: u32, op: u32) -> u32 {
    (imm as u32 & 0xfff) << 20 | rs1 << 15 | f3 << 12 | rd << 7 | op
}

pub fn s(imm: i32, rs2: u32, rs1: u32, f3: u32) -> u32 {
    let imm = imm as u32;
    r(imm >> 5 & 0x7f, rs2, rs1, f3, imm & 0x1f, 0x23)
}

pub fn b(imm: i32, rs2: u32, rs1: u32, f3: u32) -> u32 {
    let imm = imm as u32;
    let high = (imm >> 12 & 1) << 6 | (imm >> 5 & 0x3f);
    r(high, rs2, rs1, f3, (imm >> 1 & 0xf) << 1 | (imm >> 11 & 1), 0x63)
}

pub fn jal(imm: i32, rd: u32) -> u32 {
    let imm = imm as u32;
    (imm >> 20 & 1) << 31
        | (imm >> 1 & 0x3ff) << 21
        | (imm >> 11 & 1) << 20
        | (imm >> 12 & 0xff) << 12
        | rd << 7
        | 0x6f
}

pub fn addi(rd: u32, rs1: u32, imm: i32) -> u32 {
    i(imm, rs1, 0, rd, 0x13)
}

/// Machine-mode CSR numbers used by several tests.
pub const MSTATUS: u16 = 0x300;
pub const MIE: u16 = 0x304;
pub const MTVEC: u16 = 0x305;
pub const MEPC: u16 = 0x341;
pub const MCAUSE: u16 = 0x342;
pub const MTVAL: u16 = 0x343;
pub const MIP: u16 = 0x344;
pub const MCYCLE: u16 = 0xb00;
pub const MINSTRET: u16 = 0xb02;

pub const MRET: u32 = 0x3020_0073;

/// `csrrw rd, csr, rs1`
pub fn csrrw(rd: u32, csr: u16, rs1: u32) -> u32 {
    i(i32::from(csr), rs1, 1, rd, 0x73)
}

/// `csrrs rd, csr, rs1`
pub fn csrrs(rd: u32, csr: u16, rs1: u32) -> u32 {
    i(i32::from(csr), rs1, 2, rd, 0x73)
}
