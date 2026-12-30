#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct MemoryUsage {
    pub total_bytes: u64,
    pub used_bytes: u64,
    pub available_bytes: u64,
}

impl MemoryUsage {
    pub fn from_kib(total_kib: u64, available_kib: u64) -> Option<Self> {
        if total_kib == 0 || available_kib > total_kib {
            return None;
        }

        let total_bytes = total_kib.checked_mul(1024)?;
        let available_bytes = available_kib.checked_mul(1024)?;
        Some(Self {
            total_bytes,
            used_bytes: total_bytes - available_bytes,
            available_bytes,
        })
    }

    pub fn used_fraction(self) -> f32 {
        if self.total_bytes == 0 {
            0.0
        } else {
            (self.used_bytes as f64 / self.total_bytes as f64) as f32
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct StorageSummary {
    pub total_bytes: u64,
    pub used_bytes: u64,
    pub free_bytes: u64,
}

impl StorageSummary {
    pub fn used_fraction(self) -> f32 {
        if self.total_bytes == 0 {
            0.0
        } else {
            (self.used_bytes as f64 / self.total_bytes as f64) as f32
        }
    }
}

pub fn summarize_storage<I>(volumes: I) -> StorageSummary
where
    I: IntoIterator<Item = (u64, u64)>,
{
    let (total_bytes, free_bytes) = volumes.into_iter().fold(
        (0u64, 0u64),
        |(total, free), (volume_total, volume_free)| {
            (
                total.saturating_add(volume_total),
                free.saturating_add(volume_free.min(volume_total)),
            )
        },
    );

    StorageSummary {
        total_bytes,
        used_bytes: total_bytes.saturating_sub(free_bytes),
        free_bytes,
    }
}

#[cfg(test)]
mod tests {
    use super::{summarize_storage, MemoryUsage, StorageSummary};

    const GIB: u64 = 1024 * 1024 * 1024;

    #[test]
    fn memory_snapshot_reports_used_and_available_bytes_and_fraction() {
        let memory = MemoryUsage::from_kib(16 * 1024 * 1024, 4 * 1024 * 1024).unwrap();

        assert_eq!(memory.total_bytes, 16 * GIB);
        assert_eq!(memory.used_bytes, 12 * GIB);
        assert_eq!(memory.available_bytes, 4 * GIB);
        assert!((memory.used_fraction() - 0.75).abs() < f32::EPSILON);
    }

    #[test]
    fn memory_snapshot_rejects_missing_or_inconsistent_values() {
        assert_eq!(MemoryUsage::from_kib(0, 0), None);
        assert_eq!(MemoryUsage::from_kib(100, 101), None);
    }

    #[test]
    fn storage_summary_aggregates_volumes_and_clamps_invalid_free_space() {
        let summary = summarize_storage([
            (100 * GIB, 40 * GIB),
            (300 * GIB, 100 * GIB),
            (50 * GIB, 60 * GIB),
        ]);

        assert_eq!(
            summary,
            StorageSummary {
                total_bytes: 450 * GIB,
                used_bytes: 260 * GIB,
                free_bytes: 190 * GIB,
            }
        );
        assert!((summary.used_fraction() - (260.0 / 450.0)).abs() < f32::EPSILON);
    }

    #[test]
    fn empty_storage_summary_is_zeroed() {
        assert_eq!(summarize_storage([]), StorageSummary::default());
    }
}
