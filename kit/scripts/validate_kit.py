#!/usr/bin/env python3
"""Sanity check of the distributable project kit; not a Rust or proto compiler."""
import json
import pathlib
import re
import sys

root = pathlib.Path(__file__).resolve().parent.parent
required = [
    'README.md', 'START_HERE.md', 'AGENTS.md',
    'docs/PROJECT_BIBLE.md', 'docs/DECISIONS.md', 'docs/ROADMAP.md',
    'docs/SECURITY.md', 'docs/PERSISTENCE.md', 'docs/CODEGRAPH_INTEGRATION.md',
    'skills/architecture-ide/SKILL.md', 'skills/pragmatic-engineering/SKILL.md',
    'contracts/proto/architecture/v1/architecture.proto',
    'starter/architecture-core/Cargo.toml',
    'starter/architecture-core/src/lib.rs',
    'scripts/bootstrap.sh',
]
missing = [item for item in required if not (root / item).is_file()]
for path in (root / 'config').rglob('*.json'):
    try:
        json.loads(path.read_text(encoding='utf-8'))
    except Exception as error:
        print(f'JSON inválido: {path}: {error}', file=sys.stderr)
        sys.exit(1)
proto = (root / 'contracts/proto/architecture/v1/architecture.proto').read_text(encoding='utf-8')
if 'package architecture.v1;' not in proto or 'service ArchitectureService' not in proto:
    print('Contrato Protobuf sin paquete o servicio esperado.', file=sys.stderr)
    sys.exit(1)
if not re.search(r'D20\s*\|\s*Pendiente', (root / 'docs/DECISIONS.md').read_text(encoding='utf-8')):
    print('La decisión D20 debe seguir marcada como pendiente.', file=sys.stderr)
    sys.exit(1)
if missing:
    print('Archivos faltantes:', *missing, sep='\n - ', file=sys.stderr)
    sys.exit(1)
print('Kit OK: archivos obligatorios, JSON y decisiones principales verificadas.')
print('No sustituye cargo test, protoc, verificación de licencias ni integración real.')
