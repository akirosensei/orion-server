use anyhow::{Context, Result};
use clap::CommandFactory;
use tracing::info;

use crate::cli::{
    Cli, Command, JavaCommand, NetworkCommand, PaperCommand, PluginCommand, ProfileCommand,
    ServerCommand,
};
use crate::paper::{self, PaperClient};
use crate::storage::{self, ServerProfile};
use crate::{java, plugin};

pub fn run(cli: Cli) -> Result<()> {
    match cli.command {
        Some(Command::Init) => {
            let paths = storage::initialize()?;
            info!(data_dir = %paths.data_dir.display(), "Orion data directory ready");
            info!(config_file = %paths.config_file.display(), "Orion configuration ready");
            println!("Orion initialized successfully.");
            println!("Data:   {}", paths.data_dir.display());
            println!("Config: {}", paths.config_file.display());
        }
        Some(Command::Profile { command }) => {
            let paths = storage::initialize()?;
            match command {
                ProfileCommand::Create(args) => {
                    let profile = ServerProfile {
                        schema_version: 1,
                        id: uuid::Uuid::new_v4(),
                        name: args.name,
                        created_at_unix: current_unix(),
                        java_major: args.java,
                        min_memory: args.min_memory,
                        max_memory: args.max_memory,
                        paper_version: args.paper_version,
                    };
                    storage::create_profile(&paths, profile.clone())?;
                    println!("Created profile '{}'.", profile.name);
                    println!("Profile ID: {}", profile.id);
                }
                ProfileCommand::List => {
                    let profiles = storage::list_profiles(&paths)?;
                    if profiles.is_empty() {
                        println!("No profiles found. Create one with: orion profile create <name>");
                    } else {
                        println!(
                            "{:<20} {:<8} {:<10} {:<10} PAPER",
                            "NAME", "JAVA", "MIN RAM", "MAX RAM"
                        );
                        for profile in profiles {
                            println!(
                                "{:<20} {:<8} {:<10} {:<10} {}",
                                profile.name,
                                profile.java_major,
                                profile.min_memory,
                                profile.max_memory,
                                profile.paper_version
                            );
                        }
                    }
                }
                ProfileCommand::Show { name } => {
                    let profile = storage::load_profile(&paths, &name)?;
                    println!("{}", serde_json::to_string_pretty(&profile)?);
                }
            }
        }
        Some(Command::Paper { command }) => {
            let paths = storage::initialize()?;
            let client = PaperClient::new()?;
            match command {
                PaperCommand::Versions => {
                    let versions = client.versions()?;
                    if versions.is_empty() {
                        println!("No Paper versions found.");
                    } else {
                        for version in versions {
                            println!("{version}");
                        }
                    }
                }
                PaperCommand::Builds { version } => {
                    let builds = client.builds(&version)?;
                    if builds.is_empty() {
                        println!("No builds found for Paper {version}.");
                    } else {
                        println!("{:<10} {:<12} {:<12} JAR", "BUILD", "CHANNEL", "SIZE");
                        for build in builds {
                            let size = build
                                .size
                                .map(format_bytes)
                                .unwrap_or_else(|| "unknown".into());
                            println!(
                                "{:<10} {:<12} {:<12} {}",
                                build.id, build.channel, size, build.name
                            );
                        }
                    }
                }
                PaperCommand::Download(args) => {
                    let builds = client.builds(&args.version)?;
                    let build = if let Some(id) = args.build {
                        builds.into_iter().find(|b| b.id == id).context(format!(
                            "Paper build {id} not found for version {}",
                            args.version
                        ))?
                    } else {
                        builds
                            .into_iter()
                            .find(|b| b.channel == "STABLE")
                            .context(format!(
                                "no stable Paper build available for version {}",
                                args.version
                            ))?
                    };
                    if build.channel != "STABLE" {
                        anyhow::bail!(
                            "build {} is {}; Beta 0.1 only installs STABLE builds",
                            build.id,
                            build.channel
                        );
                    }
                    let cached = paper::cache_path(&paths.data_dir, &args.version, build.id);
                    if cached.is_file() {
                        let bytes =
                            std::fs::read(&cached).context("failed to read cached Paper JAR")?;
                        use sha2::{Digest, Sha256};
                        let hash = format!("{:x}", Sha256::digest(&bytes));
                        if hash != build.sha256 {
                            std::fs::remove_file(&cached)
                                .context("failed to remove invalid cached JAR")?;
                        }
                    }
                    if !cached.is_file() {
                        println!(
                            "Downloading Paper {} build {} ({})...",
                            args.version, build.id, build.channel
                        );
                        client.download_verified(&build, &cached)?;
                    } else {
                        println!("Using verified cached Paper JAR.");
                    }
                    println!("Cache: {}", cached.display());
                    if let Some(instance_name) = args.instance {
                        let metadata = storage::load_instance(&paths, &instance_name)?;
                        if metadata.paper_version != args.version {
                            anyhow::bail!(
                                "instance '{}' targets Paper {}, not {}; update its profile/metadata first",
                                instance_name,
                                metadata.paper_version,
                                args.version
                            );
                        }
                        let instance_dir = paths.instances_dir.join(&instance_name);
                        let target = instance_dir.join("server.jar");
                        let temp = instance_dir.join("server.jar.tmp");
                        std::fs::copy(&cached, &temp)
                            .context("failed to copy Paper JAR into instance")?;
                        std::fs::rename(&temp, &target)
                            .context("failed to install Paper JAR into instance")?;
                        storage::record_paper_install(
                            &paths,
                            &instance_name,
                            build.id,
                            &build.sha256,
                        )?;
                        println!("Installed: {}", target.display());
                        println!(
                            "Instance metadata updated with build {} and SHA-256.",
                            build.id
                        );
                    }
                    println!("SHA-256: {}", build.sha256);
                }
            }
        }
        Some(Command::Java { command }) => {
            let paths = storage::initialize()?;
            match command {
                JavaCommand::Detect => {
                    let detected = java::detect_system()?;
                    if detected.is_empty() {
                        println!("No Java installations detected on PATH.");
                    } else {
                        println!("{:<8} {:<34} PATH", "JAVA", "VERSION");
                        for item in detected {
                            println!(
                                "{:<8} {:<34} {}",
                                item.major,
                                item.version,
                                item.path.display()
                            );
                        }
                    }
                }
                JavaCommand::List => {
                    let (managed, detected) = java::list_all(&paths.java_dir)?;
                    println!("Managed Temurin JREs:");
                    if managed.is_empty() {
                        println!("  None installed.");
                    }
                    for item in managed {
                        println!(
                            "  Java {} | {} | {}",
                            item.major,
                            item.version,
                            item.java_path.display()
                        );
                    }
                    println!("System Java detected on PATH:");
                    if detected.is_empty() {
                        println!("  None detected.");
                    }
                    for item in detected {
                        println!(
                            "  Java {} | {} | {}",
                            item.major,
                            item.version,
                            item.path.display()
                        );
                    }
                }
                JavaCommand::Install { major } => {
                    println!("Downloading Eclipse Temurin JRE {major}...");
                    let runtime = java::install(&paths.java_dir, major)?;
                    println!("Installed Temurin JRE {}.", runtime.major);
                    println!("Version: {}", runtime.version);
                    println!("Java: {}", runtime.java_path.display());
                }
                JavaCommand::Show { major } => {
                    let managed = java::list_managed(&paths.java_dir)?;
                    let detected = java::detect_system()?;
                    let managed_matches: Vec<_> =
                        managed.iter().filter(|item| item.major == major).collect();
                    let system_matches: Vec<_> =
                        detected.iter().filter(|item| item.major == major).collect();
                    if managed_matches.is_empty() && system_matches.is_empty() {
                        anyhow::bail!("Java {major} was not found as a managed runtime or on PATH");
                    }
                    for item in managed_matches {
                        println!("Managed Temurin JRE {}", item.major);
                        println!("Version: {}", item.version);
                        println!("Path: {}", item.java_path.display());
                    }
                    for item in system_matches {
                        println!("System Java {}", item.major);
                        println!("Version: {}", item.version);
                        println!("Path: {}", item.path.display());
                    }
                }
                JavaCommand::Remove { major } => {
                    let instances = storage::list_instances(&paths)?;
                    let users: Vec<_> = instances
                        .iter()
                        .filter(|instance| instance.java_major == major)
                        .map(|instance| instance.name.as_str())
                        .collect();
                    if !users.is_empty() {
                        anyhow::bail!(
                            "cannot remove Java {major}: referenced by server instance(s): {}",
                            users.join(", ")
                        );
                    }
                    java::remove(&paths.java_dir, major)?;
                    println!("Removed Orion-managed Java {major}.");
                }
            }
        }
        Some(Command::Plugin { command }) => {
            let paths = storage::initialize()?;
            match command {
                PluginCommand::Upload(args) => {
                    storage::load_instance(&paths, &args.instance)?;
                    let instance_dir = paths.instances_dir.join(&args.instance);
                    let uploaded = plugin::upload(&instance_dir, &args.files, args.force)?;
                    for item in uploaded {
                        println!("Uploaded {} ({}).", item.filename, format_bytes(item.size));
                    }
                    println!("Plugin files copied. Restart the server manually to load them.");
                }
                PluginCommand::List { instance } => {
                    storage::load_instance(&paths, &instance)?;
                    let items = plugin::list(&paths.instances_dir.join(&instance))?;
                    if items.is_empty() {
                        println!("No plugin JAR files found in '{instance}'.");
                    } else {
                        println!("{:<40} SIZE", "PLUGIN");
                        for item in items {
                            println!("{:<40} {}", item.filename, format_bytes(item.size));
                        }
                    }
                }
                PluginCommand::Remove { instance, filename } => {
                    storage::load_instance(&paths, &instance)?;
                    plugin::remove(&paths.instances_dir.join(&instance), &filename)?;
                    println!("Removed plugin '{filename}' from '{instance}'.");
                    println!(
                        "If the server is running, restart it manually for the change to take effect."
                    );
                }
            }
        }
        Some(Command::Network { command }) => {
            let paths = storage::initialize()?;
            let instance_name = match &command {
                NetworkCommand::Show { instance }
                | NetworkCommand::Port { instance, .. }
                | NetworkCommand::Bind { instance, .. }
                | NetworkCommand::Check { instance }
                | NetworkCommand::Lan { instance }
                | NetworkCommand::Diagnose { instance }
                | NetworkCommand::Guide { instance } => instance,
            };
            storage::load_instance(&paths, instance_name)?;
            let instance_dir = paths.instances_dir.join(instance_name);
            match command {
                NetworkCommand::Show { instance } => {
                    let config = crate::network::read_config(&instance_dir)?;
                    crate::network::print_show(&instance, &config);
                }
                NetworkCommand::Port { instance, port } => {
                    crate::network::set_port(&instance_dir, port)?;
                    println!(
                        "Set TCP port {port} for '{instance}'. Restart the server for this change to take effect."
                    );
                }
                NetworkCommand::Bind { instance, address } => {
                    crate::network::set_bind(&instance_dir, &address)?;
                    println!(
                        "Set bind address '{}' for '{instance}'. Restart the server for this change to take effect.",
                        if address.is_empty() {
                            "(Paper default)"
                        } else {
                            &address
                        }
                    );
                }
                NetworkCommand::Check { instance: _ } => {
                    let config = crate::network::read_config(&instance_dir)?;
                    match crate::network::check_port(&config)? {
                        true => println!(
                            "TCP port {} is available on the configured bind address.",
                            config.port
                        ),
                        false => println!(
                            "TCP port {} is occupied. If the server is running, this is expected.",
                            config.port
                        ),
                    }
                }
                NetworkCommand::Lan { instance } => {
                    let config = crate::network::read_config(&instance_dir)?;
                    crate::network::print_lan(&instance, &config);
                }
                NetworkCommand::Diagnose { instance } => {
                    let config = crate::network::read_config(&instance_dir)?;
                    crate::network::print_diagnose(&instance, &config)?;
                }
                NetworkCommand::Guide { instance: _ } => {
                    let config = crate::network::read_config(&instance_dir)?;
                    crate::network::print_guide(&config);
                }
            }
        }
        Some(Command::Supervisor(args)) => {
            crate::process::supervise(args)?;
        }
        Some(Command::Server { command }) => {
            let paths = storage::initialize()?;
            match command {
                ServerCommand::Create(args) => {
                    let profile_data = if let Some(profile_name) = args.profile {
                        storage::load_profile(&paths, &profile_name)?
                    } else {
                        let paper_version = args
                            .paper_version
                            .context("--paper-version is required when using --manual")?;
                        ServerProfile {
                            schema_version: 1,
                            id: uuid::Uuid::new_v4(),
                            name: "manual".to_owned(),
                            created_at_unix: current_unix(),
                            java_major: args.java,
                            min_memory: args.min_memory,
                            max_memory: args.max_memory,
                            paper_version,
                        }
                    };
                    let instance = storage::create_instance(&paths, &args.name, &profile_data)?;
                    println!("Created server instance '{}'.", instance.name);
                    println!("Instance ID: {}", instance.id);
                    println!(
                        "Metadata: {}",
                        paths
                            .instances_dir
                            .join(&instance.name)
                            .join("instance.json")
                            .display()
                    );
                }
                ServerCommand::List => {
                    let instances = storage::list_instances(&paths)?;
                    if instances.is_empty() {
                        println!(
                            "No server instances found. Create one with: orion server create <name> --profile <profile>"
                        );
                    } else {
                        println!(
                            "{:<20} {:<10} {:<8} {:<10} PAPER",
                            "NAME", "PROFILE", "JAVA", "MAX RAM"
                        );
                        for instance in instances {
                            println!(
                                "{:<20} {:<10} {:<8} {:<10} {}",
                                instance.name,
                                instance.profile_name,
                                instance.java_major,
                                instance.max_memory,
                                instance.paper_version
                            );
                        }
                    }
                }
                ServerCommand::Show { name } => {
                    let instance = storage::load_instance(&paths, &name)?;
                    println!("{}", serde_json::to_string_pretty(&instance)?);
                }
                ServerCommand::SetJava { name, major } => {
                    storage::set_instance_java(&paths, &name, major)?;
                    println!("Assigned Java {major} to server instance '{name}'.");
                    println!(
                        "Orion will prefer its managed Temurin JRE and fall back to compatible system Java."
                    );
                }
                ServerCommand::Start { name } => {
                    crate::process::start(&paths, &name)?;
                }
                ServerCommand::Stop { name } => {
                    crate::process::stop(&paths, &name)?;
                }
                ServerCommand::Restart { name } => {
                    crate::process::restart(&paths, &name)?;
                }
                ServerCommand::Status { name } => {
                    crate::process::print_status(&paths, &name)?;
                }
                ServerCommand::Logs { name, follow } => {
                    crate::process::show_logs(&paths, &name, follow)?;
                }
                ServerCommand::SendCommand { name, command } => {
                    crate::process::send_command(&paths, &name, &command)?;
                }
            }
        }
        None => {
            let mut command = Cli::command();
            command.print_help()?;
            println!();
        }
    }
    Ok(())
}

fn format_bytes(bytes: u64) -> String {
    if bytes >= 1024 * 1024 {
        format!("{:.1} MiB", bytes as f64 / (1024.0 * 1024.0))
    } else {
        format!("{:.1} KiB", bytes as f64 / 1024.0)
    }
}

fn current_unix() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs()
}
