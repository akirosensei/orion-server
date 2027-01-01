# Contributing

Thanks for your interest in Orion Server!

## Before opening a change

1. Open an issue to discuss significant features or architectural changes.
2. Keep changes focused and preserve existing CLI behaviour unless the change is intentional.
3. Add or update tests for behaviour changes.
4. Update the README or relevant documentation when commands or requirements change.

## Local checks

```bash
cargo fmt --all -- --check
cargo test --all-targets
cargo check --all-targets
cargo clippy --all-targets
cargo build --release
```

## Pull requests

Describe the motivation, implementation, test commands and any known limitations.
Do not include server data, world files, plugin binaries, credentials or personal paths.
