//! RAM and devices, and the address decoding that selects between them.

use apex_cpu::{Bus, BusError, Width};

/// Start of RAM, and the address execution begins at.
pub const RAM_BASE: u32 = 0x8000_0000;

/// The exit device: a guest stops the machine by storing a word here.
/// `0x5555` means success; `(code << 16) | 0x3333` means failure.
pub const EXIT_BASE: u32 = 0x0010_0000;

const EXIT_PASS: u32 = 0x5555;
const EXIT_FAIL: u32 = 0x3333;

#[derive(Clone, Debug)]
pub struct Board {
    ram: Vec<u8>,
    exit_code: Option<u32>,
}

impl Board {
    pub fn new(ram_bytes: usize) -> Board {
        Board { ram: vec![0; ram_bytes], exit_code: None }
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

    pub fn ram_mut(&mut self, addr: u32, len: usize) -> Option<&mut [u8]> {
        let start = addr.checked_sub(RAM_BASE)? as usize;
        self.ram.get_mut(start..start.checked_add(len)?)
    }
}

impl Bus for Board {
    // Instructions come only from RAM; devices are not executable.
    fn fetch(&mut self, addr: u32) -> Result<u32, BusError> {
        self.load(addr, Width::Word)
    }

    fn load(&mut self, addr: u32, width: Width) -> Result<u32, BusError> {
        let bytes = self.ram(addr, width.bytes() as usize).ok_or(BusError)?;
        // RISC-V is little-endian: the lowest address holds the lowest byte.
        Ok(match *bytes {
            [a] => u32::from(a),
            [a, b] => u32::from(u16::from_le_bytes([a, b])),
            [a, b, c, d] => u32::from_le_bytes([a, b, c, d]),
            _ => return Err(BusError),
        })
    }

    fn store(&mut self, addr: u32, width: Width, value: u32) -> Result<(), BusError> {
        let len = width.bytes() as usize;
        if let Some(bytes) = self.ram_mut(addr, len) {
            bytes.copy_from_slice(&value.to_le_bytes()[..len]);
            return Ok(());
        }
        if addr == EXIT_BASE && width == Width::Word {
            match value & 0xffff {
                EXIT_PASS => self.exit_code = Some(0),
                EXIT_FAIL => self.exit_code = Some(value >> 16),
                _ => {}
            }
            return Ok(());
        }
        Err(BusError)
    }
}
