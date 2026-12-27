//! RAM and devices, and the address decoding that selects between them.

use crate::timer::Timer;
use crate::uart::Uart;
use apex_cpu::{Bus, BusError, Width};

/// Start of RAM, and the address execution begins at.
pub const RAM_BASE: u32 = 0x8000_0000;

/// The exit device: a guest stops the machine by storing a word here.
/// `0x5555` means success; `(code << 16) | 0x3333` means failure.
pub const EXIT_BASE: u32 = 0x0010_0000;

/// Timer and software interrupts.
pub const TIMER_BASE: u32 = 0x0200_0000;

/// The console serial port.
pub const UART_BASE: u32 = 0x1000_0000;

const EXIT_PASS: u32 = 0x5555;
const EXIT_FAIL: u32 = 0x3333;

#[derive(Clone, Debug)]
pub struct Board {
    ram: Vec<u8>,
    pub uart: Uart,
    pub timer: Timer,
    exit_code: Option<u32>,
}

impl Board {
    pub fn new(ram_bytes: usize) -> Board {
        Board {
            ram: vec![0; ram_bytes],
            uart: Uart::default(),
            timer: Timer::default(),
            exit_code: None,
        }
    }

    pub fn ram_size(&self) -> usize {
        self.ram.len()
    }

    /// Set once the guest has asked the machine to stop.
    pub fn exit_code(&self) -> Option<u32> {
        self.exit_code
    }

    /// The RAM bytes `[addr, addr + len)`, or `None` if any lie outside RAM.
    /// All arithmetic is checked, so no guest address can wrap around.
    pub fn ram(&self, addr: u32, len: usize) -> Option<&[u8]> {
        let start = addr.checked_sub(RAM_BASE)? as usize;
        self.ram.get(start..start.checked_add(len)?)
    }

    /// Everything that is not RAM. `None` if no device accepts this access.
    fn load_device(&mut self, addr: u32, width: Width) -> Option<u32> {
        match width {
            Width::Byte if addr.wrapping_sub(UART_BASE) < Uart::SIZE => {
                Some(self.uart.load(addr - UART_BASE).into())
            }
            Width::Word if addr.wrapping_sub(TIMER_BASE) < Timer::SIZE => {
                self.timer.load(addr - TIMER_BASE)
            }
            _ => None,
        }
    }

    fn store_device(&mut self, addr: u32, width: Width, value: u32) -> Option<()> {
        match width {
            Width::Byte if addr.wrapping_sub(UART_BASE) < Uart::SIZE => {
                self.uart.store(addr - UART_BASE, value as u8);
            }
            Width::Word if addr.wrapping_sub(TIMER_BASE) < Timer::SIZE => {
                self.timer.store(addr - TIMER_BASE, value)?;
            }
            Width::Word if addr == EXIT_BASE => match value & 0xffff {
                EXIT_PASS => self.exit_code = Some(0),
                EXIT_FAIL => self.exit_code = Some(value >> 16),
                _ => {}
            },
            _ => return None,
        }
        Some(())
    }

    pub fn ram_mut(&mut self, addr: u32, len: usize) -> Option<&mut [u8]> {
        let start = addr.checked_sub(RAM_BASE)? as usize;
        self.ram.get_mut(start..start.checked_add(len)?)
    }
}

/// Read a little-endian value: the lowest address holds the lowest byte.
fn read(bytes: &[u8]) -> u32 {
    bytes.iter().rev().fold(0, |value, byte| value << 8 | u32::from(*byte))
}

impl Bus for Board {
    // Instructions come only from RAM; devices are not executable.
    fn fetch(&mut self, addr: u32) -> Result<u32, BusError> {
        self.ram(addr, 4).map(read).ok_or(BusError)
    }

    fn load(&mut self, addr: u32, width: Width) -> Result<u32, BusError> {
        if let Some(bytes) = self.ram(addr, width.bytes() as usize) {
            return Ok(read(bytes));
        }
        self.load_device(addr, width).ok_or(BusError)
    }

    fn store(&mut self, addr: u32, width: Width, value: u32) -> Result<(), BusError> {
        let len = width.bytes() as usize;
        if let Some(bytes) = self.ram_mut(addr, len) {
            bytes.copy_from_slice(&value.to_le_bytes()[..len]);
            return Ok(());
        }
        self.store_device(addr, width, value).ok_or(BusError)
    }
}
