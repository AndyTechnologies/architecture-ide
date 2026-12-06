.PHONY: check rust bootstrap
check:
	python3 scripts/validate_kit.py

rust:
	cargo test --manifest-path starter/architecture-core/Cargo.toml

bootstrap:
	./scripts/bootstrap.sh --clone
