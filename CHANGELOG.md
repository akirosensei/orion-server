# Changelog

## 0.1.0-beta.1 — Milestone 03

- Added PaperMC Fill Downloads API v3 integration.
- Added Paper version and build discovery.
- Added stable-build-only downloads and explicit build selection.
- Added SHA-256 and advertised file-size verification.
- Added a shared local Paper JAR cache.
- Added optional installation into an instance as `server.jar`.
- Added build number and checksum to instance metadata.
- Kept Paper updates manual; no background updater is included.

PaperMC API reference: https://docs.papermc.io/misc/downloads-service/


## M04 — Java Manager and Plugin Uploader

- Added system Java detection and managed Eclipse Temurin JRE installation for Linux x86_64/aarch64.
- Added checksum-verified Temurin downloads and a persistent Java runtime registry.
- Added Java runtime listing, inspection, removal and per-instance Java version assignment.
- Added compatible system Java fallback resolution.
- Added local plugin JAR upload, listing and removal commands.
- Added overwrite protection; plugin uploads never trigger a server restart.
- No plugin download or marketplace functionality was added.


## M05 — Server Process Engine

- Added background Paper server startup using a detached Orion supervisor.
- Added graceful stop, restart, process status, console command, and console log commands.
- Added per-instance runtime PID/status metadata and a local Unix-domain control socket.
- Added Java runtime resolution to server startup, with managed Temurin preference and compatible system Java fallback.
- Added stdout/stderr capture to `logs/console.log`; Paper's own logs remain in its normal `logs/` directory.
- Added stale supervisor state detection and bounded graceful-shutdown timeout.

## [Unreleased] - M06 Networking

- Added `orion network` commands to show and configure Paper's bind address and TCP port.
- Added local port availability checks and LAN address discovery.
- Added public-network diagnostics and manual firewall/router setup guidance.
- Network configuration updates preserve unrelated `server.properties` entries and require a server restart.
- Orion does not change firewall or router settings and does not claim to verify public reachability from local checks.
