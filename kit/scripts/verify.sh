#!/usr/bin/env bash
set -euo pipefail
ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
python3 "$ROOT/scripts/validate_kit.py"
if command -v cargo >/dev/null 2>&1; then
  cargo fmt --manifest-path "$ROOT/starter/architecture-core/Cargo.toml" -- --check
  cargo test --manifest-path "$ROOT/starter/architecture-core/Cargo.toml"
else
  echo 'WARN: cargo not installed; Rust tests not executed.'
fi
if command -v protoc >/dev/null 2>&1; then
  protoc -I "$ROOT/contracts/proto" --descriptor_set_out="${TMPDIR:-/tmp}/architecture-ide-descriptor.pb" "$ROOT/contracts/proto/architecture/v1/architecture.proto"
else
  echo 'WARN: protoc not installed; Protobuf schema not compiled.'
fi
