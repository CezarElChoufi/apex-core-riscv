//! The boundary between the processor and everything it is wired to.

/// Size of a memory access.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Width {
    Byte,
    Half,
    Word,
}

impl Width {
    pub const fn bytes(self) -> u32 {
        match self {
            Width::Byte => 1,
            Width::Half => 2,
            Width::Word => 4,
        }
    }
}

/// Nothing at this address can serve the request. The CPU turns this into an
/// access-fault exception.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct BusError;

/// What the CPU needs from the machine around it.
///
/// Addresses are guest addresses, never host pointers. The CPU only issues
/// naturally aligned accesses, so an implementation never sees a word that
/// straddles two devices.
pub trait Bus {
    /// Read one 32-bit instruction.
    fn fetch(&mut self, addr: u32) -> Result<u32, BusError>;
    /// Read a value, zero-extended to 32 bits.
    fn load(&mut self, addr: u32, width: Width) -> Result<u32, BusError>;
    /// Write the low `width` bytes of `value`.
    fn store(&mut self, addr: u32, width: Width, value: u32) -> Result<(), BusError>;
}
