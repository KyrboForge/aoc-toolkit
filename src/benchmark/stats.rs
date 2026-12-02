/// Largest sample that fits in the interoperable JSON integer range (2⁵³ − 1).
pub const MAX_SAMPLE_NS: u64 = (1 << 53) - 1;

/// Summary of a nonempty series of timings in integer nanoseconds.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Statistics {
    pub samples: usize,
    pub min_ns: u64,
    pub median_ns: u64,
    pub mean_ns: u64,
    pub max_ns: u64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum StatisticsError {
    #[error("At least one timing sample is required")]
    EmptySamples,
    #[error("Timing samples must be at most {MAX_SAMPLE_NS} nanoseconds")]
    SampleTooLarge,
}

impl Statistics {
    /// Summarizes the samples without changing their order.
    ///
    /// The mean rounds to the nearest nanosecond, with ties rounded up.
    /// The median is the middle sample for an odd count, or the average of
    /// the two middle samples rounded the same way for an even count.
    ///
    /// # Errors
    ///
    /// Returns an error for an empty series or a sample above [`MAX_SAMPLE_NS`].
    pub fn from_samples(samples: &[u64]) -> Result<Self, StatisticsError> {
        if samples.is_empty() {
            return Err(StatisticsError::EmptySamples);
        }
        if samples.iter().any(|&sample| sample > MAX_SAMPLE_NS) {
            return Err(StatisticsError::SampleTooLarge);
        }

        let count = samples.len();
        let sum: u128 = samples.iter().copied().map(u128::from).sum();
        let mut sorted = samples.to_vec();
        sorted.sort_unstable();
        let middle = count / 2;
        let median_ns = if count.is_multiple_of(2) {
            let middle_sum = u128::from(sorted[middle - 1]) + u128::from(sorted[middle]);
            rounded_average(middle_sum, 2)
        } else {
            sorted[middle]
        };

        Ok(Self {
            samples: count,
            min_ns: sorted[0],
            median_ns,
            mean_ns: rounded_average(sum, count as u128),
            max_ns: sorted[count - 1],
        })
    }

    /// Returns `true` when the fields could have been produced by
    /// [`Statistics::from_samples`] for `samples` values.
    ///
    /// Checks only provable invariants: ordering and bounds, the exact values for
    /// one, two, three or all-equal samples, and the range of the rounded mean.
    #[must_use]
    pub fn is_consistent(&self) -> bool {
        let (min, med, mean, max) = (self.min_ns, self.median_ns, self.mean_ns, self.max_ns);
        if self.samples == 0 || max > MAX_SAMPLE_NS || !(min <= med && med <= max) {
            return false;
        }
        if !(min <= mean && mean <= max) {
            return false;
        }
        if self.samples == 1 || min == max {
            return min == med && med == mean;
        }
        let (min, med, max) = (u128::from(min), u128::from(med), u128::from(max));
        let count = self.samples as u128;
        let mean = u128::from(mean);
        if self.samples == 2 {
            let expected = (min + max).div_ceil(2);
            return med == expected && mean == expected;
        }
        // The sum lies between one extreme repeated and the other, with min and max present.
        let sum_lo = max + (count - 1) * min;
        let sum_hi = min + (count - 1) * max;
        let round = |sum: u128| (sum + count / 2) / count;
        if self.samples == 3 {
            return mean == round(min + med + max);
        }
        (round(sum_lo)..=round(sum_hi)).contains(&mean)
    }
}

fn rounded_average(sum: u128, count: u128) -> u64 {
    u64::try_from((sum + count / 2) / count).expect("average is bounded by the largest sample")
}

#[cfg(test)]
mod tests {
    use super::{MAX_SAMPLE_NS, Statistics, StatisticsError};

    #[test]
    fn odd_sample_count_uses_middle_value_without_mutating_input() {
        let input = [10, 0, 3];
        let stats = Statistics::from_samples(&input).unwrap();
        assert_eq!(
            stats,
            Statistics {
                samples: 3,
                min_ns: 0,
                median_ns: 3,
                mean_ns: 4,
                max_ns: 10,
            }
        );
        assert_eq!(input, [10, 0, 3]);
    }

    #[test]
    fn even_median_and_mean_round_half_up() {
        assert_eq!(
            Statistics::from_samples(&[7, 1, 0, 2]).unwrap(),
            Statistics {
                samples: 4,
                min_ns: 0,
                median_ns: 2,
                mean_ns: 3,
                max_ns: 7,
            }
        );
    }

    #[test]
    fn single_and_equal_samples_keep_their_value() {
        for input in [&[7][..], &[7, 7, 7, 7][..]] {
            assert_eq!(
                Statistics::from_samples(input).unwrap(),
                Statistics {
                    samples: input.len(),
                    min_ns: 7,
                    median_ns: 7,
                    mean_ns: 7,
                    max_ns: 7,
                }
            );
        }
    }

    #[test]
    fn averages_large_samples_without_overflow() {
        let mut input = vec![MAX_SAMPLE_NS; 100_000];
        input[..50_000].fill(MAX_SAMPLE_NS - 1);
        assert_eq!(
            Statistics::from_samples(&input).unwrap(),
            Statistics {
                samples: 100_000,
                min_ns: MAX_SAMPLE_NS - 1,
                median_ns: MAX_SAMPLE_NS,
                mean_ns: MAX_SAMPLE_NS,
                max_ns: MAX_SAMPLE_NS,
            }
        );
    }

    #[test]
    fn consistency_accepts_computed_and_rejects_impossible_statistics() {
        for input in [
            &[7][..],
            &[7, 7, 7][..],
            &[10, 0, 3][..],
            &[7, 1, 0, 2][..],
            &[0, 1][..],
        ] {
            assert!(Statistics::from_samples(input).unwrap().is_consistent());
        }
        let ok = Statistics::from_samples(&[10, 0, 3, 4, 20]).unwrap();
        assert!(ok.is_consistent());
        let bad = [
            Statistics { samples: 0, ..ok },
            Statistics {
                median_ns: 21,
                ..ok
            },
            Statistics { mean_ns: 21, ..ok },
            Statistics {
                max_ns: MAX_SAMPLE_NS + 1,
                ..ok
            },
            Statistics { samples: 1, ..ok },
            Statistics {
                samples: 2,
                median_ns: 10,
                mean_ns: 11,
                ..ok
            },
            Statistics {
                samples: 3,
                median_ns: 3,
                mean_ns: 5,
                ..ok
            },
            Statistics {
                min_ns: 5,
                median_ns: 5,
                mean_ns: 6,
                max_ns: 5,
                ..ok
            },
        ];
        for stats in bad {
            assert!(!stats.is_consistent(), "{stats:?}");
        }
    }

    #[test]
    fn rejects_missing_or_oversized_samples() {
        assert_eq!(
            Statistics::from_samples(&[]),
            Err(StatisticsError::EmptySamples)
        );
        assert_eq!(
            Statistics::from_samples(&[1, MAX_SAMPLE_NS + 1]),
            Err(StatisticsError::SampleTooLarge)
        );
    }
}
