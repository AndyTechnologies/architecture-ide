//! Indexer passes 1 and 2 through the public surface: discovery and hashing, then one
//! language frontend per admitted source file, one run-scoped `FactSet`, and the parse
//! status of each file on the session (RFC-003 §7.2, §7.3, §8.7).
//!
//! Everything here goes through `IndexingCoordinator`'s own API and the ports it takes,
//! so a change that keeps these green keeps the pipeline's contract. Facts are held and
//! reported, never persisted: `extraction` is where a later step would read them.

use architecture_application::ports::{
    Extracted, FrontendRegistry, LanguageDescriptor, LanguageFrontend, ParseRecord, ParseStatus,
    ScopeKeys, SessionCoordinator, SourceInput,
};
use architecture_application::session_event::{SessionEventPayload, WatchEnd, WatchPoll};
use architecture_domain::{IndexingConfig, IndexingStatus, SessionId, WarningCode, WorkspaceId};
use architecture_infrastructure::indexing_coordinator::IndexingCoordinator;
use architecture_infrastructure::language::rust::RustFrontend;
use architecture_infrastructure::language::typescript::TypeScriptFrontend;
use architecture_infrastructure::manifest::{ManifestRegistry, register_default_adapters};
use architecture_ir::fact::Fact;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use tempfile::TempDir;

/// A workspace on disk with the given workspace-relative files.
fn workspace(files: &[(&str, &str)]) -> (TempDir, PathBuf) {
    let temp_dir = TempDir::new().expect("a scratch directory outside the repository");
    let root = temp_dir.path().to_path_buf();
    for (relative, content) in files {
        let path = root.join(relative);
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent).expect("the fixture directory");
        }
        std::fs::write(&path, content).expect("the fixture file");
    }
    (temp_dir, root)
}

/// Run one indexing session to its end and return its id.
fn index(coordinator: &IndexingCoordinator, root: &Path) -> SessionId {
    let session_id = coordinator
        .start_session(WorkspaceId::from_path(root), IndexingConfig::default())
        .expect("a session for the fixture workspace");
    coordinator
        .run_indexing(&session_id)
        .expect("the run reaches its end");
    session_id
}

/// A coordinator over the shipped manifest adapters and the given frontend registry.
fn coordinator_with(frontends: Arc<dyn FrontendRegistry>) -> IndexingCoordinator {
    let mut registry = ManifestRegistry::new();
    register_default_adapters(&mut registry);
    IndexingCoordinator::with_adapters(Arc::new(registry), frontends)
}

/// The facts the run holds for one workspace-relative path, sorted into the total order a
/// frontend's own facts have: within one file a fact is unique per class and subject.
fn run_facts(coordinator: &IndexingCoordinator, session: &SessionId, path: &str) -> Vec<Fact> {
    let extraction = coordinator
        .extraction(session)
        .unwrap()
        .expect("a completed run holds the facts it extracted");
    let mut facts: Vec<Fact> = extraction
        .facts
        .iter()
        .map(|(_, fact)| fact.clone())
        .filter(|fact| fact.scope_key == path)
        .collect();
    facts.sort_by(|left, right| {
        (left.class.canonical_token(), &left.subject_key)
            .cmp(&(right.class.canonical_token(), &right.subject_key))
    });
    facts
}

/// What a frontend emits for the same file under the keys the run hands over, so the
/// assertion is "the pipeline lost nothing", not a golden list that drifts.
fn frontend_facts(
    frontend: &dyn LanguageFrontend,
    path: &str,
    absolute: &Path,
    module_path: &str,
) -> Vec<Fact> {
    let content = std::fs::read_to_string(absolute).expect("the fixture file");
    let source = SourceInput {
        path,
        content: &content,
    };
    let keys = ScopeKeys {
        scope_key: path.to_string(),
        module_path: module_path.to_string(),
        packages: Vec::new(),
    };
    let mut facts = frontend.extract(source, &keys).facts;
    facts.sort_by(|left, right| {
        (left.class.canonical_token(), &left.subject_key)
            .cmp(&(right.class.canonical_token(), &right.subject_key))
    });
    facts
}

