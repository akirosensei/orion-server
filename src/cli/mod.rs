use clap::{Args, Parser, Subcommand};

#[derive(Debug, Parser)]
#[command(
    name = "orion",
    version,
    about = "A lightweight Minecraft Paper server manager",
    long_about = "Orion Server manages local Minecraft Paper server instances."
)]
pub struct Cli {
    #[command(subcommand)]
    pub command: Option<Command>,
}

#[derive(Debug, Subcommand)]
pub enum Command {
    /// Create Orion's local data and configuration directories.
    Init,
    /// Create and inspect reusable server profiles.
    Profile {
        #[command(subcommand)]
        command: ProfileCommand,
    },
    /// Create and inspect server instances.
    Server {
        #[command(subcommand)]
        command: ServerCommand,
    },
    /// Discover and download Paper server builds.
    Paper {
        #[command(subcommand)]
        command: PaperCommand,
    },
    /// Detect, install and manage Java runtimes.
    Java {
        #[command(subcommand)]
        command: JavaCommand,
    },
    /// Upload and manage local plugin JAR files.
    Plugin {
        #[command(subcommand)]
        command: PluginCommand,
    },
    /// Inspect and configure server networking.
    Network {
        #[command(subcommand)]
        command: NetworkCommand,
    },
    /// Internal background supervisor (not intended for direct use).
    #[command(hide = true, name = "__supervisor")]
    Supervisor(SupervisorArgs),
}

#[derive(Debug, Subcommand)]
pub enum NetworkCommand {
    /// Show the bind address and TCP port configured for an instance.
    Show { instance: String },
    /// Set the Minecraft TCP port (takes effect after server restart).
    Port { instance: String, port: u16 },
    /// Set the bind IP; use an empty string for Paper's default.
    Bind { instance: String, address: String },
    /// Check whether the configured local TCP port is available.
    Check { instance: String },
    /// Show the detected LAN connection address.
    Lan { instance: String },
    /// Run local network diagnostics (does not test public reachability).
    Diagnose { instance: String },
    /// Show manual firewall and router port-forwarding guidance.
    Guide { instance: String },
}

#[derive(Debug, Subcommand)]
pub enum ProfileCommand {
    /// Create a server profile.
    Create(ProfileCreateArgs),
    /// List saved profiles.
    List,
    /// Show a profile's settings.
    Show { name: String },
}

#[derive(Debug, Args)]
pub struct ProfileCreateArgs {
    /// Profile name (letters, numbers, hyphens and underscores).
    pub name: String,
    /// Required Java major version, for example 21.
    #[arg(long, default_value_t = 21)]
    pub java: u16,
    /// Minimum heap size, for example 1G.
    #[arg(long, default_value = "1G")]
    pub min_memory: String,
    /// Maximum heap size, for example 2G.
    #[arg(long, default_value = "2G")]
    pub max_memory: String,
    /// Paper Minecraft version, for example 1.21.4.
    #[arg(long)]
    pub paper_version: String,
}

#[derive(Debug, Subcommand)]
pub enum ServerCommand {
    /// Create an instance from a saved profile.
    Create(ServerCreateArgs),
    /// List registered server instances.
    List,
    /// Show an instance's metadata.
    Show { name: String },
    /// Change the Java major version assigned to an instance.
    SetJava { name: String, major: u16 },
    /// Start a Paper server in the background.
    Start { name: String },
    /// Gracefully stop a running Paper server.
    Stop { name: String },
    /// Restart a Paper server.
    Restart { name: String },
    /// Show the process status of a server.
    Status { name: String },
    /// Show server console output; use --follow to stream new output.
    Logs {
        name: String,
        #[arg(long)]
        follow: bool,
    },
    /// Send a command to the running Paper console.
    #[command(name = "command")]
    SendCommand { name: String, command: String },
}

#[derive(Debug, Args)]
pub struct ServerCreateArgs {
    /// Instance name.
    pub name: String,
    /// Saved profile to copy settings from.
    #[arg(long, required_unless_present = "manual", conflicts_with = "manual")]
    pub profile: Option<String>,
    /// Create using settings supplied directly instead of a saved profile.
    #[arg(long)]
    pub manual: bool,
    /// Java major version for manual creation.
    #[arg(long, default_value_t = 21)]
    pub java: u16,
    /// Minimum heap size for manual creation.
    #[arg(long, default_value = "1G")]
    pub min_memory: String,
    /// Maximum heap size for manual creation.
    #[arg(long, default_value = "2G")]
    pub max_memory: String,
    /// Paper Minecraft version for manual creation (required with --manual).
    #[arg(long)]
    pub paper_version: Option<String>,
}

#[derive(Debug, Subcommand)]
pub enum PaperCommand {
    /// List Minecraft versions supported by Paper.
    Versions,
    /// List available builds for a Minecraft version.
    Builds { version: String },
    /// Download a stable Paper build into the shared cache, optionally installing it into an instance.
    Download(PaperDownloadArgs),
}

#[derive(Debug, Args)]
pub struct PaperDownloadArgs {
    /// Minecraft version, for example 1.21.4.
    pub version: String,
    /// Exact build number. Defaults to the newest stable build.
    #[arg(long)]
    pub build: Option<u32>,
    /// Also copy the verified JAR into this server instance as server.jar.
    #[arg(long)]
    pub instance: Option<String>,
}

#[derive(Debug, Subcommand)]
pub enum JavaCommand {
    /// Detect Java installations available on PATH.
    Detect,
    /// List detected and Orion-managed Java runtimes.
    List,
    /// Install an Eclipse Temurin JRE for a Java major version.
    Install { major: u16 },
    /// Show details for a Java major version.
    Show { major: u16 },
    /// Remove an Orion-managed Java runtime.
    Remove { major: u16 },
}

#[derive(Debug, Subcommand)]
pub enum PluginCommand {
    /// Copy one or more local plugin JAR files into a server instance.
    Upload(PluginUploadArgs),
    /// List plugin JAR files installed in a server instance.
    List { instance: String },
    /// Remove an installed plugin JAR file.
    Remove { instance: String, filename: String },
}

#[derive(Debug, Args)]
pub struct PluginUploadArgs {
    /// Target server instance.
    pub instance: String,
    /// Local plugin JAR file(s).
    #[arg(required = true, num_args = 1..)]
    pub files: Vec<std::path::PathBuf>,
    /// Replace an existing plugin with the same filename.
    #[arg(long)]
    pub force: bool,
}

#[derive(Debug, Args)]
pub struct SupervisorArgs {
    /// Instance directory managed by this supervisor.
    #[arg(long)]
    pub instance_dir: std::path::PathBuf,
    /// Resolved Java executable.
    #[arg(long)]
    pub java_path: std::path::PathBuf,
    /// Minimum heap size.
    #[arg(long)]
    pub min_memory: String,
    /// Maximum heap size.
    #[arg(long)]
    pub max_memory: String,
}
