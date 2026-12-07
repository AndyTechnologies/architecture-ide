use crate::error::{AppError, AppErrorIpc};
use architecture_application::{
    ApplicationError, config_service, indexing_service, workspace_service,
};
use architecture_domain::{IndexingConfig, SessionId, WorkspaceId};
use architecture_infrastructure::indexing_coordinator::IndexingCoordinator;
use architecture_models::{
    IndexingConfigDTO, IndexingSessionDTO, SessionIdDTO, WorkspaceDTO, WorkspaceIdDTO,
};
use std::sync::Arc;
use tauri::async_runtime;
use tauri::ipc::Channel;

/// Map the application layer's failure onto the IPC shape the commands return.
///
/// The mapping lives in the host because the `{ code, message }` payload is a host
/// concern: the application reports use-case failures and knows no IPC type. The
/// wire codes stay exactly what they were before the ports existed — everything the
/// application layer reports is `internal`, as it was when the layer returned
/// `AppError::Internal` directly — and the message is carried unchanged, so the
/// frontend sees the same payload for the same failure. A richer code per variant
/// is the transport's job (RFC-001 S5), not this compatibility channel's.
fn to_ipc(error: ApplicationError) -> AppErrorIpc {
    let message = match error {
        ApplicationError::NotFound { message }
        | ApplicationError::InvalidState { message }
        | ApplicationError::Port { message } => message,
    };
    AppErrorIpc::Internal { message }
}

/// Workspace commands
#[tauri::command]
pub async fn open_workspace(
    state: tauri::State<'_, architecture_application::AppState>,
    root_path: String,
) -> Result<WorkspaceDTO, AppErrorIpc> {
    let path = std::path::PathBuf::from(root_path);
    let workspace = workspace_service::open_workspace(&state, path).map_err(to_ipc)?;
    Ok(WorkspaceDTO::from(workspace))
}

#[tauri::command]
pub async fn close_workspace(
    state: tauri::State<'_, architecture_application::AppState>,
    workspace_id: WorkspaceIdDTO,
) -> Result<bool, AppErrorIpc> {
    let ws_id = WorkspaceId(workspace_id.0);
    let result = workspace_service::close_workspace(&state, &ws_id);
    Ok(result)
}

#[tauri::command]
pub async fn list_workspaces(
    state: tauri::State<'_, architecture_application::AppState>,
) -> Result<Vec<WorkspaceDTO>, AppErrorIpc> {
    let workspaces = workspace_service::list_workspaces(&state);
    Ok(workspaces.into_iter().map(WorkspaceDTO::from).collect())
}

/// Indexing session commands
#[tauri::command]
pub async fn start_indexing(
    state: tauri::State<'_, architecture_application::AppState>,
    coordinator: tauri::State<'_, Arc<IndexingCoordinator>>,
    workspace_id: WorkspaceIdDTO,
    config: IndexingConfigDTO,
    progress_channel: Channel<IndexingSessionDTO>,
) -> Result<SessionIdDTO, AppErrorIpc> {
    let ws_id = WorkspaceId(workspace_id.0);
    let idx_config = IndexingConfig::from(config.clone());

    // Start the session
    let session_id = indexing_service::start_indexing(&state, ws_id, idx_config).map_err(to_ipc)?;

    // Spawn indexing work in background with progress updates. The runner is the
    // concrete coordinator the composition root built, which is the same instance
    // the application state holds behind its port.
    let coordinator = coordinator.inner().clone();
    let session_id_for_background = session_id.clone();

    async_runtime::spawn(async move {
        // Run indexing in background
        let _ = run_indexing_background(coordinator, &session_id_for_background, progress_channel)
            .await;
    });

    Ok(SessionIdDTO(session_id.0))
}

#[tauri::command]
pub async fn get_indexing_session(
    state: tauri::State<'_, architecture_application::AppState>,
    session_id: SessionIdDTO,
) -> Result<Option<IndexingSessionDTO>, AppErrorIpc> {
    let sess_id = SessionId(session_id.0);
    let session = indexing_service::get_session_status(&state, &sess_id);
    Ok(session.map(IndexingSessionDTO::from))
}

#[tauri::command]
pub async fn list_indexing_sessions(
    state: tauri::State<'_, architecture_application::AppState>,
) -> Result<Vec<IndexingSessionDTO>, AppErrorIpc> {
    let sessions = indexing_service::list_sessions(&state);
    Ok(sessions.into_iter().map(IndexingSessionDTO::from).collect())
}

#[tauri::command]
pub async fn cancel_indexing(
    state: tauri::State<'_, architecture_application::AppState>,
    session_id: SessionIdDTO,
) -> Result<(), AppErrorIpc> {
    let sess_id = SessionId(session_id.0);
    indexing_service::cancel_session(&state, &sess_id).map_err(to_ipc)
}

#[tauri::command]
pub async fn retry_indexing(
    state: tauri::State<'_, architecture_application::AppState>,
    coordinator: tauri::State<'_, Arc<IndexingCoordinator>>,
    session_id: SessionIdDTO,
    progress_channel: Channel<IndexingSessionDTO>,
) -> Result<SessionIdDTO, AppErrorIpc> {
    let sess_id = SessionId(session_id.0);
    let new_session_id = indexing_service::retry_session(&state, &sess_id).map_err(to_ipc)?;

    // Spawn new indexing work over the same coordinator the session lives in.
    let coordinator = coordinator.inner().clone();
    let session_id_for_background = new_session_id.clone();

    async_runtime::spawn(async move {
        let _ = run_indexing_background(coordinator, &session_id_for_background, progress_channel)
            .await;
    });

    Ok(SessionIdDTO(new_session_id.0))
}

