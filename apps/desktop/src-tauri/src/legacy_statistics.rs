//! The `calculate_statistics` scaffold that stays in the desktop host.
//!
//! This module holds the two items the DTO layer could not take with it in F1
//! slice 1.3: `StatisticsSummaryDTO` and `from_core`, which convert
//! [`crate::core::Statistics`] — a host type — into a serialisable shape. Decision
//! D3 classifies `calculate_statistics` as scaffolding that stays in the host
//! until F9 deletes it, so it must not become product API and `architecture-models`
//! must not depend on this crate. The rest of the DTOs, which depend only on the
//! domain, moved to `architecture_models`.
//!
//! **This is deliberate, not leftover debt:** the demo, its command, its core
//! computation and this conversion are removed together in F9, so nothing here is
//! worth rewiring into a layer that is going to lose it.

use crate::core::Statistics;
use serde::{Deserialize, Serialize};

/// DTO serializable para la respuesta IPC `calculate_statistics`.
/// `#[serde(rename_all = "camelCase")]` asegura que las claves sean camelCase
/// (count, sum, mean, median, min, max, stdDev) en lugar de snake_case.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StatisticsSummaryDTO {
    pub count: usize,
    pub sum: f64,
    pub mean: f64,
    pub median: f64,
    pub min: f64,
    pub max: f64,
    pub std_dev: f64,
}

impl From<Statistics> for StatisticsSummaryDTO {
    fn from(s: Statistics) -> Self {
        StatisticsSummaryDTO {
            count: s.count,
            sum: s.sum,
            mean: s.mean,
            median: s.median,
            min: s.min,
            max: s.max,
            std_dev: s.std_dev,
        }
    }
}

/// Convierte un `core::Statistics` en `StatisticsSummaryDTO`.
/// La conversión no puede fallar actualmente, pero la firma permite extenderla.
pub fn from_core(stats: Statistics) -> Result<StatisticsSummaryDTO, &'static str> {
    Ok(StatisticsSummaryDTO {
        count: stats.count,
        sum: stats.sum,
        mean: stats.mean,
        median: stats.median,
        min: stats.min,
        max: stats.max,
        std_dev: stats.std_dev,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::summarize;

    #[test]
    fn test_dto_from_core() {
        let stats = summarize(&[1.0, 2.0, 3.0]).unwrap();
        let dto = from_core(stats.clone()).unwrap();
        let json = serde_json::to_string(&dto).unwrap();
        assert!(json.contains("\"count\""));
        assert!(!json.contains("\"count_\""));
        let parsed: StatisticsSummaryDTO = serde_json::from_str(&json).unwrap();
        assert_eq!(parsed.count, 3);
        assert_eq!(parsed.sum, 6.0);
        assert_eq!(parsed.mean, 2.0);
        assert_eq!(parsed.median, 2.0);
        assert_eq!(parsed.min, 1.0);
        assert_eq!(parsed.max, 3.0);
        assert!((parsed.std_dev - (2.0_f64 / 3.0).sqrt()).abs() < f64::EPSILON);
    }

    #[test]
    fn test_dto_roundtrip() {
        let original = StatisticsSummaryDTO {
            count: 4,
            sum: 10.0,
            mean: 2.5,
            median: 2.5,
            min: 1.0,
            max: 4.0,
            std_dev: 1.25,
        };
        let json = serde_json::to_string(&original).unwrap();
        let recovered: StatisticsSummaryDTO = serde_json::from_str(&json).unwrap();
        assert_eq!(recovered, original);
    }
}
