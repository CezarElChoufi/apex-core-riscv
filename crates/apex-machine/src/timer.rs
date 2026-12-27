//! The timer and software-interrupt device, usually called the CLINT.
//!
//! `mtime` counts upwards. While it is at or past `mtimecmp`, the timer
//! interrupt line is on. The guest sets `mtimecmp` to choose the next one.
//!
//! Time is counted in executed steps, not measured from the host's clock, so
//! the same program takes interrupts at exactly the same points on every run.

/// `mtime` counts per second of guest time, as on QEMU's board.
pub const TICKS_PER_SECOND: u64 = 10_000_000;

/// How many steps one tick lasts. This makes the virtual processor a nominal
/// 100 million instructions per second.
const STEPS_PER_TICK: u32 = 10;

const MSIP: u32 = 0x0000;
const MTIMECMP: u32 = 0x4000;
const MTIMECMP_HIGH: u32 = MTIMECMP + 4;
const MTIME: u32 = 0xbff8;
const MTIME_HIGH: u32 = MTIME + 4;

#[derive(Clone, Debug)]
pub struct Timer {
    mtime: u64,
    mtimecmp: u64,
    software: bool,
    /// Steps since `mtime` last advanced.
    phase: u32,
}

impl Default for Timer {
    /// The clock starts at zero with no interrupt due for ever.
    fn default() -> Timer {
        Timer { mtime: 0, mtimecmp: u64::MAX, software: false, phase: 0 }
    }
}

impl Timer {
    pub const SIZE: u32 = 0x1_0000;

    pub fn now(&self) -> u64 {
        self.mtime
    }

    pub fn timer_line(&self) -> bool {
        self.mtime >= self.mtimecmp
    }

    pub fn software_line(&self) -> bool {
        self.software
    }

    /// One processor step has passed.
    pub fn advance(&mut self) {
        self.phase += 1;
        if self.phase == STEPS_PER_TICK {
            self.phase = 0;
            self.mtime = self.mtime.wrapping_add(1);
        }
    }

    /// Jump ahead to the next timer interrupt, but not beyond `limit`.
    pub fn skip(&mut self, limit: u64) {
        self.mtime = self.mtime.max(self.mtimecmp.min(limit));
    }

    /// `None` if there is no register at `offset`.
    pub fn load(&self, offset: u32) -> Option<u32> {
        Some(match offset {
            MSIP => u32::from(self.software),
            MTIMECMP => self.mtimecmp as u32,
            MTIMECMP_HIGH => (self.mtimecmp >> 32) as u32,
            MTIME => self.mtime as u32,
            MTIME_HIGH => (self.mtime >> 32) as u32,
            _ => return None,
        })
    }

    pub fn store(&mut self, offset: u32, value: u32) -> Option<()> {
        let value64 = u64::from(value);
        let low = |old: u64| old & !0xffff_ffff | value64;
        let high = |old: u64| old & 0xffff_ffff | value64 << 32;
        match offset {
            MSIP => self.software = value & 1 != 0,
            MTIMECMP => self.mtimecmp = low(self.mtimecmp),
            MTIMECMP_HIGH => self.mtimecmp = high(self.mtimecmp),
            MTIME => self.mtime = low(self.mtime),
            MTIME_HIGH => self.mtime = high(self.mtime),
            _ => return None,
        }
        Some(())
    }
}
