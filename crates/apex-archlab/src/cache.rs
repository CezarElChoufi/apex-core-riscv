//! A set-associative cache.
//!
//! The model tracks which lines are present, not their contents: the data
//! always comes from the functional processor, which is never wrong.

/// Which line leaves a full set.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Replacement {
    /// The one that was not used for the longest time.
    Lru,
    /// The one that has been there longest, used or not.
    Fifo,
}

/// What happens to stores.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WritePolicy {
    /// Stores change only the cache. A changed ("dirty") line is written to
    /// memory when it is evicted. A store that misses first loads the line.
    Back,
    /// Every store also goes to memory. A store that misses leaves the cache
    /// as it is.
    Through,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CacheConfig {
    pub size: u32,
    pub line: u32,
    /// Lines per set: 1 is direct-mapped, `size / line` fully associative.
    pub ways: u32,
    pub replacement: Replacement,
    pub write: WritePolicy,
}

impl CacheConfig {
    pub const fn sets(&self) -> u32 {
        self.size / (self.line * self.ways)
    }

    fn check(&self) -> Result<(), String> {
        let CacheConfig { size, line, ways, .. } = *self;
        for (what, n) in [("size", size), ("line size", line), ("number of ways", ways)] {
            if !n.is_power_of_two() {
                return Err(format!("cache {what} must be a power of two, not {n}"));
            }
        }
        if !(4..=4096).contains(&line) {
            return Err(format!("cache line size must be from 4 to 4096 bytes, not {line}"));
        }
        if size > 64 << 20 {
            return Err(format!("cache size must be at most 64 MiB, not {size} bytes"));
        }
        if u64::from(line) * u64::from(ways) > u64::from(size) {
            return Err(format!("{ways} ways of {line} bytes do not fit in {size} bytes"));
        }
        Ok(())
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct CacheStats {
    pub reads: u64,
    pub read_misses: u64,
    pub writes: u64,
    pub write_misses: u64,
    /// Lines thrown out to make room.
    pub evictions: u64,
    /// Evicted lines that had to be written to memory first.
    pub writebacks: u64,
    /// Bytes moved between this cache and memory, in both directions.
    pub traffic: u64,
}

impl CacheStats {
    pub fn accesses(&self) -> u64 {
        self.reads + self.writes
    }

    pub fn misses(&self) -> u64 {
        self.read_misses + self.write_misses
    }

    /// `None` if there were no accesses.
    pub fn miss_rate(&self) -> Option<f64> {
        (self.accesses() > 0).then(|| self.misses() as f64 / self.accesses() as f64)
    }
}

/// The outcome of one access.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Access {
    pub hit: bool,
    /// A line was loaded, so the processor had to wait for memory.
    pub filled: bool,
    /// Address of the first byte of a line that was thrown out.
    pub evicted: Option<u32>,
}

#[derive(Clone, Copy, Debug, Default)]
struct Line {
    valid: bool,
    dirty: bool,
    tag: u32,
    /// Last use for LRU, arrival for FIFO.
    stamp: u64,
}

#[derive(Clone, Debug)]
pub struct Cache {
    config: CacheConfig,
    offset_bits: u32,
    index_bits: u32,
    /// All sets in one array, `ways` lines each.
    lines: Vec<Line>,
    clock: u64,
    stats: CacheStats,
}

impl Cache {
    pub fn new(config: CacheConfig) -> Result<Cache, String> {
        config.check()?;
        Ok(Cache {
            config,
            offset_bits: config.line.trailing_zeros(),
            index_bits: config.sets().trailing_zeros(),
            lines: vec![Line::default(); (config.size / config.line) as usize],
            clock: 0,
            stats: CacheStats::default(),
        })
    }

    pub fn config(&self) -> &CacheConfig {
        &self.config
    }

    pub fn stats(&self) -> &CacheStats {
        &self.stats
    }

    /// Split an address into tag and set index. The remaining low bits select
    /// a byte within the line.
    pub fn locate(&self, addr: u32) -> (u32, u32) {
        let line_number = addr >> self.offset_bits;
        let index = line_number & (self.config.sets() - 1);
        (line_number >> self.index_bits, index)
    }

    /// Read at `addr`.
    pub fn read(&mut self, addr: u32) -> Access {
        self.stats.reads += 1;
        let access = self.access(addr, true, false);
        self.stats.read_misses += u64::from(!access.hit);
        access
    }

    /// Write `bytes` bytes at `addr`.
    pub fn write(&mut self, addr: u32, bytes: u32) -> Access {
        self.stats.writes += 1;
        let back = self.config.write == WritePolicy::Back;
        let access = self.access(addr, back, back);
        self.stats.write_misses += u64::from(!access.hit);
        if !back {
            self.stats.traffic += u64::from(bytes);
        }
        access
    }

    fn access(&mut self, addr: u32, allocate: bool, make_dirty: bool) -> Access {
        self.clock += 1;
        let (tag, index) = self.locate(addr);
        let ways = self.config.ways as usize;
        let first = index as usize * ways;
        let set = &mut self.lines[first..first + ways];

        if let Some(line) = set.iter_mut().find(|l| l.valid && l.tag == tag) {
            if self.config.replacement == Replacement::Lru {
                line.stamp = self.clock;
            }
            line.dirty |= make_dirty;
            return Access { hit: true, filled: false, evicted: None };
        }
        if !allocate {
            return Access { hit: false, filled: false, evicted: None };
        }

        // An empty place if there is one, otherwise the smallest stamp.
        let victim = set
            .iter_mut()
            .min_by_key(|l| if l.valid { l.stamp } else { 0 })
            .expect("a set has at least one line");
        let old = *victim;
        *victim = Line { valid: true, dirty: make_dirty, tag, stamp: self.clock };

        self.stats.traffic += u64::from(self.config.line);
        if old.valid {
            self.stats.evictions += 1;
            if old.dirty {
                self.stats.writebacks += 1;
                self.stats.traffic += u64::from(self.config.line);
            }
        }
        let evicted = old.valid.then(|| (old.tag << self.index_bits | index) << self.offset_bits);
        Access { hit: false, filled: true, evicted }
    }
}
