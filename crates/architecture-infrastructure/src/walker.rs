//! File walker with classification, discovery diagnostics and Rayon integration.

use ::ignore::WalkBuilder;
use rayon::prelude::*;

use std::path::{Path, PathBuf};

use architecture_domain::{FileClassification, IndexingConfig};

use crate::filesystem;
use crate::hashing;
use crate::ignore;

/// Classified file entry ready for processing.
#[derive(Debug, Clone)]
pub struct ClassifiedFile {
    pub path: PathBuf,
    pub relative_path: String,
    pub classification: FileClassification,
    pub size: u64,
    /// Why this file cannot be analyzed, when its classification says so.
    pub reason: Option<String>,
}

impl ClassifiedFile {
    /// Whether this file may be read and hashed for analysis.
    pub fn is_admitted(&self) -> bool {
        !matches!(
            self.classification,
            FileClassification::Oversized
                | FileClassification::Binary
                | FileClassification::Unreadable
                | FileClassification::Unsupported
        )
    }
}

/// Size, classification and, when it cannot be analyzed, the reason of one
/// walked file.
#[derive(Debug, Clone)]
pub struct EntryProbe {
    pub size: u64,
    pub classification: FileClassification,
    pub reason: Option<String>,
}

/// A walker observation that is not a classified file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DiscoveryDiagnostic {
    /// Entry excluded by `.gitignore`, `.ignore`, `.archide.ignore` or a
    /// custom pattern.
    Excluded { path: String, is_dir: bool },
    /// Symlink encountered while following links is disabled.
    SymlinkNotFollowed { path: String },
    /// The walker could not read an entry.
    WalkError {
        path: Option<String>,
        message: String,
    },
}

impl DiscoveryDiagnostic {
    /// Deterministic ordering key: kind, then path, then detail.
    fn sort_key(&self) -> (u8, String, String) {
        match self {
            Self::Excluded { path, is_dir } => (0, path.clone(), format!("is_dir={}", is_dir)),
            Self::SymlinkNotFollowed { path } => (1, path.clone(), String::new()),
            Self::WalkError { path, message } => {
                (2, path.clone().unwrap_or_default(), message.clone())
            }
        }
    }
}

/// Result of one discovery pass: the classified inventory plus everything the
/// walker could not turn into a classified file.
#[derive(Debug, Clone, Default)]
pub struct DiscoveryResult {
    pub files: Vec<ClassifiedFile>,
    pub diagnostics: Vec<DiscoveryDiagnostic>,
}

/// Discover and classify files in a workspace.
///
/// No entry is silently dropped: files are always classified (an entry whose
/// metadata or content cannot be read is `Unreadable` with its reason), and
/// exclusions, symlinks and walk errors are reported as diagnostics so the
/// coordinator can turn them into warnings.
pub fn discover_and_classify(
    root: &Path,
    config: &IndexingConfig,
    ignore: &mut ignore::WorkspaceIgnore,
) -> Result<DiscoveryResult, crate::error::AppError> {
    for pattern in &config.custom_ignore_patterns {
        ignore.add_custom_pattern(pattern.clone())?;
    }

    let mut builder = WalkBuilder::new(root);
    builder
        .follow_links(config.follow_symlinks)
        .hidden(false)
        .git_ignore(true)
        .git_global(false)
        .git_exclude(true)
        .ignore(false);

    let walker = builder.build();
    let mut files = Vec::new();
    let mut diagnostics = Vec::new();

    for entry in walker {
        // A read error from the walker is reported and the walk continues, so
        // one unreadable path cannot hide the rest of the workspace.
        let entry = match entry {
            Ok(entry) => entry,
            Err(error) => {
                diagnostics.push(DiscoveryDiagnostic::WalkError {
                    path: walk_error_path(&error).map(|path| {
                        path.strip_prefix(root)
                            .unwrap_or(&path)
                            .to_string_lossy()
                            .to_string()
                    }),
                    message: error.to_string(),
                });
                continue;
            }
        };

        let path = entry.path();
        let file_type = entry.file_type();
        let is_dir = file_type.is_some_and(|file_type| file_type.is_dir());
        let is_symlink = file_type.is_some_and(|file_type| file_type.is_symlink());

        let rel_path = path.strip_prefix(root).unwrap_or(path);
        let rel_str = rel_path.to_string_lossy().to_string();

        if ignore.is_ignored(rel_path, is_dir) {
            // The exclusion is reported once, at the excluded entry itself: an
            // ignored directory produces one diagnostic instead of one per
            // descendant, because its children are excluded through it.
            let parent = rel_path
                .parent()
                .filter(|parent| !parent.as_os_str().is_empty());
            let parent_excluded = parent.is_some_and(|parent| ignore.is_ignored(parent, true));
            if !parent_excluded {
                diagnostics.push(DiscoveryDiagnostic::Excluded {
                    path: rel_str,
                    is_dir,
                });
            }
            continue;
        }

        if is_symlink {
            diagnostics.push(DiscoveryDiagnostic::SymlinkNotFollowed { path: rel_str });
            continue;
        }

        if !file_type.is_some_and(|file_type| file_type.is_file()) {
            continue;
        }

        let probe = probe_entry(path, rel_path, config.max_file_size as u64);
        files.push(ClassifiedFile {
            path: path.to_path_buf(),
            relative_path: rel_str,
            classification: probe.classification,
            size: probe.size,
            reason: probe.reason,
        });
    }

    // The underlying walk order depends on the filesystem; sorting by the
    // workspace-relative path keeps discovery deterministic.
    files.sort_by(|left, right| left.relative_path.cmp(&right.relative_path));
    diagnostics.sort_by_key(|diagnostic| diagnostic.sort_key());

    Ok(DiscoveryResult { files, diagnostics })
}

