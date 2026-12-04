//! Project domain - project and package entities.

use crate::domain::architecture::identifiers::{PackageId, ProjectId, WorkspaceId};
use crate::domain::architecture::node::SourceLocation;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;

/// Project kind based on manifest type.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[allow(dead_code, reason = "api")]
pub enum ProjectKind {
    CargoWorkspace,
    CargoPackage,
    NpmPackage,
    PnpmWorkspace,
    YarnWorkspace,
    TypeScriptProject,
    Inferred,
}

/// Project entity - independently recognized software project.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[allow(dead_code, reason = "api")]
pub struct Project {
    /// Unique identifier.
    pub id: ProjectId,
    /// Workspace this project belongs to.
    pub workspace_id: WorkspaceId,
    /// Kind of project.
    pub kind: ProjectKind,
    /// Display name.
    pub name: String,
    /// Path to the manifest file (workspace-relative).
    pub manifest_path: String,
    /// Root directory of the project (workspace-relative).
    pub root_path: String,
    /// Packages in this project.
    pub packages: Vec<Package>,
    /// Source location of the manifest.
    pub source_location: Option<SourceLocation>,
    /// Whether this is an inferred project (no manifest).
    pub is_inferred: bool,
    /// Detected languages.
    pub languages: Vec<String>,
}

impl Project {
    #[allow(dead_code, reason = "api")]
    pub fn new(
        workspace_id: WorkspaceId,
        kind: ProjectKind,
        name: String,
        manifest_path: String,
        root_path: String,
        is_inferred: bool,
    ) -> Self {
        let id = if is_inferred {
            ProjectId::from_manifest_path(&format!("inferred/{}", root_path))
        } else {
            ProjectId::from_manifest_path(&manifest_path)
        };

        Self {
            id,
            workspace_id,
            kind,
            name,
            manifest_path,
            root_path,
            packages: Vec::new(),
            source_location: None,
            is_inferred,
            languages: Vec::new(),
        }
    }

    #[allow(dead_code, reason = "api")]
    pub fn add_package(&mut self, package: Package) {
        self.packages.push(package);
    }

    #[allow(dead_code, reason = "api")]
    pub fn add_language(&mut self, lang: String) {
        if !self.languages.contains(&lang) {
            self.languages.push(lang);
        }
    }
}

/// Package entity - language/package-manager distribution unit.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Package {
    /// Unique identifier.
    pub id: PackageId,
    /// Project this package belongs to.
    pub project_id: ProjectId,
    /// Package ecosystem (cargo, npm, etc.).
    pub ecosystem: String,
    /// Package name.
    pub name: String,
    /// Package version.
    pub version: Option<String>,
    /// Package root directory (workspace-relative).
    pub root_path: String,
    /// Manifest path (workspace-relative).
    pub manifest_path: String,
    /// Dependencies declared in manifest.
    pub dependencies: Vec<PackageDependency>,
    /// Cargo features (for Rust).
    pub features: Vec<String>,
    /// Whether this is the workspace root package (Cargo).
    pub is_workspace_root: bool,
    /// Source location of manifest.
    pub source_location: Option<SourceLocation>,
}

#[allow(dead_code, reason = "api")]
impl Package {
    #[allow(dead_code, reason = "api")]
    pub fn new(
        project_id: ProjectId,
        ecosystem: String,
        name: String,
        version: Option<String>,
        root_path: String,
        manifest_path: String,
        is_workspace_root: bool,
    ) -> Self {
        let id = PackageId::new(&ecosystem, &name, version.as_deref());

        Self {
            id,
            project_id,
            ecosystem,
            name,
            version,
            root_path,
            manifest_path,
            dependencies: Vec::new(),
            features: Vec::new(),
            is_workspace_root,
            source_location: None,
        }
    }

    #[allow(dead_code, reason = "api")]
    pub fn add_dependency(&mut self, dep: PackageDependency) {
        self.dependencies.push(dep);
    }
}

/// Package dependency declaration.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[allow(dead_code, reason = "api")]
pub struct PackageDependency {
    /// Dependency name.
    pub name: String,
    /// Version requirement.
    pub version_req: Option<String>,
    /// Dependency kind.
    pub kind: DependencyKind,
    /// Whether this is optional.
    pub optional: bool,
    /// Target platform (for Rust).
    pub target: Option<String>,
}

/// Dependency kind.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[allow(dead_code, reason = "api")]
pub enum DependencyKind {
    Normal,
    Dev,
    Build,
    Peer,
    Optional,
}

/// Manifest adapter trait for discovering projects/packages.
#[allow(dead_code, reason = "api")]
pub trait ManifestAdapter: Send + Sync {
    /// Unique identifier for this adapter.
    fn id(&self) -> &str;

    /// File patterns this adapter recognizes.
    fn manifest_patterns(&self) -> &[&str];

    /// Detect projects from a manifest file.
    fn detect_projects(
        &self,
        manifest_path: &std::path::Path,
        workspace_root: &std::path::Path,
    ) -> Vec<Project>;

    /// Extract packages from a project.
    fn extract_packages(&self, project: &Project) -> Vec<Package>;

    /// Extract dependencies from a package.
    fn extract_dependencies(&self, package: &Package) -> Vec<PackageDependency>;
}

/// Registry of manifest adapters.
#[derive(Default)]
#[allow(dead_code, reason = "api")]
pub struct ManifestRegistry {
    adapters: HashMap<String, Box<dyn ManifestAdapter>>,
}

impl ManifestRegistry {
    #[allow(dead_code, reason = "api")]
    pub fn new() -> Self {
        Self::default()
    }

    #[allow(dead_code, reason = "api")]
    pub fn register(&mut self, adapter: Box<dyn ManifestAdapter>) {
        self.adapters.insert(adapter.id().to_string(), adapter);
    }

    #[allow(dead_code, reason = "api")]
    pub fn get(&self, id: &str) -> Option<&dyn ManifestAdapter> {
        self.adapters.get(id).map(|b| b.as_ref())
    }

    #[allow(dead_code, reason = "api")]
    pub fn find_for_file(&self, path: &std::path::Path) -> Option<&dyn ManifestAdapter> {
        for adapter in self.adapters.values() {
            for pattern in adapter.manifest_patterns() {
                if path.ends_with(pattern) {
                    return Some(adapter.as_ref());
                }
            }
        }
        None
    }

    #[allow(dead_code, reason = "public API method")]
    pub fn all(&self) -> impl Iterator<Item = &dyn ManifestAdapter> {
        self.adapters.values().map(|b| b.as_ref())
    }
}