fn parse_status(coordinator: &IndexingCoordinator, session: &SessionId, path: &str) -> ParseStatus {
    coordinator
        .extraction(session)
        .unwrap()
        .expect("a completed run holds its parse records")
        .parses
        .get(path)
        .unwrap_or_else(|| panic!("no parse record for {path}"))
        .status
        .clone()
}

/// A workspace with one Rust and one TypeScript source file yields the facts both
/// frontends emit, and both parses are complete.
#[test]
fn a_rust_and_a_typescript_file_yield_their_facts_and_complete_parses() {
    const RUST: &str =
        "pub struct Point { pub x: u32 }\n\npub fn origin() -> Point { Point { x: 0 } }\n";
    const TS: &str = "export function greet(name: string): string {\n  return name;\n}\n";
    let (_temp_dir, root) = workspace(&[("src/lib.rs", RUST), ("src/app.ts", TS)]);
    let coordinator = IndexingCoordinator::new();

    let session = index(&coordinator, &root);

    for (path, module_path, frontend) in [
        (
            "src/lib.rs",
            "src::lib",
            &RustFrontend::new() as &dyn LanguageFrontend,
        ),
        (
            "src/app.ts",
            "src::app",
            &TypeScriptFrontend::new() as &dyn LanguageFrontend,
        ),
    ] {
        let expected = frontend_facts(frontend, path, &root.join(path), module_path);
        assert!(
            !expected.is_empty(),
            "{path} must assert something for this test to mean anything"
        );
        assert_eq!(
            run_facts(&coordinator, &session, path),
            expected,
            "the run must hold every fact {path}'s frontend emits"
        );
        assert_eq!(
            parse_status(&coordinator, &session, path),
            ParseStatus::Complete
        );
    }

    let extraction = coordinator
        .extraction(&session)
        .unwrap()
        .expect("held facts");
    assert_eq!(extraction.parses.len(), 2, "both files were read");
    assert_eq!(extraction.unclaimed, 0, "both files were claimed");

    // The counts reach the session, the run's own observable channel: a failure is a
    // warning, but a partial parse is only ever a number and has to be reported somewhere.
    let state = coordinator.get_session(&session).unwrap().unwrap();
    assert_eq!(state.progress.status, IndexingStatus::Completed);
    assert_eq!(
        state.progress.message.as_deref(),
        Some(
            format!(
                "Indexing completed: {} facts from 2 source files (2 complete, 0 partial, 0 failed, 0 unclaimed)",
                extraction.facts.len()
            )
            .as_str()
        )
    );
}

/// A source file with a syntax error is `Partial`: the facts of what did parse are there,
/// and a partial parse is counted, not warned about.
#[test]
fn a_malformed_source_file_is_partial_and_still_contributes_facts() {
    let (_temp_dir, root) = workspace(&[(
        "src/broken.rs",
        "pub fn ok() -> u32 {\n    1\n}\n\nfn broken( {\n",
    )]);
    let coordinator = IndexingCoordinator::new();

    let session = index(&coordinator, &root);

    match parse_status(&coordinator, &session, "src/broken.rs") {
        ParseStatus::Partial { ranges } => assert!(
            !ranges.is_empty(),
            "a partial parse names the ranges it could not read"
        ),
        other => panic!("a syntax error is a partial parse, got {other:?}"),
    }
    assert!(
        !run_facts(&coordinator, &session, "src/broken.rs").is_empty(),
        "a partial parse still contributes the facts of what it read"
    );
    let warnings = coordinator.get_session(&session).unwrap().unwrap().warnings;
    assert!(
        warnings
            .iter()
            .all(|warning| warning.file_path.as_deref() != Some("src/broken.rs")),
        "a partial parse is not a warning; only a failed one is"
    );
}

