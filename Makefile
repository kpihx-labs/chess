.DEFAULT_GOAL := web
.PHONY: web tui check
PORT ?= 0

web:
	exec cargo run --release --locked -- web --port "$(PORT)" $(WEB_ARGS)

tui:
	exec cargo run --release --locked -- $(TUI_ARGS)

check:
	cargo fmt --check
	cargo clippy --all-targets --all-features -- -D warnings
	cargo test --all-targets --all-features
	cargo build --release --locked
	cargo run --locked -- --help
	cargo run --locked -- --version
	@set -e; for file in web/*.js; do node --input-type=module --check < "$$file"; done
