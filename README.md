# Orion Server

A lightweight Linux CLI for managing local Minecraft Paper server instances.

## Requirements

- Rust toolchain with Rust 2024 edition support
- Cargo

## Build and test

```bash
cargo check
cargo test
cargo build --release
```

## Initialize

```bash
orion init
```

Or use Cargo during development:

```bash
cargo run -- init
```

## Profiles

Create a reusable profile:

```bash
orion profile create survival --java 21 --min-memory 1G --max-memory 2G --paper-version 1.21.4
orion profile list
orion profile show survival
```

## Server instances

Create an instance from a profile and inspect it:

```bash
orion server create survival-01 --profile survival
# Or create directly without saving a reusable profile:
orion server create creative-01 --manual --java 21 --min-memory 1G --max-memory 2G --paper-version 1.21.4
orion server list
orion server show survival-01
```

Each instance receives its own directory and `instance.json` metadata file. Instance metadata stores a unique UUID, profile reference, Java major version, memory settings, Paper version, creation timestamp and schema version. This milestone creates the instance layout only; Paper downloading and process management arrive in later milestones.

## Paper downloads (Milestone 03)

Paper downloads use the current PaperMC Fill Downloads API v3 (not the retired v2 API). Orion sends a descriptive User-Agent, lists versions/builds, accepts explicit build selection, downloads stable builds only, verifies the advertised SHA-256 and size, and stores verified JARs in a shared cache. With `--instance`, Orion copies the JAR into that instance as `server.jar` and records the build/checksum in `instance.json`.

```bash
orion paper versions
orion paper builds 1.21.4
orion paper download 1.21.4                 # newest STABLE build
orion paper download 1.21.4 --build 123     # exact stable build
orion paper download 1.21.4 --instance survival-01
```

During development use `cargo run -- paper ...`. Downloads require an internet connection. Orion never silently selects alpha/beta builds and does not auto-update servers.

## Linux paths

Orion follows XDG base directory conventions through the `directories` crate:

- Data: `$XDG_DATA_HOME/orion-server` (usually `~/.local/share/orion-server`)
- Config: `$XDG_CONFIG_HOME/orion-server/config.toml` (usually `~/.config/orion-server/config.toml`)
- Instances: `<data-dir>/instances/<instance-name>/instance.json`
- Profiles: `<data-dir>/profiles/<profile-name>.json`

Existing configuration is validated but never overwritten.

## Milestones

- [x] M01 — CLI foundation and local directory initialization
- [x] M02 — Profile and instance metadata storage, persistence and validation
- [x] M03 — Paper downloader
- [x] M04 — Java manager and plugin uploader
- [x] M05 — Server process engine (functional validation)
- [x] M06 — Networking (functional validation)
- [ ] M07 — Testing and release hardening


## Java management (M04)

Orion manages Eclipse Temurin JRE packages on Linux x86_64 and aarch64 (the standard `tar` utility must be installed). It can also detect Java executables available on `PATH` and uses a compatible system Java as a fallback when no managed runtime is available.

```bash
orion java detect
orion java list
orion java install 21
orion java show 21
orion java remove 21
orion server set-java survival-01 21
```

Java downloads are checked against the SHA-256 checksum published by Adoptium before extraction. Orion-managed runtimes are stored under `~/.local/share/orion-server/java/`.

## Plugin file management (M04)

Plugin management is local-file-only. Orion does not download plugins or provide a plugin marketplace.

```bash
orion plugin upload survival-01 ./EssentialsX.jar ./Vault.jar
orion plugin upload survival-01 ./EssentialsX.jar --force
orion plugin list survival-01
orion plugin remove survival-01 EssentialsX.jar
```

Uploads copy JAR files into the selected instance's `plugins/` directory. Orion does not restart a running server; restart it manually to load or unload plugin changes.


## Running Paper servers (M05)

M05 starts Paper instances in the background. A downloaded Paper JAR must be installed into the instance first:

```bash
orion paper download 1.21.4 --instance survival-01
orion server start survival-01
orion server status survival-01
orion server command survival-01 "list"
orion server logs survival-01
orion server logs survival-01 --follow
orion server stop survival-01
orion server restart survival-01
```

Orion resolves the instance's configured Java major version, preferring an Orion-managed Temurin JRE and falling back to a compatible system Java. It starts `server.jar` with the instance's configured `-Xms` and `-Xmx` values and uses the instance directory as the working directory.

The background supervisor owns the Paper process and exposes a local Unix-domain control socket under the instance's `runtime/` directory. Process output is captured in `logs/console.log`; Paper's own `logs/latest.log` remains untouched. `logs --follow` can be stopped with Ctrl-C without stopping the Minecraft server.

Stopping sends the Minecraft `stop` command first. If Paper does not exit within 60 seconds, Orion terminates that Paper process only. Orion does not automatically restart crashed servers. It does not automatically accept the Minecraft EULA; review and set `eula=true` in the instance's `eula.txt` yourself before running a server.

Background supervision currently targets Linux/Unix. The supervisor is detached from the invoking terminal and remains running after the start command exits.

## Networking (M06)

Orion can inspect and configure the Paper listener, show LAN connection details, check the local TCP port, and provide manual public-hosting guidance. Changes to `server.properties` take effect after restarting the instance. Orion does not modify host firewall or router settings, and local diagnostics do not claim to verify public reachability.

```bash
orion network show survival-01
orion network port survival-01 25565
orion network bind survival-01 0.0.0.0
orion network check survival-01
orion network lan survival-01
orion network diagnose survival-01
orion network guide survival-01
```

Use an empty bind address to restore Paper's default behaviour:

```bash
orion network bind survival-01 ""
```

`network check` attempts to bind the configured address/port briefly. If Paper is already running, an occupied result is expected. `network diagnose` reports local information only; router NAT, CGNAT, ISP filtering, and external firewall rules require separate checks. For public hosting, manually allow inbound TCP on the configured Minecraft port and forward that port on the router to the host's LAN address. Do not expose RCON or other management services publicly.


## Release validation (M07)

Before publishing Beta 0.1, run the checks below on a clean Linux environment:

```bash
cargo fmt --all -- --check
cargo test
cargo check --all-targets
cargo clippy --all-targets
cargo build --release
```

Then perform the manual release checks in [`docs/RELEASE_CHECKLIST.md`](docs/RELEASE_CHECKLIST.md).
Do not publish a release until the checks pass and the packaged binary has been tested
on a clean user account or machine.