/// A source file no frontend claims is skipped in silence: discovery classified it,
/// nothing read it, and nobody is told it was left out.
#[test]
fn a_source_file_no_frontend_claims_is_skipped_without_a_warning() {
    let (_temp_dir, root) = workspace(&[
        ("src/lib.rs", "pub fn lib() {}\n"),
        ("scripts/build.py", "def build():\n    return 1\n"),
    ]);
    let coordinator = IndexingCoordinator::new();

    let session = index(&coordinator, &root);

    let extraction = coordinator
        .extraction(&session)
        .unwrap()
        .expect("held facts");
    assert!(
        extraction.parses.contains_key("src/lib.rs"),
        "the claimed file was read"
    );
    assert!(
        !extraction.parses.contains_key("scripts/build.py"),
        "no frontend claims Python, so nothing was read"
    );
    assert_eq!(extraction.unclaimed, 1);
    let warnings = coordinator.get_session(&session).unwrap().unwrap().warnings;
    assert!(
        warnings
            .iter()
            .all(|warning| warning.file_path.as_deref() != Some("scripts/build.py")),
        "a file no frontend claims is skipped silently"
    );
    assert_eq!(
        coordinator
            .get_session(&session)
            .unwrap()
            .unwrap()
            .progress
            .status,
        IndexingStatus::Completed
    );
}

/// A frontend that answers for one extension and records what it was handed.
struct RecordingFrontend {
    descriptors: Vec<LanguageDescriptor>,
    calls: Arc<Mutex<Vec<String>>>,
    status: ParseStatus,
}

impl LanguageFrontend for RecordingFrontend {
    fn id(&self) -> &str {
        "recording-frontend"
    }

    fn version(&self) -> &str {
        "0.0.1"
    }

    fn descriptors(&self) -> &[LanguageDescriptor] {
        &self.descriptors
    }

    fn extract(&self, source: SourceInput<'_>, keys: &ScopeKeys) -> Extracted {
        self.calls
            .lock()
            .expect("the call log is not poisoned")
            .push(source.path.to_string());
        let _ = keys;
        Extracted {
            facts: Vec::new(),
            parse: ParseRecord {
                status: self.status.clone(),
                producer: architecture_ir::evidence::Producer::new(self.id(), self.version())
                    .expect("an attributed producer"),
            },
        }
    }
}

impl RecordingFrontend {
    fn new(extension: &str, status: ParseStatus) -> (Arc<Self>, Arc<Mutex<Vec<String>>>) {
        let calls = Arc::new(Mutex::new(Vec::new()));
        let frontend = Arc::new(Self {
            descriptors: vec![LanguageDescriptor {
                extensions: vec![extension.to_string()],
                language: "recording".to_string(),
                capabilities: Vec::new(),
            }],
            calls: Arc::clone(&calls),
            status,
        });
        (frontend, calls)
    }
}

/// A registry over one recording frontend, answering for that frontend's descriptors.
struct TestRegistry {
    frontend: Arc<RecordingFrontend>,
}

impl FrontendRegistry for TestRegistry {
    fn select(&self, workspace_relative_path: &str) -> Option<Arc<dyn LanguageFrontend>> {
        let extension = workspace_relative_path
            .rsplit('/')
            .next()
            .and_then(|name| name.rsplit_once('.'))
            .map(|(_, extension)| extension);
        let claims = self
            .frontend
            .descriptors()
            .iter()
            .flat_map(|descriptor| descriptor.extensions.iter())
            .any(|claimed| Some(claimed.as_str()) == extension);
        claims.then(|| Arc::clone(&self.frontend) as Arc<dyn LanguageFrontend>)
    }

    fn adapter_versions(&self) -> Vec<(String, String)> {
        vec![(
            self.frontend.id().to_string(),
            self.frontend.version().to_string(),
        )]
    }
}

/// Classification gates selection: a frontend claiming a non-source extension is never
/// handed that file, because pass 1 decided it is not source.
#[test]
fn a_file_classified_as_non_source_is_never_handed_to_a_frontend() {
    let (_temp_dir, root) = workspace(&[
        ("README.txt", "not source\n"),
        ("src/lib.rs", "pub fn lib() {}\n"),
    ]);
    let (frontend, calls) = RecordingFrontend::new("txt", ParseStatus::Complete);
    let coordinator = coordinator_with(Arc::new(TestRegistry { frontend }));

    let session = index(&coordinator, &root);

    assert_eq!(
        calls.lock().unwrap().as_slice(),
        [] as [String; 0],
        "a text file is classified as non-source and never reaches a frontend"
    );
    let extraction = coordinator
        .extraction(&session)
        .unwrap()
        .expect("held facts");
    assert!(extraction.parses.is_empty());
    assert_eq!(extraction.unclaimed, 1, "the Rust file is unclaimed here");
}

