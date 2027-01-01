# Orion Server Beta 0.1 — Release checklist

This checklist is the M07 release gate. Mark an item complete only after it has
been performed and its result recorded.

## Automated checks

- [ ] `cargo fmt --all -- --check`
- [ ] `cargo test --all-targets`
- [ ] `cargo check --all-targets`
- [ ] `cargo clippy --all-targets`
- [ ] `cargo build --release`
- [ ] GitHub Actions CI passes on the release commit.

## Functional checks

- [ ] Initialize Orion with a clean data directory.
- [ ] Create, list and inspect a profile.
- [ ] Create, list and inspect multiple server instances.
- [ ] Verify duplicate names and invalid configuration are rejected safely.
- [ ] Discover and install a stable Paper build; verify its checksum.
- [ ] Detect, install, assign and resolve the configured Temurin JRE.
- [ ] Upload, list and remove local plugin JAR files.
- [ ] Start, inspect, send a console command to, stop and restart a Paper server.
- [ ] Confirm a stopped server is not reported as running.
- [ ] Change the Paper port and bind address; verify `server.properties` persists them.
- [ ] Verify LAN diagnostics and manual public-network guidance.
- [ ] Confirm Orion does not change router or firewall settings automatically.
- [ ] Confirm server worlds, plugins and logs survive restart.

## Security and operational review

- [ ] Review process identity checks and shutdown behaviour.
- [ ] Review file writes and overwrite protection.
- [ ] Ensure no credentials, API tokens, private IP details or user data are committed.
- [ ] Ensure documentation explains EULA acceptance and online-mode security.
- [ ] Verify public-network guidance warns about CGNAT and management ports.
- [ ] Verify the license is present and matches `Cargo.toml`.

## Packaging and publication

- [ ] Test the release binary on a clean supported Linux environment.
- [ ] Record supported architectures and runtime requirements.
- [ ] Update `CHANGELOG.md` with known limitations.
- [ ] Review `README.md` installation and usage examples.
- [ ] Create and inspect the `v0.1.0` Git tag.
- [ ] Publish release notes and verified binary checksums.

## Known release considerations

- M05 background supervision targets Linux/Unix.
- Router and firewall configuration remain manual.
- Local port availability does not prove public reachability.
- Paper/plugin compatibility and Java requirements depend on selected versions.
