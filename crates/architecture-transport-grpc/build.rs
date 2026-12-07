//! Generates the Rust types and gRPC service stubs from `proto/architecture/v1/`.
//!
//! The `.proto` files are the single source of truth for the business contract
//! (`proto/README.md`); this script is the only writer of the generated Rust, and
//! the generated file is never edited by hand.
//!
//! # `protoc` is an external requirement
//!
//! `protoc` is **not** vendored. `tonic-prost-build` shells out to it, resolving the
//! binary from the `PROTOC` environment variable and then from `PATH`, and the build
//! fails with `Could not find protoc` when it is absent (ADR-032, RFC-001 R11). The
//! version observed on this machine is `libprotoc 36.1` (Debian/Ubuntu:
//! `apt-get install protobuf-compiler`). CI and packaging must install it or set
//! `PROTOC`; a vendored-`protoc` path was evaluated by nobody and is therefore NOT
//! VERIFIED.
//!
//! A missing `protoc` is reported as a build error naming every way to satisfy it,
//! instead of the bare `os error 2` a failed `Command::spawn` produces.
//!
//! # Versions
//!
//! The generated code is the output of `tonic-prost-build` 0.14.9 over `prost-build`
//! 0.14.6 — the versions observed in the F0.2 spike and recorded in ADR-032. The
//! build script itself pulls the *build* side of the family; the runtime side
//! (`tonic`, `tonic-prost`, `prost`, `prost-types`) is declared in the crate
//! manifest at the matching version, because generated code compiled against one
//! `prost` major and run against another does not link.

use std::path::PathBuf;
use std::process::Command;

/// The `.proto` files that make up the contract, relative to `proto/`.
///
/// `graph.proto` is deliberately absent: `GraphService` is deferred beyond F6
/// (RFC-002 owns the projection), so the file does not exist and is not generated
/// (`proto/README.md`).
const PROTO_FILES: [&str; 4] = [
    "architecture/v1/common.proto",
    "architecture/v1/workspace.proto",
    "architecture/v1/config.proto",
    "architecture/v1/indexing.proto",
];

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let crate_root = PathBuf::from(std::env::var("CARGO_MANIFEST_DIR")?);
    let proto_root = crate_root.join("../../proto");
    let proto_root = proto_root.canonicalize().map_err(|error| {
        format!(
            "cannot locate the proto directory ({}): {error}",
            proto_root.display()
        )
    })?;

    let files: Vec<PathBuf> = PROTO_FILES
        .iter()
        .map(|relative| proto_root.join(relative))
        .collect();

    verify_protoc()?;

    // Rebuild when the contract changes, and when this script does. Watching the
    // directory as well as the files catches a new `.proto` being added to the
    // package before it is listed above, which is a change a reviewer must see
    // rather than something the build silently ignores.
    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rerun-if-changed={}", proto_root.display());
    for file in &files {
        println!("cargo:rerun-if-changed={}", file.display());
        if !file.is_file() {
            return Err(format!("missing proto file: {}", file.display()).into());
        }
    }
    println!("cargo:rerun-if-env-changed=PROTOC");

    // One package (`architecture.v1`) in four files, so `prost-build` writes a
    // single `architecture.v1.rs` module into `OUT_DIR`; `src/generated.rs` includes
    // it. Server and client stubs are both generated: F6 implements the services and
    // drives them in its tests through the generated client, so neither is dead in
    // the phase that consumes them. Nothing in this crate calls either yet.
    tonic_prost_build::configure()
        .build_server(true)
        .build_client(true)
        .compile_protos(&files, std::slice::from_ref(&proto_root))?;

    Ok(())
}

/// Fail with an actionable message when `protoc` cannot be resolved or run.
///
/// `protoc` is required by this build step and is not vendored, so the check exists
/// to name the requirement at the point of failure.
fn verify_protoc() -> Result<(), Box<dyn std::error::Error>> {
    let protoc = std::env::var_os("PROTOC")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("protoc"));

    let output = Command::new(&protoc)
        .arg("--version")
        .output()
        .map_err(|error| {
            format!(
                "protoc is required to generate the architecture.v1 Rust code but could not be \
                 run ({protoc}): {error}\n\
                 Install it (Debian/Ubuntu: `apt-get install protobuf-compiler`) or point the \
                 PROTOC environment variable at the binary. The version observed on this machine \
                 is libprotoc 36.1; `protoc` is not vendored (ADR-032).",
                protoc = protoc.display()
            )
        })?;

    if !output.status.success() {
        return Err(format!(
            "`{} --version` failed with {}: {}",
            protoc.display(),
            output.status,
            String::from_utf8_lossy(&output.stderr).trim()
        )
        .into());
    }

    Ok(())
}
