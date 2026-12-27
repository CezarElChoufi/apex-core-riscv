//! Control and status registers (CSRs) for machine mode.
//!
//! CSRs live in their own 12-bit address space. Many have fields that ignore
//! writes or accept only certain values, so every access goes through
//! [`Csrs::read`] and [`Csrs::write`] rather than touching fields directly.

use crate::Interrupt;

const MSTATUS_MIE: u32 = 1 << 3;
const MSTATUS_MPIE: u32 = 1 << 7;
/// "Previous privilege" reads as machine mode because no other mode exists.
const MSTATUS_MPP: u32 = 0b11 << 11;

/// XLEN = 32, extensions I (bit 8) and M (bit 12).
const MISA: u32 = (1 << 30) | (1 << 8) | (1 << 12);

/// Software, timer and external machine interrupts.
const MIE_WRITABLE: u32 = SOFTWARE_BIT | TIMER_BIT | (1 << 11);
const SOFTWARE_BIT: u32 = 1 << Interrupt::Software as u32;
const TIMER_BIT: u32 = 1 << Interrupt::Timer as u32;

const CSRS: &[(u16, &str)] = &[
    (0x300, "mstatus"),
    (0x301, "misa"),
    (0x304, "mie"),
    (0x305, "mtvec"),
    (0x310, "mstatush"),
    (0x340, "mscratch"),
    (0x341, "mepc"),
    (0x342, "mcause"),
    (0x343, "mtval"),
    (0x344, "mip"),
    (0xb00, "mcycle"),
    (0xb02, "minstret"),
    (0xb80, "mcycleh"),
    (0xb82, "minstreth"),
    (0xc00, "cycle"),
    (0xc02, "instret"),
    (0xc80, "cycleh"),
    (0xc82, "instreth"),
    (0xf11, "mvendorid"),
    (0xf12, "marchid"),
    (0xf13, "mimpid"),
    (0xf14, "mhartid"),
    (0xf15, "mconfigptr"),
];

/// The name of an implemented CSR, for disassembly and debugging.
pub fn csr_name(addr: u16) -> Option<&'static str> {
    CSRS.iter().find(|(a, _)| *a == addr).map(|(_, name)| *name)
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Csrs {
    /// Only the MIE and MPIE bits; the rest is constant.
    mstatus: u32,
    mie: u32,
    /// The interrupt lines as devices currently drive them.
    mip: u32,
    mtvec: u32,
    mscratch: u32,
    mepc: u32,
    mcause: u32,
    mtval: u32,
    mcycle: u64,
    minstret: u64,
    /// Set when the current instruction wrote a counter, because that write
    /// replaces the automatic increment.
    wrote_mcycle: bool,
    wrote_minstret: bool,
}

impl Csrs {
    /// `None` if the register does not exist.
    pub fn read(&self, addr: u16) -> Option<u32> {
        Some(match addr {
            0x300 => self.mstatus | MSTATUS_MPP,
            0x301 => MISA,
            0x304 => self.mie,
            0x305 => self.mtvec,
            0x310 => 0,
            0x340 => self.mscratch,
            0x341 => self.mepc,
            0x342 => self.mcause,
            0x343 => self.mtval,
            0x344 => self.mip,
            0xb00 | 0xc00 => self.mcycle as u32,
            0xb02 | 0xc02 => self.minstret as u32,
            0xb80 | 0xc80 => (self.mcycle >> 32) as u32,
            0xb82 | 0xc82 => (self.minstret >> 32) as u32,
            // The 29 optional event counters and their selectors are allowed
            // to be hard-wired to zero.
            0xb03..=0xb1f | 0xb83..=0xb9f | 0x323..=0x33f => 0,
            0xf11..=0xf15 => 0,
            _ => return None,
        })
    }

