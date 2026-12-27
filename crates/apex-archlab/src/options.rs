//! Designs written as text and results written as JSON, shared by the `apex`
//! command and APEX Studio.

use crate::WritePolicy;
use crate::{CacheConfig, CacheStats, Cause, Config, PredictorKind, Replacement, Report};

impl Config {
    /// Change one setting, for example `set("dcache", "4k:32:2:fifo")`.
    pub fn set(&mut self, name: &str, value: &str) -> Result<(), String> {
        match name {
            "icache" => self.icache = cache(value)?,
            "dcache" => self.dcache = cache(value)?,
            "miss" => self.miss_penalty = parse_number(value)?,
            "predictor" => self.predictor = predictor(value)?,
            "multiply" => self.multiply = parse_number(value)?,
            "divide" => self.divide = parse_number(value)?,
            "forwarding" => {
                self.forwarding = match value {
                    "yes" => true,
                    "no" => false,
                    _ => return Err(format!("forwarding is yes or no, not {value}")),
                }
            }
            _ => return Err(format!("unknown setting {name}")),
        }
        Ok(())
    }
}

/// A number, optionally with k for 1024.
pub fn parse_number(text: &str) -> Result<u32, String> {
    let (digits, factor) = match text.strip_suffix(['k', 'K']) {
        Some(digits) => (digits, 1024),
        None => (text, 1),
    };
    let n = digits.parse::<u32>().ok().and_then(|n| n.checked_mul(factor));
    n.ok_or(format!("not a suitable number: {text}"))
}

fn cache(text: &str) -> Result<Option<CacheConfig>, String> {
    if text == "none" {
        return Ok(None);
    }
    let parts: Vec<&str> = text.split(':').collect();
    let [size, line, ways, policies @ ..] = parts.as_slice() else {
        return Err(format!("a cache is written size:line:ways, not {text}"));
    };
    let mut config = CacheConfig {
        size: parse_number(size)?,
        line: parse_number(line)?,
        ways: parse_number(ways)?,
        replacement: Replacement::Lru,
        write: WritePolicy::Back,
    };
    for policy in policies {
        match *policy {
            "lru" => config.replacement = Replacement::Lru,
            "fifo" => config.replacement = Replacement::Fifo,
            "back" => config.write = WritePolicy::Back,
            "through" => config.write = WritePolicy::Through,
            _ => return Err(format!("unknown cache policy {policy}")),
        }
    }
    Ok(Some(config))
}

fn predictor(text: &str) -> Result<PredictorKind, String> {
    let (name, entries) = match text.split_once(':') {
        Some((name, n)) => (name, parse_number(n)?),
        None => (text, 256),
    };
    Ok(match name {
        "not-taken" => PredictorKind::NotTaken,
        "taken" => PredictorKind::Taken,
        "backward" => PredictorKind::Backward,
        "one-bit" => PredictorKind::OneBit { entries },
        "two-bit" => PredictorKind::TwoBit { entries },
        _ => return Err(format!("unknown predictor {name}")),
    })
}

impl Report {
    /// `finished` says whether the program ran to a successful end.
    pub fn to_json(&self, finished: bool) -> String {
        let r = self;
        let cache = |stats: Option<CacheStats>| {
            stats.map_or("null".into(), |s| {
                format!(
                    "{{\"reads\":{},\"read_misses\":{},\"writes\":{},\"write_misses\":{},\
                 \"evictions\":{},\"writebacks\":{},\"traffic\":{}}}",
                    s.reads,
                    s.read_misses,
                    s.writes,
                    s.write_misses,
                    s.evictions,
                    s.writebacks,
                    s.traffic
                )
            })
        };
        let lost = |cause: Cause| r.lost[cause as usize];
        format!(
        "{{\"finished\":{},\"instructions\":{},\"cycles\":{},\"lost\":{{\"data\":{},\"control\":{},\
         \"fetch\":{},\"memory\":{},\"execute\":{}}},\"branches\":{},\"taken\":{},\
         \"mispredicted\":{},\"device_accesses\":{},\"exceptions\":{},\"interrupts\":{},\
         \"icache\":{},\"dcache\":{}}}",
        finished,
        r.instructions,
        r.cycles,
        lost(Cause::Data),
        lost(Cause::Control),
        lost(Cause::Fetch),
        lost(Cause::Memory),
        lost(Cause::Execute),
        r.branches,
        r.taken,
        r.mispredicted,
        r.device_accesses,
        r.exceptions,
        r.interrupts,
        cache(r.icache),
        cache(r.dcache),
    )
    }
}
