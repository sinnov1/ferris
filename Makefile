.PHONY: all format lint test run

all: format lint test run

format:
	cargo fmt --quiet

lint:
	cargo clippy --quiet --all-targets -- -D warnings

test:
	cargo test --quiet

run:
	cargo run
