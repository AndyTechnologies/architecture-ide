//! The frontend registry the pipeline selects a frontend from (RFC-003 §7.2, §7.3).
//!
//! One registry over the frontends this workspace ships, answering one question: which
//! frontend reads this workspace-relative path? The answer is built from each frontend's
//! own [`LanguageDescriptor::extensions`], so language detection is not a second list that
//! can drift from what a frontend actually reads: a frontend that starts claiming `.tsx`
//! claims it by amending its descriptor and nothing here.
//!
//! The run keeps the walker's classification and this registry apart on purpose.
//! Classification answers "is this file source at all" (pass 1, `walker::classify_file`);
//! this port answers "which frontend can read it", and a file can be source that no
//! frontend claims — Python today — which pass 2 skips in silence.

use crate::language::rust::RustFrontend;
use crate::language::typescript::TypeScriptFrontend;
use architecture_application::ports::{FrontendRegistry as FrontendRegistryPort, LanguageFrontend};
use std::collections::BTreeMap;
use std::sync::Arc;

/// The frontends a run may read a file with.
///
/// Registration order is the order [`FrontendRegistryPort::adapter_versions`] reports and
/// the tie-break when two frontends claim one extension: the first registered wins, which
/// is deterministic and is the only rule a duplicate needs.
pub struct FrontendRegistry {
    frontends: Vec<Arc<dyn LanguageFrontend>>,
    /// Extension → index into `frontends`, built once from the descriptors.
    by_extension: BTreeMap<String, usize>,
}

impl FrontendRegistry {
    /// Build a registry over `frontends`, indexing the extensions they claim.
    #[must_use]
    pub fn new(frontends: Vec<Arc<dyn LanguageFrontend>>) -> Self {
        let mut by_extension = BTreeMap::new();
        for (index, frontend) in frontends.iter().enumerate() {
            for descriptor in frontend.descriptors() {
                for extension in &descriptor.extensions {
                    by_extension.entry(extension.clone()).or_insert(index);
                }
            }
        }
        Self {
            frontends,
            by_extension,
        }
    }

    /// The two frontends this workspace ships, in RFC-003 §8.9's order: Rust first, then
    /// TypeScript.
    #[must_use]
    pub fn with_defaults() -> Self {
        Self::new(vec![
            Arc::new(RustFrontend::new()),
            Arc::new(TypeScriptFrontend::new()),
        ])
    }
}

impl Default for FrontendRegistry {
    fn default() -> Self {
        Self::with_defaults()
    }
}

impl FrontendRegistryPort for FrontendRegistry {
    fn select(&self, workspace_relative_path: &str) -> Option<Arc<dyn LanguageFrontend>> {
        let extension = extension_of(workspace_relative_path)?;
        self.by_extension
            .get(&extension)
            .map(|index| Arc::clone(&self.frontends[*index]))
    }

    fn adapter_versions(&self) -> Vec<(String, String)> {
        self.frontends
            .iter()
            .map(|frontend| (frontend.id().to_string(), frontend.version().to_string()))
            .collect()
    }
}

/// The extension of a workspace-relative path's last segment, exactly as the descriptors
/// declare it.
///
/// Compared as written, not lowercased: the descriptors publish lowercase extensions and
/// the walker's classification is exact too, so a case difference is a file neither side
/// reads rather than one side guessing about the other.
fn extension_of(workspace_relative_path: &str) -> Option<String> {
    let name = workspace_relative_path.rsplit('/').next()?;
    let (stem, extension) = name.rsplit_once('.')?;
    (!stem.is_empty() && !extension.is_empty()).then(|| extension.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;
    use architecture_application::ports::{Extracted, LanguageDescriptor, ScopeKeys, SourceInput};

    /// A frontend that claims whatever it was told, for extensions no shipped frontend
    /// reads: selection must follow the descriptor, not a list in this module.
    struct StubFrontend {
        id: &'static str,
        descriptors: Vec<LanguageDescriptor>,
    }

    impl LanguageFrontend for StubFrontend {
        fn id(&self) -> &str {
            self.id
        }

        fn version(&self) -> &str {
            "9.9.9"
        }

        fn descriptors(&self) -> &[LanguageDescriptor] {
            &self.descriptors
        }

        fn extract(&self, _source: SourceInput<'_>, _keys: &ScopeKeys) -> Extracted {
            unreachable!("the registry tests never extract")
        }
    }

    fn registry(frontends: Vec<(&'static str, &[&str])>) -> FrontendRegistry {
        FrontendRegistry::new(
            frontends
                .into_iter()
                .map(|(id, extensions)| {
                    Arc::new(StubFrontend {
                        id,
                        descriptors: vec![LanguageDescriptor {
                            extensions: extensions.iter().map(|e| (*e).to_string()).collect(),
                            language: id.to_string(),
                            capabilities: Vec::new(),
                        }],
                    }) as Arc<dyn LanguageFrontend>
                })
                .collect(),
        )
    }

    fn selected(registry: &FrontendRegistry, path: &str) -> Option<String> {
        registry
            .select(path)
            .map(|frontend| frontend.id().to_string())
    }

    #[test]
    fn selection_follows_the_descriptors_and_not_a_hardcoded_list() {
        let registry = registry(vec![("alpha", &["alpha"]), ("beta", &["beta", "gamma"])]);

        assert_eq!(
            selected(&registry, "src/one.alpha"),
            Some("alpha".to_string())
        );
        assert_eq!(
            selected(&registry, "src/two.gamma"),
            Some("beta".to_string())
        );
        assert_eq!(selected(&registry, "src/three.rs"), None);
        assert_eq!(selected(&registry, "src/no_extension"), None);
        assert_eq!(selected(&registry, "alpha"), None);
        // The extension is the last segment's, not a directory's.
        assert_eq!(selected(&registry, "dir.alpha/readme"), None);
    }

    #[test]
    fn the_shipped_registry_reads_rust_and_typescript() {
        let registry = FrontendRegistry::with_defaults();

        assert_eq!(
            selected(&registry, "src/lib.rs"),
            Some(crate::language::rust::ID.to_string())
        );
        assert_eq!(
            selected(&registry, "src/app.ts"),
            Some(crate::language::typescript::ID.to_string())
        );
        assert_eq!(
            registry.adapter_versions(),
            vec![
                (
                    crate::language::rust::ID.to_string(),
                    crate::language::rust::VERSION.to_string()
                ),
                (
                    crate::language::typescript::ID.to_string(),
                    crate::language::typescript::VERSION.to_string()
                ),
            ],
            "registration order is the order the snapshot axis receives"
        );
    }

    #[test]
    fn a_duplicate_extension_belongs_to_the_first_frontend_registered() {
        let registry = registry(vec![("first", &["x"]), ("second", &["x"])]);

        assert_eq!(selected(&registry, "a.x"), Some("first".to_string()));
    }
}
