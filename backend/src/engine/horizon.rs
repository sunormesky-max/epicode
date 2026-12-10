//! Horizon cadence for the central scheduler.
//!
//! A fixed tick is a metronome. Horizon treats the next beat as a prediction:
//! coast when the field is quiet, attend when something moved. Overlapping
//! work is not dropped silently; the missed beat is counted so a persisting
//! backlog stays visible in observability.

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HorizonPhase {
    Coast,
    Attend,
}

impl HorizonPhase {
    pub fn as_str(self) -> &'static str {
        match self {
            HorizonPhase::Coast => "coast",
            HorizonPhase::Attend => "attend",
        }
    }
}

#[derive(Debug, Clone, Copy)]
pub struct HorizonPlan {
    pub phase: HorizonPhase,
    pub sleep_ms: u64,
    pub pressure: f64,
}

#[derive(Debug, Clone)]
pub struct Horizon {
    base_ms: u64,
    pressure: f64,
    phase: HorizonPhase,
    /// Cumulative beats skipped because a prior cycle still held the gate.
    missed_beats: u64,
}

impl Horizon {
    pub fn new(base_ms: u64) -> Self {
        Self {
            base_ms: base_ms.max(50),
            pressure: 0.0,
            phase: HorizonPhase::Coast,
            missed_beats: 0,
        }
    }

    pub fn set_base_ms(&mut self, base_ms: u64) {
        self.base_ms = base_ms.max(50);
    }

    pub fn note_stimulus(&mut self, weight: f64) {
        self.pressure = (self.pressure + weight.clamp(0.0, 1.0)).min(1.0);
    }

    pub fn note_defer(&mut self) {
        self.missed_beats = self.missed_beats.saturating_add(1);
    }

    pub fn plan(&mut self) -> HorizonPlan {
        // 空间安静(压力 < 0.18)时拉长到 3 倍间隔; 有写入后回到基础间隔。
        let phase = if self.pressure >= 0.18 {
            HorizonPhase::Attend
        } else {
            HorizonPhase::Coast
        };
        let stretch = match phase {
            HorizonPhase::Coast => 3,
            HorizonPhase::Attend => 1,
        };
        let sleep_ms = self
            .base_ms
            .saturating_mul(stretch)
            .clamp(self.base_ms, self.base_ms.saturating_mul(4));
        self.pressure *= 0.82;
        self.phase = phase;
        HorizonPlan {
            phase,
            sleep_ms,
            pressure: self.pressure,
        }
    }

    pub fn phase(&self) -> HorizonPhase {
        self.phase
    }
    pub fn pressure(&self) -> f64 {
        self.pressure
    }

    pub fn missed_beats(&self) -> u64 {
        self.missed_beats
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn quiet_field_coasts_and_stretches() {
        let mut horizon = Horizon::new(1000);
        let plan = horizon.plan();
        assert_eq!(plan.phase, HorizonPhase::Coast);
        assert_eq!(plan.sleep_ms, 3000);
    }

    #[test]
    fn a_creation_attends_then_the_field_cools_down() {
        let mut horizon = Horizon::new(1000);
        horizon.note_stimulus(0.4);
        let plan = horizon.plan();
        assert_eq!(plan.phase, HorizonPhase::Attend);
        assert_eq!(plan.sleep_ms, 1000);
        // 压力每拍 ×0.82: 没有新写入时几个节拍后回到 coast
        let beats_to_coast = (1..20)
            .find(|_| horizon.plan().phase == HorizonPhase::Coast)
            .expect("field must cool down without new stimuli");
        assert!((3..=8).contains(&beats_to_coast), "{beats_to_coast}");
    }

    #[test]
    fn defer_is_counted_for_observability() {
        let mut horizon = Horizon::new(1000);
        assert_eq!(horizon.missed_beats(), 0);
        horizon.note_defer();
        horizon.note_defer();
        assert_eq!(horizon.missed_beats(), 2);
    }
}
