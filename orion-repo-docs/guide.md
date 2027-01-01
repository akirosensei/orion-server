# Orion Server Guide

This guide covers the Beta 0.1 workflow for managing Paper server instances with Orion.

> Orion is beta software. Keep independent backups of server worlds, plugins, and configuration. Check `orion --help` if a command differs in your build.

## 1. Install and initialize

Build Orion from the repository:

```bash
git clone https://github.com/akirosensei/orion-server.git
cd orion-server
cargo build --release
```

Run the binary directly:

```bash
./target/release/orion init
```

If you install or copy the binary into a directory on your `PATH`, you can use `orion` instead of `./target/release/orion`.

On Linux, Orion's application data is typically stored under:

```text
~/.local/share/orion-server/
```

Do not delete this directory when updating the executable. It contains your Orion configuration and server data.

## 2. Create a profile

A profile stores reusable server settings: Java major version, minimum and maximum memory, and Paper Minecraft version.

Example:

```bash
orion profile create survival \
  --java 21 \
  --min-memory 1G \
  --max-memory 2G \
  --paper-version 1.21.4
```

List and inspect profiles:

```bash
orion profile list
orion profile show survival
```

Choose a Java version compatible with the Minecraft/Paper version you plan to run.

## 3. Create a server instance

Create an instance from a profile:

```bash
orion server create survival-01 --profile survival
```

List and inspect instances:

```bash
orion server list
orion server show survival-01
```

Each instance has its own directory and server files. Use a different instance name for another independent server.

## 4. Manage Java

Detect Java installations available on `PATH`:

```bash
orion java detect
```

List managed Temurin JREs and detected system Java:

```bash
orion java list
```

Install a managed Temurin JRE (example: Java 21):

```bash
orion java install 21
```

Assign a Java major version to an instance:

```bash
orion server set-java survival-01 21
```

Inspect a version:

```bash
orion java show 21
```

Orion prefers the assigned managed Temurin JRE. If it is unavailable, Orion can use compatible system Java. It should not silently select an incompatible runtime.

Do not remove a managed Java version while an instance still references it:

```bash
orion java remove 21
```

## 5. Download and install Paper

List available Paper versions:

```bash
orion paper versions
```

List builds for a Minecraft version:

```bash
orion paper builds 1.21.4
```

Download the stable build and install it into an instance:

```bash
orion paper download 1.21.4 --instance survival-01
```

To select a particular build, use the build ID shown by `orion paper builds`:

```bash
orion paper download 1.21.4 --build <BUILD_ID> --instance survival-01
```

Orion verifies the downloaded artifact using the checksum provided by Paper. Paper updates are manual; review the target version and build before installing.

## 6. Accept the Minecraft EULA

On first startup, Paper may create an `eula.txt` file and stop until the EULA is accepted.

Read the EULA at the official Minecraft EULA page before accepting it. If you agree, edit the instance's `eula.txt` and set:

```properties
eula=true
```

Do not accept the EULA on behalf of someone else. The file belongs in the instance root, alongside `server.jar` and `server.properties`.

## 7. Start and manage the server

Start the instance in the background:

```bash
orion server start survival-01
```

Check status:

```bash
orion server status survival-01
```

View recent logs:

```bash
orion server logs survival-01
```

Follow logs:

```bash
orion server logs survival-01 --follow
```

Send a command to the Paper console:

```bash
orion server command survival-01 "say Hello from Orion!"
```

Stop or restart:

```bash
orion server stop survival-01
orion server restart survival-01
```

Orion's background process manager is responsible for the server lifecycle. Do not manually kill arbitrary Java processes by PID; use Orion's stop command so it can verify process identity and request a graceful shutdown.

## 8. Manage plugins

Upload one or more local plugin JARs:

```bash
orion plugin upload survival-01 ./plugins/ExamplePlugin.jar
```

Upload multiple JARs:

```bash
orion plugin upload survival-01 ./plugins/PluginA.jar ./plugins/PluginB.jar
```

List installed plugin JARs:

```bash
orion plugin list survival-01
```

Remove a plugin:

```bash
orion plugin remove survival-01 ExamplePlugin.jar
```

If a destination filename already exists, use `--force` only when you intentionally want to overwrite it:

```bash
orion plugin upload survival-01 ./plugins/ExamplePlugin.jar --force
```

Plugin changes do not automatically restart the server. Restart manually when it is safe to do so. Only install plugins from sources you trust and that are compatible with your server version.

## 9. Configure networking

Inspect the instance's bind address and port:

```bash
orion network show survival-01
```

Set the TCP port:

```bash
orion network port survival-01 25565
```

Set the bind address (example: listen on all IPv4 interfaces):

```bash
orion network bind survival-01 0.0.0.0
```

Changes to `server.properties` require a server restart to take effect.

Check whether the configured local port is available:

```bash
orion network check survival-01
```

If the server is already running, an occupied port is expected. A local port check does not prove that the server is reachable from the public internet.

Show LAN information and diagnostics:

```bash
orion network lan survival-01
orion network diagnose survival-01
orion network guide survival-01
```

Orion does not automatically change router settings or firewall rules. Router port forwarding and firewall configuration must be done manually by the network administrator. Some internet connections use CGNAT, which can prevent inbound IPv4 connections even when local firewall settings are correct.

Never expose RCON or Orion management services publicly. For a public Minecraft server, use `online-mode=true` unless you have deliberately configured a trusted proxy with secure authentication.

## 10. Backups and upgrades

Before changing Paper versions, plugins, Java, or server configuration:

1. Stop the instance cleanly.
2. Back up the complete instance directory, especially world folders, `plugins/`, `server.properties`, and other configuration.
3. Keep the backup outside the instance directory.
4. Make one change at a time.
5. Start the server and inspect logs before allowing players to join.

Do not assume a downgrade is safe. Newer server versions may update world data in ways older versions cannot read.

## 11. Troubleshooting

### `orion: command not found`

Run the binary directly:

```bash
./target/release/orion --help
```

Or place the release binary in a directory on your `PATH`.

### Java runtime not found or incompatible

Check available runtimes:

```bash
orion java detect
orion java list
orion java show 21
```

Install and assign a compatible Temurin JRE:

```bash
orion java install 21
orion server set-java survival-01 21
```

The required Java major version depends on the Paper/Minecraft release.

### Paper stops because the EULA is not accepted

Read the Minecraft EULA. If you agree, set `eula=true` in the instance root's `eula.txt`, then start the instance again.

### Port is occupied

If the instance is running, this is normal. Otherwise, inspect which local process owns the port using your Linux tools, and avoid terminating a process unless you know what it is.

### Server starts but cannot be reached from outside the LAN

Check the instance port and bind settings, host firewall, router forwarding, ISP restrictions, and possible CGNAT. Test from a network outside your LAN. Orion's local diagnostics alone cannot confirm public reachability.

### Server exits unexpectedly

Inspect:

```bash
orion server status survival-01
orion server logs survival-01
```

Check Java compatibility, Paper logs, plugin compatibility, available memory, and disk space. Orion Beta 0.1 does not automatically restart a crashed server.

## 12. Useful command summary

```bash
orion --help
orion profile --help
orion paper --help
orion java --help
orion server --help
orion plugin --help
orion network --help
```

For bugs, include the Orion version, Linux distribution, Rust version (if building from source), exact command, and relevant log output. Remove secrets, public IPs if you do not want to disclose them, and private server details before posting logs publicly.
