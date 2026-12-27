//! The console: a 16550 serial port, the same device QEMU's `virt` board has.
//!
//! The guest prints by storing bytes in the transmit register and reads what
//! was typed from the receive register. Both ends are buffers here; whoever
//! runs the machine moves bytes between them and a real terminal.

use std::collections::VecDeque;

/// When this much output is waiting, the port reports itself busy, just as a
/// real one does while it is still sending. It keeps a guest that prints
/// without end from filling the host's memory.
const OUTPUT_LIMIT: usize = 64 << 10;

const DATA: u32 = 0;
const INTERRUPT_ENABLE: u32 = 1;
const FIFO_CONTROL: u32 = 2;
const LINE_CONTROL: u32 = 3;
const LINE_STATUS: u32 = 5;
const MODEM_STATUS: u32 = 6;

/// In LINE_CONTROL: registers 0 and 1 hold the baud rate instead.
const DIVISOR_ACCESS: u8 = 1 << 7;
/// In LINE_STATUS.
const INPUT_READY: u8 = 1 << 0;
const OUTPUT_READY: u8 = 0b11 << 5;

#[derive(Clone, Debug, Default)]
pub struct Uart {
    input: VecDeque<u8>,
    output: Vec<u8>,
    /// Settings that are remembered but change nothing: speed, parity and so
    /// on have no meaning without a wire.
    settings: [u8; 8],
    divisor: [u8; 2],
}

impl Uart {
    /// Number of byte-wide registers.
    pub const SIZE: u32 = 8;

    pub fn push_input(&mut self, bytes: &[u8]) {
        self.input.extend(bytes);
    }

    pub fn take_output(&mut self) -> Vec<u8> {
        std::mem::take(&mut self.output)
    }

    fn divisor_access(&self) -> bool {
        self.settings[LINE_CONTROL as usize] & DIVISOR_ACCESS != 0
    }

    pub fn load(&mut self, reg: u32) -> u8 {
        match reg {
            DATA | INTERRUPT_ENABLE if self.divisor_access() => self.divisor[reg as usize],
            DATA => self.input.pop_front().unwrap_or(0),
            // Bit 0 set means "no interrupt pending". This port never raises any.
            FIFO_CONTROL => 1,
            LINE_STATUS => {
                let input = if self.input.is_empty() { 0 } else { INPUT_READY };
                let output = if self.output.len() < OUTPUT_LIMIT { OUTPUT_READY } else { 0 };
                input | output
            }
            // "The other end is connected and ready."
            MODEM_STATUS => 0xb0,
            _ => self.settings[reg as usize & 7],
        }
    }

    pub fn store(&mut self, reg: u32, value: u8) {
        match reg {
            DATA | INTERRUPT_ENABLE if self.divisor_access() => self.divisor[reg as usize] = value,
            DATA => {
                // Bytes sent while the port is busy are lost, as on hardware.
                if self.output.len() < OUTPUT_LIMIT {
                    self.output.push(value);
                }
            }
            LINE_STATUS | MODEM_STATUS => {}
            _ => self.settings[reg as usize & 7] = value,
        }
    }
}