/// A failed parse becomes a warning that names the file, and is counted as failed.
#[test]
fn a_failed_parse_becomes_a_warning_that_names_the_file() {
    let (_temp_dir, root) = workspace(&[("src/bad.rs", "pub fn bad() {}\n")]);
    let (frontend, calls) = RecordingFrontend::new(
        "rs",
        ParseStatus::Failed {
            ranges: vec![architecture_application::ports::ByteRange::new(0, 15).expect("a range")],
        },
    );
    let coordinator = coordinator_with(Arc::new(TestRegistry { frontend }));

    let session = index(&coordinator, &root);

    assert_eq!(
        calls.lock().unwrap().as_slice(),
        ["src/bad.rs".to_string()],
        "the claimed source file is handed over"
    );
    assert!(matches!(
        parse_status(&coordinator, &session, "src/bad.rs"),
        ParseStatus::Failed { .. }
    ));
    let session_state = coordinator.get_session(&session).unwrap().unwrap();
    let failed: Vec<_> = session_state
        .warnings
        .iter()
        .filter(|warning| warning.code == WarningCode::ParserError)
        .collect();
    assert_eq!(failed.len(), 1, "one warning for the one failed file");
    assert_eq!(failed[0].file_path.as_deref(), Some("src/bad.rs"));
    assert!(
        failed[0].message.contains("src/bad.rs"),
        "the warning names the file: {}",
        failed[0].message
    );
    assert_eq!(session_state.progress.status, IndexingStatus::Completed);
}

/// The status sequence a run publishes only moves forward, and pass 2 is visible in it
/// through the phase message the stream already carries.
#[test]
fn the_status_sequence_stays_monotonic_and_reports_the_extraction() {
    let (_temp_dir, root) = workspace(&[
        ("src/lib.rs", "pub fn lib() {}\n"),
        ("src/app.ts", "export const answer = 42;\n"),
    ]);
    let coordinator = IndexingCoordinator::new();
    let session = coordinator
        .start_session(WorkspaceId::from_path(&root), IndexingConfig::default())
        .expect("a session");
    let mut watch = coordinator
        .watch_session(&session, 0)
        .expect("a started session is watchable");

    coordinator.run_indexing(&session).expect("the run");

    let mut statuses = Vec::new();
    let mut messages = Vec::new();
    loop {
        match watch.pull() {
            WatchPoll::Event(event) => match event.payload {
                SessionEventPayload::Snapshot(snapshot) => {
                    statuses.push(snapshot.status);
                    messages.push(snapshot.progress.message);
                }
                SessionEventPayload::Delta(delta) => {
                    if let Some(status) = delta.status {
                        statuses.push(status);
                    }
                    messages.push(delta.progress.message);
                }
                _ => {}
            },
            WatchPoll::Finished(end) => {
                assert_eq!(end, WatchEnd::Terminal);
                break;
            }
            WatchPoll::Poisoned { lock } => {
                panic!("the bus lock {lock} must not be poisoned in this test")
            }
        }
    }

    let rank = |status: IndexingStatus| match status {
        IndexingStatus::Pending => 0,
        IndexingStatus::Discovering => 1,
        IndexingStatus::Hashing => 2,
        IndexingStatus::Parsing => 3,
        IndexingStatus::Extracting => 4,
        IndexingStatus::Resolving => 5,
        IndexingStatus::BuildingGraph => 6,
        IndexingStatus::Verifying => 7,
        IndexingStatus::Completed => 8,
        IndexingStatus::Cancelled | IndexingStatus::Failed => 9,
    };
    let mut previous = 0;
    for status in &statuses {
        assert!(
            rank(*status) >= previous,
            "the status sequence went backwards: {statuses:?}"
        );
        previous = rank(*status);
    }
    assert!(statuses.contains(&IndexingStatus::Hashing));
    assert!(statuses.contains(&IndexingStatus::Verifying));
    assert!(
        messages
            .iter()
            .flatten()
            .any(|message| message.starts_with("Extracting facts")),
        "pass 2 is reported through the phase message: {messages:?}"
    );
}
