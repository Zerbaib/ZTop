//! Fixed-size sample history used by the graphs.

use std::collections::VecDeque;

/// Enough samples for a 512 column graph (two samples per braille cell).
const CAPACITY: usize = 1024;

#[derive(Debug, Clone, Default)]
pub struct History {
    samples: VecDeque<f64>,
}

impl History {
    pub fn push(&mut self, value: f64) {
        if self.samples.len() == CAPACITY {
            self.samples.pop_front();
        }
        self.samples.push_back(value);
    }

    /// Returns the sample recorded `age` ticks ago, 0 being the latest one.
    pub fn back(&self, age: usize) -> Option<f64> {
        let index = self.samples.len().checked_sub(age + 1)?;
        self.samples.get(index).copied()
    }

    /// Highest value among the latest `count` samples.
    pub fn peak(&self, count: usize) -> f64 {
        self.samples.iter().rev().take(count).copied().fold(0.0, f64::max)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn drops_the_oldest_samples() {
        let mut history = History::default();
        for i in 0..CAPACITY + 10 {
            history.push(i as f64);
        }
        assert_eq!(history.back(0), Some((CAPACITY + 9) as f64));
        assert_eq!(history.back(CAPACITY - 1), Some(10.0));
        assert_eq!(history.back(CAPACITY), None);
    }

    #[test]
    fn peak_only_looks_at_recent_samples() {
        let mut history = History::default();
        assert_eq!(history.peak(10), 0.0);
        for value in [50.0, 3.0, 7.0] {
            history.push(value);
        }
        assert_eq!(history.peak(2), 7.0);
        assert_eq!(history.peak(3), 50.0);
    }
}
