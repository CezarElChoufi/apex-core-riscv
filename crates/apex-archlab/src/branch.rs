//! Guessing whether a conditional branch will be taken.

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PredictorKind {
    /// Never taken.
    NotTaken,
    /// Always taken.
    Taken,
    /// Taken if it jumps backwards, as the branch at the end of a loop does.
    Backward,
    /// Whatever this branch did last time.
    OneBit { entries: u32 },
    /// A counter from 0 to 3 per branch. It takes two surprises in a row to
    /// change a firm opinion.
    TwoBit { entries: u32 },
}

#[derive(Clone, Debug)]
pub struct Predictor {
    kind: PredictorKind,
    /// One counter per entry. Branches whose addresses differ by a multiple
    /// of the table size share one.
    table: Vec<u8>,
}

impl Predictor {
    pub fn new(kind: PredictorKind) -> Result<Predictor, String> {
        let entries = match kind {
            PredictorKind::OneBit { entries } | PredictorKind::TwoBit { entries } => entries,
            _ => 1,
        };
        if !entries.is_power_of_two() || entries > 1 << 20 {
            return Err(format!(
                "predictor entries must be a power of two up to 1048576, not {entries}"
            ));
        }
        // Counters start at "probably not taken".
        let start = u8::from(matches!(kind, PredictorKind::TwoBit { .. }));
        Ok(Predictor { kind, table: vec![start; entries as usize] })
    }

    fn entry(&self, pc: u32) -> usize {
        (pc >> 2) as usize & (self.table.len() - 1)
    }

    /// `offset` is the distance the branch would jump.
    pub fn predict(&self, pc: u32, offset: u32) -> bool {
        match self.kind {
            PredictorKind::NotTaken => false,
            PredictorKind::Taken => true,
            PredictorKind::Backward => (offset as i32) < 0,
            PredictorKind::OneBit { .. } => self.table[self.entry(pc)] != 0,
            PredictorKind::TwoBit { .. } => self.table[self.entry(pc)] >= 2,
        }
    }

    /// Learn what the branch really did.
    pub fn update(&mut self, pc: u32, taken: bool) {
        let entry = self.entry(pc);
        let counter = &mut self.table[entry];
        match self.kind {
            PredictorKind::OneBit { .. } => *counter = u8::from(taken),
            PredictorKind::TwoBit { .. } if taken => *counter = (*counter + 1).min(3),
            PredictorKind::TwoBit { .. } => *counter = counter.saturating_sub(1),
            _ => {}
        }
    }
}