/// Configuration commands
///
/// Both scopes delegate to `config_service`, exactly as the project pair below does: the
/// transport serves the same two use cases, and the host reaching into an adapter would
/// be the layering F6c removes. The IPC payload is unchanged — the per-user configuration
/// is now `architecture_domain::GlobalConfig`, which serialises to the same four fields
/// the frontend already sends and receives.
#[tauri::command]
pub async fn get_global_config(
    state: tauri::State<'_, architecture_application::AppState>,
) -> Result<architecture_domain::GlobalConfig, AppErrorIpc> {
    config_service::get_global_config(&state).map_err(to_ipc)
}

#[tauri::command]
pub async fn save_global_config(
    state: tauri::State<'_, architecture_application::AppState>,
    config: architecture_domain::GlobalConfig,
) -> Result<(), AppErrorIpc> {
    config_service::save_global_config(&state, config).map_err(to_ipc)
}

#[tauri::command]
pub async fn get_project_config(
    state: tauri::State<'_, architecture_application::AppState>,
    workspace_id: WorkspaceIdDTO,
) -> Result<architecture_domain::workspace::IgnoreConfig, AppErrorIpc> {
    let ws_id = WorkspaceId(workspace_id.0);
    let config = config_service::get_project_config(&state, &ws_id).map_err(to_ipc)?;
    Ok(config)
}

#[tauri::command]
pub async fn save_project_config(
    state: tauri::State<'_, architecture_application::AppState>,
    workspace_id: WorkspaceIdDTO,
    config: architecture_domain::workspace::IgnoreConfig,
) -> Result<(), AppErrorIpc> {
    let ws_id = WorkspaceId(workspace_id.0);
    config_service::save_project_config(&state, &ws_id, config).map_err(to_ipc)
}

/// Statistics command (existing)
#[tauri::command]
pub async fn calculate_statistics(
    values: Vec<f64>,
) -> Result<crate::legacy_statistics::StatisticsSummaryDTO, AppErrorIpc> {
    if values.is_empty() {
        return Err(AppError::EmptyInput.to_ipc());
    }
    if values.len() > 1_000_000 {
        return Err(AppError::TooManyValues.to_ipc());
    }

    let stats_result = async_runtime::spawn_blocking(move || crate::core::summarize(&values)).await;

    let core_stats = match stats_result {
        Ok(Ok(stats)) => stats,
        Ok(Err(app_err)) => return Err(app_err.to_ipc()),
        Err(_) => {
            return Err(AppError::Internal {
                message: "spawn_blocking join error".into(),
            }
            .to_ipc());
        }
    };

    let dto = crate::legacy_statistics::from_core(core_stats).map_err(|e| {
        AppError::Internal {
            message: format!("conversion error: {}", e),
        }
        .to_ipc()
    })?;

    Ok(dto)
}

/// Background indexing function. It takes the concrete coordinator, not the
/// application state: driving a run is the engine call the host makes, while the
/// application services only start, cancel, retry and query sessions through their
/// port.
async fn run_indexing_background(
    coordinator: Arc<IndexingCoordinator>,
    session_id: &SessionId,
    progress_channel: Channel<IndexingSessionDTO>,
) -> Result<(), AppError> {
    // The composition root built one coordinator, so the session the command
    // returned is the session this run advances and the one
    // `get_indexing_session` observes through the port.
    coordinator.run_indexing(session_id)?;

    // Send final progress update
    if let Some(session) = coordinator.get_session(session_id) {
        let _ = progress_channel.send(IndexingSessionDTO::from(session));
    }

    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::summarize;

    #[test]
    fn test_calculate_statistics_empty() {
        let result = async_runtime::block_on(calculate_statistics(vec![]));
        assert!(result.is_err());
        let (code, msg) = result.unwrap_err().to_tuple();
        assert_eq!(code, "empty_input");
        assert_eq!(msg, "empty input");
    }

    #[test]
    fn test_calculate_statistics_too_many() {
        let big: Vec<f64> = vec![1.0; 1_000_001];
        let result = async_runtime::block_on(calculate_statistics(big));
        assert!(result.is_err());
        let (code, _) = result.unwrap_err().to_tuple();
        assert_eq!(code, "too_many_values");
    }

    #[test]
    fn test_calculate_statistics_non_finite() {
        let vals = vec![1.0, f64::NAN, 3.0];
        let result = async_runtime::block_on(calculate_statistics(vals));
        assert!(result.is_err());
        let (code, msg) = result.unwrap_err().to_tuple();
        assert_eq!(code, "non_finite_value");
        assert!(msg.contains("index 1"));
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
        assert_eq!(dto.median, 3.0);
        assert_eq!(dto.min, 1.0);
        assert_eq!(dto.max, 5.0);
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
        let _dto = crate::legacy_statistics::from_core(stats).unwrap();
    }

    /// The inversion must not change the wire payload: every application failure
    /// still arrives as the `internal` code with the message the layer produced.
    #[test]
    fn test_application_error_maps_onto_the_unchanged_ipc_shape() {
        let cases = [
            ApplicationError::NotFound {
                message: "workspace not open: w1".into(),
            },
            ApplicationError::InvalidState {
                message: "not implemented yet".into(),
            },
            ApplicationError::Port {
                message: "session not found".into(),
            },
        ];
        let messages = [
            "workspace not open: w1",
            "not implemented yet",
            "session not found",
        ];

        for (error, message) in cases.into_iter().zip(messages) {
            let ipc = to_ipc(error);
            assert_eq!(
                ipc.to_tuple().0,
                "internal",
                "the wire code must be the pre-inversion one"
            );
            assert_eq!(
                ipc,
                AppErrorIpc::Internal {
                    message: message.to_string()
                },
                "the message must be carried unchanged"
            );
        }
    }
}
