.PHONY: all format lint test run hooks

all: format lint test run

format:
	cargo fmt --quiet

lint:
	cargo clippy --quiet --all-targets -- -D warnings

test:
	cargo test --quiet

run:
	cargo run

hooks:
	git config core.hooksPath .githooks
