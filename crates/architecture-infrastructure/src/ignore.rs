//! Ignore rule handling (.gitignore, .ignore, .archide.ignore).

use std::io::Write;
use std::sync::Arc;

use ::ignore::gitignore::{Gitignore, GitignoreBuilder};

use std::path::{Path, PathBuf};

/// Combined ignore matcher for a workspace.
pub struct WorkspaceIgnore {
    root: PathBuf,
    gitignore: Option<Arc<Gitignore>>,
    ignore: Option<Arc<Gitignore>>,
    archide_ignore: Option<Arc<Gitignore>>,
    custom_patterns: Vec<String>,
    custom: Option<Arc<Gitignore>>,
}

impl WorkspaceIgnore {
    pub fn new(root: &Path) -> Result<Self, crate::error::AppError> {
        let gitignore = Self::load_file(&root.join(".gitignore"));
        let ignore = Self::load_file(&root.join(".ignore"));
        let archide_ignore = Self::load_or_create_archide_ignore(root)?;
        Ok(Self {
            root: root.to_path_buf(),
            gitignore,
            ignore,
            archide_ignore,
            custom_patterns: Vec::new(),
            custom: None,
        })
    }

    /// Load a gitignore-style file, rooted at its own parent directory.
    fn load_file(path: &Path) -> Option<Arc<Gitignore>> {
        if !path.exists() {
            return None;
        }
        match Gitignore::new(path) {
            (gitignore, None) => Some(Arc::new(gitignore)),
            _ => None,
        }
    }

    /// Create `.archide.ignore` exactly once and never overwrite user edits.
    fn load_or_create_archide_ignore(
        root: &Path,
    ) -> Result<Option<Arc<Gitignore>>, crate::error::AppError> {
        let path = root.join(".archide.ignore");
        if !path.exists() {
            match std::fs::OpenOptions::new()
                .write(true)
                .create_new(true)
                .open(&path)
            {
                Ok(mut file) => {
                    file.write_all(architecture_domain::DEFAULT_ARCHIDE_IGNORE.as_bytes())?;
                }
                Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {}
                Err(e) => {
                    return Err(crate::error::AppError::Internal {
                        message: format!("Failed to create .archide.ignore: {}", e),
                    });
                }
            }
        }
        Ok(Self::load_file(&path))
    }

    /// Check if a path should be ignored.
    ///
    /// Parent directories are checked as directories, so directory patterns
    /// such as `/build` also exclude everything below them.
    pub fn is_ignored(&self, path: &Path, is_dir: bool) -> bool {
        if self.check_path_ignored(path, is_dir) {
            return true;
        }

        let mut current = path.parent();
        while let Some(parent) = current {
            if parent.as_os_str().is_empty() {
                break;
            }
            if self.check_path_ignored(parent, true) {
                return true;
            }
            current = parent.parent();
        }

        false
    }

    fn check_path_ignored(&self, path: &Path, is_dir: bool) -> bool {
        self.gitignore
            .as_ref()
            .is_some_and(|gitignore| gitignore.matched(path, is_dir).is_ignore())
            || self
                .ignore
                .as_ref()
                .is_some_and(|ignore| ignore.matched(path, is_dir).is_ignore())
            || self
                .archide_ignore
                .as_ref()
                .is_some_and(|archide| archide.matched(path, is_dir).is_ignore())
            || self
                .custom
                .as_ref()
                .is_some_and(|custom| custom.matched(path, is_dir).is_ignore())
    }

    /// Add a raw gitignore-style pattern (for example `*.md`).
    ///
    /// Patterns are compiled relative to the workspace root so custom
    /// patterns follow the same semantics as `.gitignore` entries.
    pub fn add_custom_pattern(&mut self, pattern: String) -> Result<(), crate::error::AppError> {
        self.custom_patterns.push(pattern);

        let mut builder = GitignoreBuilder::new(&self.root);
        for pattern in &self.custom_patterns {
            builder
                .add_line(None, pattern)
                .map_err(|error| crate::error::AppError::Internal {
                    message: format!("invalid ignore pattern {:?}: {}", pattern, error),
                })?;
        }
        let matcher = builder
            .build()
            .map_err(|error| crate::error::AppError::Internal {
                message: format!("invalid ignore pattern: {}", error),
            })?;
        self.custom = Some(Arc::new(matcher));
        Ok(())
    }
}
