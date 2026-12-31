/// Unix benchmark samples. Only the final percentile report needs the history.
pub(super) struct LatencyStats {
    pub(super) samples: Vec<f64>,
    sum: f64,
    pub(super) min: f64,
    pub(super) max: f64,
}

impl Default for LatencyStats {
    fn default() -> Self {
        Self {
            samples: Vec::new(),
            sum: -0.0,
            min: f64::INFINITY,
            max: f64::NEG_INFINITY,
        }
    }
}

impl LatencyStats {
    pub(super) fn record(&mut self, latency_ms: f64) {
        self.samples.push(latency_ms);
        self.sum += latency_ms;
        self.min = self.min.min(latency_ms);
        self.max = self.max.max(latency_ms);
    }

    pub(super) fn average(&self) -> f64 {
        self.sum / self.samples.len() as f64
    }
}

#[cfg(test)]
mod tests {
    use super::LatencyStats;

    #[test]
    fn starts_with_no_samples_to_report() {
        assert!(LatencyStats::default().samples.is_empty());
    }

    #[test]
    fn each_prefix_matches_the_previous_batch_calculation() {
        let cases: &[&[f64]] = &[
            &[0.0],
            &[4.0, 1.0, 4.0, 2.0],
            &[0.001, 45.785, 0.003, 0.001, 99297.001],
        ];
        for latencies in cases {
            let mut stats = LatencyStats::default();
            for (i, &latency) in latencies.iter().enumerate() {
                stats.record(latency);
                let prefix = &latencies[..=i];
                let average = prefix.iter().sum::<f64>() / prefix.len() as f64;
                assert!((stats.average() - average).abs() < 1e-9);
                assert_eq!(
                    stats.min,
                    prefix.iter().copied().fold(f64::INFINITY, f64::min)
                );
                assert_eq!(
                    stats.max,
                    prefix.iter().copied().fold(f64::NEG_INFINITY, f64::max)
                );
                assert_eq!(stats.samples, prefix);
            }
        }
    }
}
