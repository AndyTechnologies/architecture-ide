use crate::error::AppError;

/// Statistics result structure computed by the core module.
#[derive(Debug, Clone, PartialEq)]
pub struct Statistics {
    pub count: usize,
    pub sum: f64,
    pub mean: f64,
    pub median: f64,
    pub min: f64,
    pub max: f64,
    pub std_dev: f64,
}

/// Core computation: pure function, no Tauri dependency.
/// Returns AppError for empty input, non-finite values, or too many values.
pub fn summarize(values: &[f64]) -> Result<Statistics, AppError> {
    let n = values.len();
    if n == 0 {
        return Err(AppError::EmptyInput);
    }
    if n > 1_000_000 {
        return Err(AppError::TooManyValues);
    }

    // Validación de valores no finitos (detectar índice)
    for (i, &v) in values.iter().enumerate() {
        if v.is_nan() || !v.is_finite() {
            return Err(AppError::NonFiniteValue { idx: i });
        }
    }

    let sum: f64 = values.iter().sum();
    let mean = sum / (n as f64);

    let mut sorted = values.to_vec();
    sorted.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));

    let median = if n % 2 == 1 {
        sorted[n / 2]
    } else {
        let a = sorted[n / 2 - 1];
        let b = sorted[n / 2];
        (a + b) / 2.0
    };

    let min = sorted[0];
    let max = sorted[n - 1];

    // desviación estándar poblacional: sqrt(sum((x-mean)^2) / n)
    let variance: f64 = values.iter().map(|x| (x - mean).powi(2)).sum::<f64>() / (n as f64);
    let std_dev = variance.sqrt();

    Ok(Statistics {
        count: n,
        sum,
        mean,
        median,
        min,
        max,
        std_dev,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_single_value() {
        let stats = summarize(&[5.0]).unwrap();
        assert_eq!(stats.count, 1);
        assert_eq!(stats.sum, 5.0);
        assert_eq!(stats.mean, 5.0);
        assert_eq!(stats.median, 5.0);
        assert_eq!(stats.min, 5.0);
        assert_eq!(stats.max, 5.0);
        assert_eq!(stats.std_dev, 0.0);
    }

    #[test]
    fn test_two_values() {
        let stats = summarize(&[1.0, 3.0]).unwrap();
        assert_eq!(stats.count, 2);
        assert_eq!(stats.sum, 4.0);
        assert_eq!(stats.mean, 2.0);
        // mediana de par es promedio de los dos ordenados: (1+3)/2 = 2.0
        assert!((stats.median - 2.0).abs() < f64::EPSILON);
        assert_eq!(stats.min, 1.0);
        assert_eq!(stats.max, 3.0);
        // stdDev poblacional de [1,3]: mean=2, var=((1-2)^2+(3-2)^2)/2 = (1+1)/2 = 1, std=1
        assert!((stats.std_dev - 1.0).abs() < f64::EPSILON);
    }

    #[test]
    fn test_many_values() {
        let vals = vec![1.0, 2.0, 3.0, 4.0, 5.0];
        let stats = summarize(&vals).unwrap();
        assert_eq!(stats.count, 5);
        assert_eq!(stats.sum, 15.0);
        assert_eq!(stats.mean, 3.0);
        // mediana de 5 valores ordenados es el tercero: 3.0
        assert_eq!(stats.median, 3.0);
        assert_eq!(stats.min, 1.0);
        assert_eq!(stats.max, 5.0);
        // var pobl = ((1-3)^2+(2-3)^2+(3-3)^2+(4-3)^2+(5-3)^2)/5 = (4+1+0+1+4)/5 = 10/5 = 2; std = sqrt(2)
        assert!((stats.std_dev - 2.0_f64.sqrt()).abs() < f64::EPSILON);
    }

    #[test]
    fn test_empty_input() {
        let result = summarize(&[]);
        assert!(result.is_err());
        matches!(result.unwrap_err(), AppError::EmptyInput);
    }

    #[test]
    fn test_too_many_values() {
        let big: Vec<f64> = vec![0.0; 1_000_001];
        let result = summarize(&big);
        assert!(result.is_err());
        matches!(result.unwrap_err(), AppError::TooManyValues);
    }

    #[test]
    fn test_non_finite_values() {
        let vals = vec![1.0, f64::NAN, 3.0];
        let result = summarize(&vals);
        assert!(result.is_err());
        // el índice del NAN es 1 (0-based)
        matches!(result.unwrap_err(), AppError::NonFiniteValue { idx: 1 });
    }

    #[test]
    fn test_negative_and_positive() {
        let stats = summarize(&[-2.0, -1.0, 0.0, 1.0, 2.0]).unwrap();
        assert_eq!(stats.sum, 0.0);
        assert_eq!(stats.mean, 0.0);
        assert_eq!(stats.min, -2.0);
        assert_eq!(stats.max, 2.0);
        // mediana es 0.0 (tercer valor de 5 ordenados)
        assert_eq!(stats.median, 0.0);
        // var = (4+1+0+1+4)/5 = 10/5 = 2; std = sqrt(2)
        assert!((stats.std_dev - 2.0_f64.sqrt()).abs() < f64::EPSILON);
    }
}
