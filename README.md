<div align="center">

<img src="assets/orion-logo.webp" alt="Orion Server logo" width="220">

# Orion Server

### Your Minecraft server. Your rules. One command center.

**A lightweight Linux CLI for managing local Minecraft Paper server instances.**

[![Latest Release](https://img.shields.io/github/v/release/akirosensei/orion-server?include_prereleases&label=latest%20release)](https://github.com/akirosensei/orion-server/releases/latest)
[![License: MIT](https://img.shields.io/badge/License-MIT-blue.svg)](LICENSE)
[![Platform: Linux](https://img.shields.io/badge/platform-Linux-orange.svg)](#requirements)
[![Rust](https://img.shields.io/badge/built%20with-Rust-000000.svg?logo=rust)](https://www.rust-lang.org/)

[**Download Beta 0.1**](https://github.com/akirosensei/orion-server/releases/tag/v0.1.0-beta.1) · [Documentation](guide.md) · [Report a bug](https://github.com/akirosensei/orion-server/issues)

</div>

---

## 🌌 What is Orion Server?

Orion Server is a Rust-powered command-line tool that helps you manage Minecraft Paper servers on Linux. It brings server instances, Java runtimes, plugins, process controls, and networking diagnostics together in one lightweight workflow.

Whether you're running a private survival world or managing several local Paper instances, Orion gives you a consistent command center without hiding important server operations behind automation.

> **Beta notice:** Orion Server Beta 0.1 is an early release. Back up your worlds before testing, and expect rough edges. It is not yet recommended for production-critical servers.

## ✨ Features

- **Multiple server instances** — create and manage separate Paper server directories.
- **Reusable profiles** — define Java version, memory limits, and Paper version once.
- **Paper management** — discover versions and builds, download stable builds, and verify SHA-256 checksums.
- **Java management** — install and manage Eclipse Temurin JREs, detect system Java, and assign Java versions to instances.
- **Plugin management** — upload, list, and remove local plugin JAR files.
- **Background server control** — start, stop, restart, inspect status, and view logs.
- **Console commands** — send commands to a running Paper server.
- **Networking tools** — configure the bind address and port, inspect LAN details, and get guided hosting diagnostics.
- **Safety-minded defaults** — no automatic router/firewall changes, no automatic Paper updates, and no automatic crash restarts.

## 📦 Get Beta 0.1

The first beta release is available on GitHub:

**[Orion Server Beta 0.1 — v0.1.0-beta.1](https://github.com/akirosensei/orion-server/releases/tag/v0.1.0-beta.1)**

The GitHub release currently provides source archives (ZIP and TAR.GZ). To build the executable yourself, follow the instructions below.

## 🧰 Requirements

- Linux (background process supervision targets Linux/Unix).
- Rust toolchain with Rust 2024 edition support.
- Cargo.
- `tar` for installing managed Java runtimes.
- Internet connection for Paper and Java downloads.
- A compatible Java runtime for running Paper servers.

## 🔨 Build from source

```bash
git clone https://github.com/akirosensei/orion-server.git
cd orion-server

cargo check
cargo test
cargo build --release
```

The release executable is generated at:

```text
target/release/orion
```

You can run it directly during local testing:

```bash
cargo run -- --help
```

## 🚀 Quick start

Initialize Orion's data and configuration directories:

```bash
./target/release/orion init
```

Create a reusable profile and a server instance:

```bash
orion profile create survival \
  --java 21 \
  --min-memory 1G \
  --max-memory 2G \
  --paper-version 1.21.4

orion server create survival-01 --profile survival
```

Download a stable Paper build into the instance:

```bash
orion paper download 1.21.4 --instance survival-01
```

Before starting the server, review the Minecraft EULA and manually set `eula=true` in the instance's `eula.txt` only if you agree to it.

Then start and inspect the server:

```bash
orion server start survival-01
orion server status survival-01
orion server logs survival-01 --follow
```

For development, prefix commands with `cargo run --`. For example:

```bash
cargo run -- server status survival-01
```

## 🗂️ Command reference

### Profiles and instances

```bash
orion profile create survival --java 21 --min-memory 1G --max-memory 2G --paper-version 1.21.4
orion profile list
orion profile show survival

orion server create survival-01 --profile survival
orion server create creative-01 --manual --java 21 --min-memory 1G --max-memory 2G --paper-version 1.21.4
orion server list
orion server show survival-01
```

Each instance has its own directory and `instance.json` metadata, including a unique UUID, profile reference, Java major version, memory settings, Paper version, creation timestamp, and schema version.

### Paper management

```bash
orion paper versions
orion paper builds 1.21.4
orion paper download 1.21.4
orion paper download 1.21.4 --build 123
orion paper download 1.21.4 --instance survival-01
```

Orion downloads stable builds, verifies the advertised SHA-256 and size, and stores verified JARs in a shared cache. Paper updates are manual; Orion does not silently update servers or select alpha/beta builds.

### Java management

```bash
orion java detect
orion java list
orion java install 21
orion java show 21
orion java remove 21
orion server set-java survival-01 21
```

Orion manages Eclipse Temurin JRE packages on Linux x86_64 and aarch64. It can also detect Java executables on `PATH` and use a compatible system Java as a fallback. Managed runtimes are stored under `~/.local/share/orion-server/java/`.

### Plugin management

```bash
orion plugin upload survival-01 ./EssentialsX.jar ./Vault.jar
orion plugin upload survival-01 ./EssentialsX.jar --force
orion plugin list survival-01
orion plugin remove survival-01 EssentialsX.jar
```

Plugin management is local-file-only: Orion does not download plugins or provide a marketplace. Uploads go into the instance's `plugins/` directory. A running server is not restarted automatically; restart it manually to load plugin changes.

### Server lifecycle and console

```bash
orion server start survival-01
orion server stop survival-01
orion server restart survival-01
orion server status survival-01
orion server logs survival-01
orion server logs survival-01 --follow
orion server command survival-01 "say Hello from Orion!"
```

Orion starts Paper in the background using the instance's configured Java and memory settings. Console output is captured in `logs/console.log`; Paper's own `logs/latest.log` is left intact. Following logs can be stopped with Ctrl-C without stopping the server.

Orion sends the Minecraft `stop` command first when stopping a server. It does not automatically restart crashed servers or accept the Minecraft EULA.

### Networking

```bash
orion network show survival-01
orion network port survival-01 25565
orion network bind survival-01 0.0.0.0
orion network check survival-01
orion network lan survival-01
orion network diagnose survival-01
orion network guide survival-01
```

Changes to `server.properties` take effect after restarting the instance. `network check` briefly attempts to bind the configured address and port; an occupied result is expected when Paper is already running.

Local diagnostics do not prove public reachability. Router NAT, CGNAT, ISP filtering, and external firewall rules require separate checks. Orion does not modify firewall or router settings. Do not expose RCON or other management services publicly.

## 📁 Linux data paths

Orion follows XDG base directory conventions:

| Data | Default location |
|---|---|
| Application data | `~/.local/share/orion-server` |
| Configuration | `~/.config/orion-server/config.toml` |
| Instances | `~/.local/share/orion-server/instances/` |
| Managed Java | `~/.local/share/orion-server/java/` |

Existing configuration is validated and never overwritten.

## 🧪 Development and validation

```bash
cargo fmt --all -- --check
cargo test
cargo check --all-targets
cargo clippy --all-targets
cargo build --release
```

See [`docs/RELEASE_CHECKLIST.md`](docs/RELEASE_CHECKLIST.md) for the manual release checklist and [`CONTRIBUTING.md`](CONTRIBUTING.md) for contribution guidance.

## 🛡️ Operational notes

- Back up world folders before upgrades or experiments.
- Review the Minecraft EULA yourself; Orion does not accept it automatically.
- Keep `online-mode=true` for ordinary public servers unless you have deliberately configured a trusted authentication proxy.
- Do not expose RCON or management interfaces to the public internet.
- Change Paper builds deliberately and keep a known-good backup.
- Beta software can contain bugs; report reproducible issues with logs and environment details, after removing secrets and private information.

## 🗺️ Roadmap

- [x] M01 — CLI foundation and initialization
- [x] M02 — Profiles and instance management
- [x] M03 — Paper downloader
- [x] M04 — Java manager and plugin uploader
- [x] M05 — Server process engine
- [x] M06 — Networking tools
- [x] M07 — Testing and release preparation

**Next:** Beta 0.2 — planned improvements will be tracked in the repository.

## 🤝 Contributing

Bug reports, ideas, and contributions are welcome. Please read [`CONTRIBUTING.md`](CONTRIBUTING.md) before opening a pull request.

- [Open an issue](https://github.com/akirosensei/orion-server/issues)
- [View releases](https://github.com/akirosensei/orion-server/releases)

## 📄 License

Orion Server is distributed under the [MIT License](LICENSE).

---

<div align="center">

**Built with Rust. Made for server admins. Ready for the next orbit.** 🛰️

[GitHub Repository](https://github.com/akirosensei/orion-server) · [Beta 0.1 Release](https://github.com/akirosensei/orion-server/releases/tag/v0.1.0-beta.1)

</div>
