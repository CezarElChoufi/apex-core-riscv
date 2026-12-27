//! Loading guest programs from ELF files.
//!
//! Guest files are untrusted input. Every offset and size is checked before
//! use, and a malformed file produces an error, never a panic.

use crate::RAM_BASE;
use std::fmt;

/// A contiguous piece of a program and where it goes in guest memory.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Segment {
    pub addr: u32,
    pub data: Vec<u8>,
    /// Size in memory. Bytes beyond `data` start as zero (this is `.bss`).
    pub mem_size: u32,
}

/// A program ready to be placed in memory.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Image {
    pub entry: u32,
    pub segments: Vec<Segment>,
    /// Named addresses, sorted by address. Empty if the file was stripped.
    pub symbols: Vec<(u32, String)>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum LoadError {
    /// The file is not an ELF file, or is cut short or inconsistent.
    Malformed(&'static str),
    /// A valid ELF file for some other kind of machine.
    Unsupported(&'static str),
    /// Part of the program lies outside RAM.
    OutsideRam { addr: u32, size: u32 },
}

impl fmt::Display for LoadError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            LoadError::Malformed(why) => write!(f, "malformed ELF file: {why}"),
            LoadError::Unsupported(why) => write!(f, "unsupported program: {why}"),
            LoadError::OutsideRam { addr, size } => {
                write!(f, "program needs {size} bytes at {addr:#010x}, which is outside RAM")
            }
        }
    }
}

impl std::error::Error for LoadError {}

const PT_LOAD: u32 = 1;
const SHT_SYMTAB: u32 = 2;
/// Far more than any linker produces. Without a limit, a small hostile file
/// could describe the same bytes thousands of times and exhaust host memory.
const MAX_SEGMENTS: usize = 64;
const EF_RISCV_RVC: u32 = 0x1;
const EF_RISCV_FLOAT_ABI: u32 = 0x6;

/// Bounds-checked little-endian reads from the file.
struct Reader<'a>(&'a [u8]);

impl<'a> Reader<'a> {
    fn bytes(&self, offset: u32, len: u32) -> Result<&'a [u8], LoadError> {
        let start = offset as usize;
        start
            .checked_add(len as usize)
            .and_then(|end| self.0.get(start..end))
            .ok_or(LoadError::Malformed("a field points past the end of the file"))
    }

    fn u16(&self, offset: u32) -> Result<u16, LoadError> {
        let b = self.bytes(offset, 2)?;
        Ok(u16::from_le_bytes([b[0], b[1]]))
    }

    fn u32(&self, offset: u32) -> Result<u32, LoadError> {
        let b = self.bytes(offset, 4)?;
        Ok(u32::from_le_bytes([b[0], b[1], b[2], b[3]]))
    }

    /// Offset of entry `index` in a table.
    fn entry(base: u32, index: u32, size: u32) -> Result<u32, LoadError> {
        index
            .checked_mul(size)
            .and_then(|o| o.checked_add(base))
            .ok_or(LoadError::Malformed("a table does not fit in the file"))
    }
}

impl Image {
    /// A flat binary placed at the start of RAM.
    pub fn from_raw(data: Vec<u8>) -> Image {
        let mem_size = data.len() as u32;
        let segments = vec![Segment { addr: RAM_BASE, data, mem_size }];
        Image { entry: RAM_BASE, segments, symbols: Vec::new() }
    }

