use crate::core::summarize as core_summarize;
use crate::error::AppError;
use crate::models::from_core;
use tauri::async_runtime;

/// Wrapper tipado que devuelve una IPC `Result<StatisticsSummaryDTO, AppError>`.
/// El frontend recibe siempre `Result` y muestra errores identificables.
#[tauri::command]
pub async fn calculate_statistics(
    values: Vec<f64>,
) -> Result<crate::models::StatisticsSummaryDTO, AppError> {
    // Validación de longitud antes de bloquear (barata, sin alocar 1M si no es necesario)
    // Nota: el core también valida, pero esto evita el spawn_blocking para casos triviales.
    if values.is_empty() {
        return Err(AppError::EmptyInput);
    }
    if values.len() > 1_000_000 {
        return Err(AppError::TooManyValues);
    }

    // Ejecución CPU-bound fuera del executor asíncrono (spawn_blocking)
    // El core valida valores no finitos y longitud; propagamos sus errores.
    let stats_result = async_runtime::spawn_blocking(move || core_summarize(&values)).await;

    // stats_result: Result<Result<Statistics, AppError>, JoinError>
    // Desenredar: JoinError -> Internal, AppError -> propagar
    let core_stats = match stats_result {
        Ok(Ok(stats)) => stats,
        Ok(Err(app_err)) => return Err(app_err),
        Err(_) => {
            return Err(AppError::Internal {
                message: "spawn_blocking join error".into(),
            });
        }
    };

    // Convertir core::Statistics → DTO
    let dto = from_core(core_stats).map_err(|e| {
        // Interno: mapear error de conversión a internal
        AppError::Internal {
            message: format!("conversion error: {}", e),
        }
    })?;

    Ok(dto)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::summarize;

    #[test]
    fn test_calculate_statistics_empty() {
        let result = async_runtime::block_on(calculate_statistics(vec![]));
        assert!(result.is_err());
        let (code, msg) = result.unwrap_err().to_ipc();
        assert_eq!(code, "empty_input");
        assert_eq!(msg, "empty input");
    }

    #[test]
    fn test_calculate_statistics_too_many() {
        let big: Vec<f64> = vec![1.0; 1_000_001];
        let result = async_runtime::block_on(calculate_statistics(big));
        assert!(result.is_err());
        let (code, _) = result.unwrap_err().to_ipc();
        assert_eq!(code, "too_many_values");
    }

    #[test]
    fn test_calculate_statistics_non_finite() {
        let vals = vec![1.0, f64::NAN, 3.0];
        let result = async_runtime::block_on(calculate_statistics(vals));
        assert!(result.is_err());
        let (code, msg) = result.unwrap_err().to_ipc();
        assert_eq!(code, "non_finite_value");
        assert!(msg.contains("index 1")); // NAN está en posición 1 (0-based)
    }

    #[test]
    fn test_calculate_statistics_valid() {
        let vals = vec![1.0, 2.0, 3.0, 4.0, 5.0];
        let result = async_runtime::block_on(calculate_statistics(vals));
        assert!(result.is_ok());
        let dto = result.unwrap();
        assert_eq!(dto.count, 5);
        assert_eq!(dto.sum, 15.0);
        assert_eq!(dto.mean, 3.0);
        // mediana de 5 valores ordenados es el tercero: 3.0
        assert_eq!(dto.median, 3.0);
        assert_eq!(dto.min, 1.0);
        assert_eq!(dto.max, 5.0);
        // stdDev poblacional: var = ((1-3)^2+(2-3)^2+(3-3)^2+(4-3)^2+(5-3)^2)/5 = 10/5 = 2; std = sqrt(2)
        assert!((dto.std_dev - 2.0_f64.sqrt()).abs() < f64::EPSILON);
    }

    #[test]
    fn test_calculate_statistics_single() {
        let result = async_runtime::block_on(calculate_statistics(vec![42.0]));
        assert!(result.is_ok());
        let dto = result.unwrap();
        assert_eq!(dto.count, 1);
        assert_eq!(dto.sum, 42.0);
        assert_eq!(dto.mean, 42.0);
        assert_eq!(dto.median, 42.0);
        assert_eq!(dto.min, 42.0);
        assert_eq!(dto.max, 42.0);
        assert_eq!(dto.std_dev, 0.0);
    }

    #[test]
    fn test_core_summarize_works() {
        let stats = summarize(&[1.0, 2.0, 3.0]).unwrap();
        let _dto = from_core(stats).unwrap();
    }
}
