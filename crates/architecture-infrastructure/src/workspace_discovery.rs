//! Workspace discovery: root validation, project discovery and multi-workspace
//! management.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use crate::config::{GlobalConfig, ProjectConfig};
use crate::error::AppError;
use crate::manifest::ManifestRegistry;
use architecture_domain::{Project, ProjectId, ProjectKind, Timestamp, Workspace, WorkspaceId};

/// Read the wall clock and express it as the domain instant.
///
/// Clock access is a boundary concern: the domain holds no clock, so the
/// infrastructure layer reads it here and hands the value over.
fn now_timestamp() -> Timestamp {
    let millis = chrono::Utc::now().timestamp_millis();
    Timestamp::from_millis(u64::try_from(millis).unwrap_or(Timestamp::EPOCH.as_millis()))
}

/// Source file extensions recognized by Phase 1 discovery.
const SOURCE_EXTENSIONS: &[&str] = &[
    "rs", "ts", "tsx", "js", "jsx", "mjs", "cjs", "py", "go", "java", "kt", "scala", "cpp", "cc",
    "cxx", "c", "h", "hpp", "cs", "fs", "vb", "rb", "php", "swift", "zig",
];

/// Workspace discovery service.
#[allow(
    dead_code,
    reason = "workspace discovery is consumed by application services and tests"
)]
pub struct WorkspaceDiscoveryService {
    global_config: GlobalConfig,
}

#[allow(
    dead_code,
    reason = "workspace discovery is consumed by application services and tests"
)]
impl WorkspaceDiscoveryService {
    pub fn new(global_config: GlobalConfig) -> Self {
        Self { global_config }
    }

    /// Validate a root path and open it as a workspace.
    pub fn open_workspace(&self, root_path: PathBuf) -> Result<Workspace, AppError> {
        if !root_path.exists() {
            return Err(AppError::Internal {
                message: format!("Workspace path does not exist: {}", root_path.display()),
            });
        }

        if !root_path.is_dir() {
            return Err(AppError::Internal {
                message: format!("Workspace path is not a directory: {}", root_path.display()),
            });
        }

        let canonical = root_path
            .canonicalize()
            .map_err(|error| AppError::Internal {
                message: format!("Failed to canonicalize path: {}", error),
            })?;

        let workspace = Workspace::new(canonical.clone(), now_timestamp());

        // Project-specific configuration is loaded here; a later phase merges
        // its ignore rules into the workspace configuration.
        let _project_config = ProjectConfig::load(&canonical).unwrap_or_default();

        Ok(workspace)
    }

    /// Discover the projects declared by manifests in a workspace.
    pub fn discover_projects(
        &self,
        workspace: &Workspace,
        manifest_registry: &ManifestRegistry,
    ) -> Result<Vec<Project>, AppError> {
        let mut projects = Vec::new();
        let mut seen_manifests = std::collections::HashSet::new();

        for manifest_path in self.find_manifest_files(&workspace.root_path)? {
            let canonical_manifest = manifest_path
                .canonicalize()
                .unwrap_or_else(|_| manifest_path.clone());
            if !seen_manifests.insert(canonical_manifest.clone()) {
                continue;
            }

            let Some(adapter) = manifest_registry.find_for_file(&canonical_manifest) else {
                continue;
            };

            let rel_path = canonical_manifest
                .strip_prefix(&workspace.root_path)
                .unwrap_or(&canonical_manifest)
                .to_string_lossy()
                .to_string();

            for mut project in adapter.detect_projects(&canonical_manifest, &workspace.root_path) {
                project.workspace_id = workspace.id.clone();
                project.id = ProjectId::from_manifest_path(&workspace.id, &rel_path);
                project.workspace_root_path = workspace.root_path.to_string_lossy().to_string();

                let packages = adapter.extract_packages(&project);
                project.packages = packages;

                projects.push(project);
            }
        }

        // A workspace with source files but no recognized manifest still gets
        // an inferred project so the UI can open it.
        if projects.is_empty() && self.has_source_files(&workspace.root_path)? {
            projects.push(self.create_inferred_project(workspace)?);
        }

        Ok(projects)
    }

