//! Project domain - project and package entities.

use crate::domain::architecture::identifiers::{PackageId, ProjectId, WorkspaceId};
use crate::domain::architecture::node::SourceLocation;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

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

/// Declared manifest inputs recorded during discovery.
///
/// Phase 1 records declarations only: patterns and paths are stored verbatim, in
/// declaration order, and are never expanded on disk, resolved or validated. A
/// workspace pattern that starts with `!` is a declared negation and is kept with
/// its marker so both the includes and the negations stay available.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ManifestInputs {
    /// Workspace member patterns declared by a workspace manifest
    /// (`pnpm-workspace.yaml` `packages`).
    #[serde(default)]
    pub workspace_patterns: Vec<String>,
    /// `tsconfig.json` `extends` entries, in declaration order.
    #[serde(default)]
    pub extends: Vec<String>,
    /// `tsconfig.json` `references[].path` entries, in declaration order.
    #[serde(default)]
    pub references: Vec<String>,
    /// `tsconfig.json` `compilerOptions.baseUrl`, verbatim.
    #[serde(default)]
    pub base_url: Option<String>,
    /// `tsconfig.json` `compilerOptions.paths` keys, sorted for determinism.
    #[serde(default)]
    pub path_aliases: Vec<String>,
}

impl ManifestInputs {
    /// Workspace patterns that include members (no `!` marker).
    #[allow(dead_code, reason = "consumed by Phase 2 member resolution")]
    pub fn workspace_includes(&self) -> Vec<&str> {
        self.workspace_patterns
            .iter()
            .map(|pattern| pattern.trim())
            .filter(|pattern| !pattern.is_empty() && !pattern.starts_with('!'))
            .collect()
    }

    /// Workspace patterns that negate earlier includes, with the `!` marker
    /// stripped.
    #[allow(dead_code, reason = "consumed by Phase 2 member resolution")]
    pub fn workspace_excludes(&self) -> Vec<&str> {
        self.workspace_patterns
            .iter()
            .map(|pattern| pattern.trim())
            .filter_map(|pattern| pattern.strip_prefix('!'))
            .map(|pattern| pattern.trim())
            .filter(|pattern| !pattern.is_empty())
            .collect()
    }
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
    /// Absolute path to the workspace root (for manifest parsing).
    pub workspace_root_path: String,
    /// Packages in this project.
    pub packages: Vec<Package>,
    /// Source location of the manifest.
    pub source_location: Option<SourceLocation>,
    /// Whether this is an inferred project (no manifest).
    pub is_inferred: bool,
    /// Detected languages.
    pub languages: Vec<String>,
    /// Inputs the manifest declares, recorded verbatim during discovery.
    #[serde(default)]
    pub manifest_inputs: ManifestInputs,
}

impl Project {
    #[allow(dead_code, reason = "api")]
    pub fn new(
        workspace_id: WorkspaceId,
        kind: ProjectKind,
        name: String,
        manifest_path: String,
        root_path: String,
        workspace_root_path: String,
        is_inferred: bool,
    ) -> Self {
        let id = if is_inferred {
            ProjectId::from_manifest_path(&workspace_id, &format!("inferred/{}", root_path))
        } else {
            ProjectId::from_manifest_path(&workspace_id, &manifest_path)
        };

        Self {
            id,
            workspace_id,
            kind,
            name,
            manifest_path,
            root_path,
            workspace_root_path,
            packages: Vec::new(),
            source_location: None,
            is_inferred,
            languages: Vec::new(),
            manifest_inputs: ManifestInputs::default(),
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
        let id = PackageId::new(&project_id, &ecosystem, &name, version.as_deref());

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
/// Uses BTreeMap for deterministic iteration order.
#[derive(Default)]
#[allow(dead_code, reason = "api")]
pub struct ManifestRegistry {
    adapters: BTreeMap<String, Box<dyn ManifestAdapter>>,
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