    pub fn from_elf(file: &[u8]) -> Result<Image, LoadError> {
        let r = Reader(file);
        if file.get(..4) != Some(b"\x7fELF") {
            return Err(LoadError::Malformed("missing ELF signature"));
        }
        let ident = r.bytes(0, 16)?;
        if ident[4] != 1 {
            return Err(LoadError::Unsupported("not a 32-bit program"));
        }
        if ident[5] != 1 {
            return Err(LoadError::Unsupported("not little-endian"));
        }
        if r.u16(18)? != 243 {
            return Err(LoadError::Unsupported("not a RISC-V program"));
        }
        if r.u16(16)? != 2 {
            return Err(LoadError::Unsupported("not a linked executable"));
        }
        let flags = r.u32(36)?;
        if flags & EF_RISCV_RVC != 0 {
            return Err(LoadError::Unsupported("built with compressed instructions (C)"));
        }
        if flags & EF_RISCV_FLOAT_ABI != 0 {
            return Err(LoadError::Unsupported("built for hardware floating point"));
        }

        let entry = r.u32(24)?;
        if entry % 4 != 0 {
            return Err(LoadError::Malformed("entry point is not 4-byte aligned"));
        }

        let (phoff, phentsize, phnum) = (r.u32(28)?, r.u16(42)?, r.u16(44)?);
        let mut segments = Vec::new();
        for i in 0..u32::from(phnum) {
            let ph = Reader::entry(phoff, i, u32::from(phentsize))?;
            // Fields: type, offset, vaddr, paddr, filesz, memsz.
            let header = r.bytes(ph, 32)?;
            let field = |n: usize| {
                u32::from_le_bytes([header[n], header[n + 1], header[n + 2], header[n + 3]])
            };
            let (kind, offset, paddr) = (field(0), field(4), field(12));
            let (file_size, mem_size) = (field(16), field(20));
            if kind != PT_LOAD || mem_size == 0 {
                continue;
            }
            if file_size > mem_size {
                return Err(LoadError::Malformed("segment is larger in the file than in memory"));
            }
            if segments.len() == MAX_SEGMENTS {
                return Err(LoadError::Unsupported("too many segments"));
            }
            let data = r.bytes(offset, file_size)?.to_vec();
            segments.push(Segment { addr: paddr, data, mem_size });
        }
        if segments.is_empty() {
            return Err(LoadError::Malformed("nothing to load"));
        }
        Ok(Image { entry, segments, symbols: read_symbols(&r)? })
    }

    pub fn symbol(&self, name: &str) -> Option<u32> {
        self.symbols.iter().find(|(_, n)| n == name).map(|(addr, _)| *addr)
    }

    /// The closest symbol at or before `addr`, as `name` or `name+offset`.
    pub fn describe(&self, addr: u32) -> Option<String> {
        let after = self.symbols.partition_point(|(a, _)| *a <= addr);
        let (start, name) = self.symbols.get(after.checked_sub(1)?)?;
        let in_program = self.segments.iter().any(|s| addr.wrapping_sub(s.addr) < s.mem_size);
        match addr - start {
            _ if !in_program => None,
            0 => Some(name.clone()),
            offset => Some(format!("{name}+{offset:#x}")),
        }
    }
}

fn read_symbols(r: &Reader) -> Result<Vec<(u32, String)>, LoadError> {
    let (shoff, shentsize, shnum) = (r.u32(32)?, u32::from(r.u16(46)?), u32::from(r.u16(48)?));
    let mut symbols = Vec::new();
    for i in 0..shnum {
        let sh = Reader::entry(shoff, i, shentsize)?;
        r.bytes(sh, 40)?;
        if r.u32(sh + 4)? != SHT_SYMTAB {
            continue;
        }
        let table = r.bytes(r.u32(sh + 16)?, r.u32(sh + 20)?)?;
        let link = r.u32(sh + 24)?;
        if link >= shnum {
            return Err(LoadError::Malformed("symbol names are missing"));
        }
        let str_header = Reader::entry(shoff, link, shentsize)?;
        r.bytes(str_header, 40)?;
        let names = r.bytes(r.u32(str_header + 16)?, r.u32(str_header + 20)?)?;

        for sym in table.as_chunks::<16>().0 {
            let name_at = u32::from_le_bytes([sym[0], sym[1], sym[2], sym[3]]) as usize;
            let value = u32::from_le_bytes([sym[4], sym[5], sym[6], sym[7]]);
            let kind = sym[12] & 0xf;
            let section = u16::from_le_bytes([sym[14], sym[15]]);
            // Keep labels, data and functions that are defined in this file.
            if kind > 2 || section == 0 {
                continue;
            }
            let name = names.get(name_at..).and_then(|n| n.split(|b| *b == 0).next());
            let name = String::from_utf8_lossy(name.unwrap_or_default()).into_owned();
            // Names starting with "$" or ".L" are compiler bookkeeping.
            if !name.is_empty() && !name.starts_with('$') && !name.starts_with(".L") {
                symbols.push((value, name));
            }
        }
        break; // a file has at most one symbol table
    }
    symbols.sort();
    Ok(symbols)
}