    /// `None` if the register does not exist or is read-only. Unsupported
    /// field values are adjusted to legal ones, never stored.
    pub fn write(&mut self, addr: u16, value: u32) -> Option<()> {
        // The top two address bits are 11 for every read-only CSR.
        if addr >> 10 == 0b11 {
            return None;
        }
        match addr {
            0x300 => self.mstatus = value & (MSTATUS_MIE | MSTATUS_MPIE),
            0x304 => self.mie = value & MIE_WRITABLE,
            // Modes 0 (direct) and 1 (vectored) exist; 2 and 3 are reserved,
            // and writing them leaves the register unchanged.
            0x305 => {
                if value & 0b11 < 2 {
                    self.mtvec = value;
                }
            }
            0x340 => self.mscratch = value,
            // Instructions are always 4-byte aligned here.
            0x341 => self.mepc = value & !0b11,
            0x342 => self.mcause = value,
            0x343 => self.mtval = value,
            0xb00 => self.set_mcycle(self.mcycle & !0xffff_ffff | u64::from(value)),
            0xb80 => self.set_mcycle(self.mcycle & 0xffff_ffff | u64::from(value) << 32),
            0xb02 => self.set_minstret(self.minstret & !0xffff_ffff | u64::from(value)),
            0xb82 => self.set_minstret(self.minstret & 0xffff_ffff | u64::from(value) << 32),
            // Present, but every bit ignores writes. In particular, a pending
            // interrupt is cleared at the device that raised it, not in `mip`.
            0x301 | 0x310 | 0x344 => {}
            0xb03..=0xb1f | 0xb83..=0xb9f | 0x323..=0x33f => {}
            _ => return None,
        }
        Some(())
    }

    fn set_mcycle(&mut self, value: u64) {
        self.mcycle = value;
        self.wrote_mcycle = true;
    }

    fn set_minstret(&mut self, value: u64) {
        self.minstret = value;
        self.wrote_minstret = true;
    }

    pub(crate) fn set_interrupt_lines(&mut self, software: bool, timer: bool) {
        self.mip = if software { SOFTWARE_BIT } else { 0 } | if timer { TIMER_BIT } else { 0 };
    }

    /// Whether an enabled interrupt is waiting. This is what ends a WFI, even
    /// while interrupts as a whole are switched off.
    pub fn interrupt_waiting(&self) -> bool {
        self.mip & self.mie != 0
    }

    pub fn timer_interrupt_enabled(&self) -> bool {
        self.mie & TIMER_BIT != 0
    }

    /// The interrupt to take now, if any. Software goes before timer.
    pub(crate) fn interrupt_to_take(&self) -> Option<Interrupt> {
        if self.mstatus & MSTATUS_MIE == 0 {
            return None;
        }
        match self.mip & self.mie {
            0 => None,
            ready if ready & SOFTWARE_BIT != 0 => Some(Interrupt::Software),
            _ => Some(Interrupt::Timer),
        }
    }

    /// Like [`Self::enter_trap`], but the top bit of `mcause` marks it as an
    /// interrupt, and vectored mode gives each one its own entry point.
    pub(crate) fn enter_interrupt(&mut self, interrupt: Interrupt, pc: u32) -> u32 {
        let code = interrupt as u32;
        let base = self.enter_trap(1 << 31 | code, pc, 0);
        if self.mtvec & 0b11 == 1 {
            base.wrapping_add(4 * code)
        } else {
            base
        }
    }

    /// Save where we were and switch interrupts off. Returns the address of
    /// the guest's trap handler.
    pub(crate) fn enter_trap(&mut self, cause: u32, pc: u32, tval: u32) -> u32 {
        self.mepc = pc;
        self.mcause = cause;
        self.mtval = tval;
        // MPIE remembers MIE so that MRET can restore it.
        self.mstatus = if self.mstatus & MSTATUS_MIE != 0 { MSTATUS_MPIE } else { 0 };
        self.trap_vector()
    }

    /// Undo [`Self::enter_trap`]. Returns the address to resume at.
    pub(crate) fn leave_trap(&mut self) -> u32 {
        let mie = if self.mstatus & MSTATUS_MPIE != 0 { MSTATUS_MIE } else { 0 };
        self.mstatus = mie | MSTATUS_MPIE;
        self.mepc
    }

    /// Where exceptions go. Vectored mode spreads out interrupts only.
    fn trap_vector(&self) -> u32 {
        self.mtvec & !0b11
    }

    /// Advance the counters after one step. A trapped instruction uses a
    /// cycle but does not count as retired.
    pub(crate) fn tick(&mut self, retired: bool) {
        if !std::mem::take(&mut self.wrote_mcycle) {
            self.mcycle = self.mcycle.wrapping_add(1);
        }
        if !std::mem::take(&mut self.wrote_minstret) && retired {
            self.minstret = self.minstret.wrapping_add(1);
        }
    }
}