    /// Find every known manifest file in a workspace.
    fn find_manifest_files(&self, root: &Path) -> Result<Vec<PathBuf>, AppError> {
        let mut manifests = Vec::new();
        let walker = ::ignore::WalkBuilder::new(root)
            .hidden(false)
            .git_ignore(false)
            .git_global(false)
            .git_exclude(false)
            .build();

        for entry in walker.flatten() {
            let path = entry.path();
            if !entry
                .file_type()
                .is_some_and(|file_type| file_type.is_file())
            {
                continue;
            }

            let file_name = path
                .file_name()
                .and_then(|name| name.to_str())
                .unwrap_or("");
            if matches!(
                file_name,
                "Cargo.toml" | "package.json" | "pnpm-workspace.yaml" | "tsconfig.json"
            ) {
                manifests.push(path.to_path_buf());
            }
        }

        manifests.sort();
        Ok(manifests)
    }

    /// Check if a workspace contains any source file.
    fn has_source_files(&self, root: &Path) -> Result<bool, AppError> {
        let walker = ::ignore::WalkBuilder::new(root)
            .hidden(false)
            .git_ignore(true)
            .git_global(false)
            .git_exclude(true)
            .build();

        for entry in walker.flatten() {
            let path = entry.path();
            if !entry
                .file_type()
                .is_some_and(|file_type| file_type.is_file())
            {
                continue;
            }

            let Some(extension) = path.extension().and_then(|extension| extension.to_str()) else {
                continue;
            };
            if SOURCE_EXTENSIONS.contains(&extension) {
                return Ok(true);
            }
        }

        Ok(false)
    }

    /// Create the inferred project for a workspace without manifests.
    fn create_inferred_project(&self, workspace: &Workspace) -> Result<Project, AppError> {
        let root_name = workspace
            .root_path
            .file_name()
            .and_then(|name| name.to_str())
            .unwrap_or("inferred-project");

        let mut project = Project::new(
            workspace.id.clone(),
            ProjectKind::Inferred,
            format!("{} (inferred)", root_name),
            "inferred".to_string(),
            ".".to_string(),
            workspace.root_path.to_string_lossy().to_string(),
            true,
        );
        project.id = ProjectId::from_manifest_path(&workspace.id, "inferred");

        Ok(project)
    }

    /// Validate that a workspace can be opened.
    pub fn validate_workspace(&self, path: &Path) -> Result<(), AppError> {
        if !path.exists() {
            return Err(AppError::Internal {
                message: "Path does not exist".into(),
            });
        }
        if !path.is_dir() {
            return Err(AppError::Internal {
                message: "Path is not a directory".into(),
            });
        }

        path.canonicalize().map_err(|error| AppError::Internal {
            message: format!("Failed to canonicalize path: {}", error),
        })?;

        Ok(())
    }
}

/// Workspace state for multi-workspace management.
#[allow(
    dead_code,
    reason = "multi-workspace manager is consumed by application services and tests"
)]
#[derive(Debug, Default)]
pub struct WorkspaceManager {
    workspaces: BTreeMap<WorkspaceId, Workspace>,
    active_workspace: Option<WorkspaceId>,
}

#[allow(
    dead_code,
    reason = "multi-workspace manager is consumed by application services and tests"
)]
impl WorkspaceManager {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn open_workspace(&mut self, root_path: PathBuf) -> Result<Workspace, AppError> {
        let service = WorkspaceDiscoveryService::new(crate::config::GlobalConfig::default());
        let workspace = service.open_workspace(root_path)?;
        let workspace_id = workspace.id.clone();

        self.workspaces
            .insert(workspace_id.clone(), workspace.clone());
        self.active_workspace = Some(workspace_id);

        Ok(workspace)
    }

    pub fn close_workspace(&mut self, workspace_id: &WorkspaceId) -> bool {
        let removed = self.workspaces.remove(workspace_id).is_some();
        if self.active_workspace.as_ref() == Some(workspace_id) {
            self.active_workspace = self.workspaces.keys().next().cloned();
        }
        removed
    }

    pub fn get_workspace(&self, workspace_id: &WorkspaceId) -> Option<&Workspace> {
        self.workspaces.get(workspace_id)
    }

    pub fn list_workspaces(&self) -> Vec<&Workspace> {
        self.workspaces.values().collect()
    }

    pub fn get_active_workspace(&self) -> Option<&Workspace> {
        self.active_workspace
            .as_ref()
            .and_then(|id| self.workspaces.get(id))
    }

    pub fn set_active_workspace(&mut self, workspace_id: WorkspaceId) -> bool {
        if self.workspaces.contains_key(&workspace_id) {
            self.active_workspace = Some(workspace_id);
            true
        } else {
            false
        }
    }
}
