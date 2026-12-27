//! The cache against hand calculation and against a second model.

use apex_archlab::{Access, Cache, CacheConfig, CacheStats, Replacement, WritePolicy};
use std::collections::VecDeque;

const SMALL: CacheConfig = CacheConfig {
    size: 64,
    line: 16,
    ways: 1,
    replacement: Replacement::Lru,
    write: WritePolicy::Back,
};

fn cache(config: CacheConfig) -> Cache {
    Cache::new(config).unwrap()
}

/// Read the addresses in order; `true` for each hit.
fn hits(config: CacheConfig, addresses: &[u32]) -> Vec<bool> {
    let mut c = cache(config);
    addresses.iter().map(|a| c.read(*a).hit).collect()
}

#[test]
fn addresses_are_split_into_tag_index_and_offset() {
    let c = cache(CacheConfig { size: 4096, line: 32, ways: 2, ..SMALL });
    assert_eq!(c.config().sets(), 64);
    // 5 offset bits and 6 index bits leave a 21-bit tag.
    let addr = 0x8000_1234u32;
    assert_eq!(c.locate(addr), (addr >> 11, (addr >> 5) & 63));
    assert_eq!(c.locate(u32::MAX), (0x1f_ffff, 63));
}

#[test]
fn a_line_brings_its_neighbours() {
    assert_eq!(hits(SMALL, &[0, 4, 15, 16, 0]), [false, true, true, false, true]);
}

#[test]
fn addresses_one_cache_size_apart_collide_when_direct_mapped() {
    let ping_pong = [0, 64, 0, 64, 0, 64];
    assert_eq!(hits(SMALL, &ping_pong), [false; 6]);
    let two_way = CacheConfig { ways: 2, ..SMALL };
    assert_eq!(hits(two_way, &ping_pong), [false, false, true, true, true, true]);
}

/// A is used again before C arrives. LRU keeps it; FIFO throws it out because
/// it came first.
#[test]
fn lru_and_fifo_choose_different_victims() {
    let (a, b, c) = (0, 32, 64);
    let config = CacheConfig { size: 32, ways: 2, ..SMALL };
    let sequence = [a, b, a, c, a];
    assert_eq!(hits(config, &sequence), [false, false, true, false, true]);
    let fifo = CacheConfig { replacement: Replacement::Fifo, ..config };
    assert_eq!(hits(fifo, &sequence), [false, false, true, false, false]);
}

#[test]
fn write_back_saves_the_line_only_when_it_leaves() {
    let mut c = cache(SMALL);
    assert_eq!(c.write(0, 4), Access { hit: false, filled: true, evicted: None });
    assert!(c.write(4, 4).hit);
    assert_eq!(c.stats().writebacks, 0);
    assert_eq!(c.read(64).evicted, Some(0), "the changed line has to go");
    assert_eq!(c.read(128).evicted, Some(64), "this one was never changed");
    let expected = CacheStats {
        reads: 2,
        read_misses: 2,
        writes: 2,
        write_misses: 1,
        evictions: 2,
        writebacks: 1,
        traffic: 3 * 16 + 16,
    };
    assert_eq!(*c.stats(), expected);
}

#[test]
fn write_through_sends_every_store_to_memory() {
    let mut c = cache(CacheConfig { write: WritePolicy::Through, ..SMALL });
    assert_eq!(c.write(0, 4), Access { hit: false, filled: false, evicted: None });
    assert!(!c.read(0).hit, "a store that misses does not load the line");
    assert!(c.write(0, 1).hit);
    c.read(64);
    let s = *c.stats();
    assert_eq!((s.evictions, s.writebacks), (1, 0));
    assert_eq!(s.traffic, 4 + 1 + 2 * 16);
}

#[test]
fn impossible_shapes_are_refused() {
    for (config, word) in [
        (CacheConfig { size: 3000, ..SMALL }, "size"),
        (CacheConfig { size: 0, ..SMALL }, "size"),
        (CacheConfig { line: 24, ..SMALL }, "line"),
        (CacheConfig { line: 2, ..SMALL }, "line"),
        (CacheConfig { ways: 3, ..SMALL }, "ways"),
        (CacheConfig { ways: 8, ..SMALL }, "ways"),
        (CacheConfig { size: 1 << 31, ..SMALL }, "size"),
    ] {
        let error = Cache::new(config).unwrap_err();
        assert!(error.contains(word), "{config:?}: {error}");
    }
}

#[test]
fn no_accesses_means_no_miss_rate() {
    assert_eq!(cache(SMALL).stats().miss_rate(), None);
}

/// The same cache written another way: every set is a queue of lines, with
/// the next one to leave at the front.
fn queues(config: CacheConfig, accesses: &[(u32, bool)]) -> (Vec<bool>, u64, u64) {
    let sets = config.size / config.line / config.ways;
    let mut queues = vec![VecDeque::<(u32, bool)>::new(); sets as usize];
    let (mut hits, mut evictions, mut writebacks) = (Vec::new(), 0, 0);
    let back = config.write == WritePolicy::Back;
    for (addr, store) in accesses {
        let line = addr / config.line;
        let queue = &mut queues[(line % sets) as usize];
        let found = queue.iter().position(|(l, _)| *l == line);
        hits.push(found.is_some());
        if let Some(at) = found {
            queue[at].1 |= *store && back;
            if config.replacement == Replacement::Lru {
                let used = queue.remove(at).unwrap();
                queue.push_back(used);
            }
        } else if back || !store {
            if queue.len() as u32 == config.ways {
                let (_, dirty) = queue.pop_front().unwrap();
                evictions += 1;
                writebacks += u64::from(dirty);
            }
            queue.push_back((line, *store && back));
        }
    }
    (hits, evictions, writebacks)
}

#[test]
fn both_models_agree_for_every_shape_and_policy() {
    let mut state = 0x1234_5678_9abc_def1u64;
    let mut random = |limit: u64| {
        state ^= state << 13;
        state ^= state >> 7;
        state ^= state << 17;
        state % limit
    };
    let mut shapes = 0;
    for size in [64, 256, 1024] {
        for line in [4, 16, 64] {
            for ways in [1, 2, 4, 16] {
                if line * ways > size {
                    continue;
                }
                for replacement in [Replacement::Lru, Replacement::Fifo] {
                    for write in [WritePolicy::Back, WritePolicy::Through] {
                        let config = CacheConfig { size, line, ways, replacement, write };
                        // About three times the cache, at both ends of the
                        // address space.
                        let accesses: Vec<(u32, bool)> = (0..5000)
                            .map(|_| {
                                let addr = random(3 * u64::from(size)) as u32 & !3;
                                let high = if random(2) == 0 { 0 } else { 0xffff_f000 };
                                ((addr % 0x1000) | high, random(3) == 0)
                            })
                            .collect();
                        let mut c = cache(config);
                        let ours: Vec<bool> = accesses
                            .iter()
                            .map(|(a, store)| if *store { c.write(*a, 4) } else { c.read(*a) }.hit)
                            .collect();
                        let (hits, evictions, writebacks) = queues(config, &accesses);
                        assert_eq!(ours, hits, "{config:?}");
                        let stats = c.stats();
                        assert_eq!((stats.evictions, stats.writebacks), (evictions, writebacks));
                        shapes += 1;
                    }
                }
            }
        }
    }
    assert_eq!(shapes, 31 * 4);
}