/// Path an `ignore` walk error refers to, when it names one.
fn walk_error_path(error: &::ignore::Error) -> Option<PathBuf> {
    match error {
        ::ignore::Error::WithPath { path, .. } => Some(path.clone()),
        ::ignore::Error::Loop { child, .. } => Some(child.clone()),
        _ => None,
    }
}

/// Probe one walked file: size, classification and, when it cannot be
/// analyzed, the reason.
///
/// An entry whose metadata cannot be read is classified `Unreadable` rather
/// than returned as an error, so it stays in the inventory and never reaches
/// the hashing stage that would present it as verified content.
pub fn probe_entry(abs_path: &Path, rel_path: &Path, max_file_size: u64) -> EntryProbe {
    let size = match std::fs::metadata(abs_path) {
        Ok(metadata) => metadata.len(),
        Err(error) => {
            return EntryProbe {
                size: 0,
                classification: FileClassification::Unreadable,
                reason: Some(format!("metadata unavailable: {}", error)),
            };
        }
    };

    if size > max_file_size {
        return EntryProbe {
            size,
            classification: FileClassification::Oversized,
            reason: Some(format!(
                "file size {} exceeds the limit of {} bytes",
                size, max_file_size
            )),
        };
    }

    let (classification, reason) = classify_file(rel_path, abs_path);
    EntryProbe {
        size,
        classification,
        reason,
    }
}

/// Classify a file based on path, name, and content.
///
/// Returns the classification together with the reason when the content could
/// not be probed.
fn classify_file(rel_path: &Path, abs_path: &Path) -> (FileClassification, Option<String>) {
    let file_name = rel_path.file_name().and_then(|n| n.to_str()).unwrap_or("");

    if file_name == "Cargo.toml"
        || file_name == "package.json"
        || file_name == "pnpm-workspace.yaml"
        || file_name == "tsconfig.json"
        || file_name == "Cargo.lock"
        || file_name == "pnpm-lock.yaml"
        || file_name == "yarn.lock"
        || file_name == "package-lock.json"
    {
        return (FileClassification::Manifest, None);
    }

    if file_name == ".gitignore" || file_name == ".ignore" || file_name == ".archide.ignore" {
        return (FileClassification::IgnoreConfiguration, None);
    }

    if file_name.ends_with(".toml")
        || file_name.ends_with(".json")
        || file_name.ends_with(".yaml")
        || file_name.ends_with(".yml")
        || file_name == "Cargo.lock"
    {
        return (FileClassification::ProjectConfiguration, None);
    }

    let source_extensions = [
        "rs", "ts", "tsx", "js", "jsx", "mjs", "cjs", "py", "go", "java", "kt", "scala", "cpp",
        "cc", "cxx", "c", "h", "hpp", "cs", "fs", "vb", "rb", "php", "swift", "zig",
    ];

    if let Some(ext) = rel_path.extension().and_then(|e| e.to_str())
        && source_extensions.contains(&ext)
    {
        return (FileClassification::SourceCode, None);
    }

    match std::fs::read(abs_path) {
        Ok(content) if std::str::from_utf8(&content).is_err() => (
            FileClassification::Binary,
            Some("content is not valid UTF-8".to_string()),
        ),
        Ok(_) => (FileClassification::OtherText, None),
        Err(error) => (
            FileClassification::Unreadable,
            Some(format!("content could not be read: {}", error)),
        ),
    }
}

/// Read and hash files in parallel using Rayon.
///
/// Non-admitted files are never read: they return an error instead of a hash,
/// so no consumer can mistake their zero hash for verified content.
pub fn read_and_hash_parallel(
    files: Vec<ClassifiedFile>,
    max_size: usize,
) -> Vec<(ClassifiedFile, Result<[u8; 32], crate::error::AppError>)> {
    files
        .into_par_iter()
        .map(|file| {
            let hash = if !file.is_admitted() {
                Err(crate::error::AppError::Internal {
                    message: "file not hashed".into(),
                })
            } else {
                filesystem::read_file_bounded(&file.path, max_size)
                    .map(|content| hashing::hash_content(&content))
            };
            (file, hash)
        })
        .collect()
}
