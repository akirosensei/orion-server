use anyhow::{Context, Result, bail};
use std::{
    fs,
    net::{IpAddr, Ipv4Addr, SocketAddr, TcpListener, UdpSocket},
    path::Path,
};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NetworkConfig {
    pub bind_address: String,
    pub port: u16,
}

pub fn read_config(instance_dir: &Path) -> Result<NetworkConfig> {
    let path = instance_dir.join("server.properties");
    let contents = if path.exists() {
        fs::read_to_string(&path).with_context(|| format!("failed to read {}", path.display()))?
    } else {
        String::new()
    };
    let mut bind_address = String::new();
    let mut port = 25565u16;
    for line in contents.lines() {
        let Some((key, value)) = line.split_once('=') else {
            continue;
        };
        match key.trim() {
            "server-ip" => bind_address = value.trim().to_owned(),
            "server-port" => {
                port = value
                    .trim()
                    .parse()
                    .context("server-port in server.properties is not a valid integer")?
            }
            _ => {}
        }
    }
    validate_port(port)?;
    validate_bind(&bind_address)?;
    Ok(NetworkConfig { bind_address, port })
}

pub fn set_port(instance_dir: &Path, port: u16) -> Result<()> {
    validate_port(port)?;
    update_property(instance_dir, "server-port", &port.to_string())
}

pub fn set_bind(instance_dir: &Path, address: &str) -> Result<()> {
    validate_bind(address)?;
    update_property(instance_dir, "server-ip", address)
}

fn validate_port(port: u16) -> Result<()> {
    if port == 0 {
        bail!("port must be between 1 and 65535");
    }
    Ok(())
}

fn validate_bind(address: &str) -> Result<()> {
    if !address.is_empty() {
        address.parse::<IpAddr>().context(
            "bind address must be a valid IPv4/IPv6 address, or empty for Paper's default",
        )?;
    }
    Ok(())
}

fn update_property(instance_dir: &Path, key: &str, value: &str) -> Result<()> {
    let path = instance_dir.join("server.properties");
    let contents = if path.exists() {
        fs::read_to_string(&path).with_context(|| format!("failed to read {}", path.display()))?
    } else {
        String::new()
    };
    let mut output = String::new();
    let mut found = false;
    for line in contents.lines() {
        if line
            .split_once('=')
            .is_some_and(|(existing, _)| existing.trim() == key)
        {
            if !found {
                output.push_str(&format!("{key}={value}\n"));
                found = true;
            }
        } else {
            output.push_str(line);
            output.push('\n');
        }
    }
    if !found {
        output.push_str(&format!("{key}={value}\n"));
    }
    let temp = path.with_extension("properties.orion-tmp");
    fs::write(&temp, output).with_context(|| format!("failed to write {}", temp.display()))?;
    fs::rename(&temp, &path).with_context(|| format!("failed to replace {}", path.display()))?;
    Ok(())
}

pub fn check_port(config: &NetworkConfig) -> Result<bool> {
    let ip = if config.bind_address.is_empty() {
        IpAddr::V4(Ipv4Addr::UNSPECIFIED)
    } else {
        config.bind_address.parse()?
    };
    let address = SocketAddr::new(ip, config.port);
    match TcpListener::bind(address) {
        Ok(listener) => {
            drop(listener);
            Ok(true)
        }
        Err(error) if error.kind() == std::io::ErrorKind::AddrInUse => Ok(false),
        Err(error) if error.kind() == std::io::ErrorKind::PermissionDenied => bail!(
            "permission denied while checking port {}: {error}",
            config.port
        ),
        Err(error) => bail!("could not check {}: {error}", address),
    }
}

pub fn lan_address() -> Option<Ipv4Addr> {
    let socket = UdpSocket::bind("0.0.0.0:0").ok()?;
    socket.connect("1.1.1.1:80").ok()?;
    match socket.local_addr().ok()?.ip() {
        IpAddr::V4(ip) if !ip.is_unspecified() && !ip.is_loopback() => Some(ip),
        _ => None,
    }
}

pub fn print_show(instance: &str, config: &NetworkConfig) {
    println!("Server: {instance}");
    println!(
        "Bind address: {}",
        if config.bind_address.is_empty() {
            "(Paper default / all interfaces)"
        } else {
            &config.bind_address
        }
    );
    println!("Port: {}", config.port);
    println!("Protocol: TCP");
}

pub fn print_lan(instance: &str, config: &NetworkConfig) {
    println!("LAN connection information for '{instance}':");
    match lan_address() {
        Some(ip) => println!("  Address: {ip}:{}", config.port),
        None => println!("  Could not determine an active LAN IPv4 address."),
    }
    println!("  Share this address only with players on your trusted local network.");
}

pub fn print_diagnose(instance: &str, config: &NetworkConfig) -> Result<()> {
    println!("Network diagnostics for '{instance}':");
    println!(
        "  Bind address: {}",
        if config.bind_address.is_empty() {
            "Paper default"
        } else {
            &config.bind_address
        }
    );
    println!("  TCP port: {}", config.port);
    match check_port(config)? {
        true => println!(
            "  Local port check: available (no process is currently listening on this address/port)"
        ),
        false => println!(
            "  Local port check: occupied (possibly this running Paper server or another process)"
        ),
    }
    if let Some(ip) = lan_address() {
        println!("  Detected LAN IPv4: {ip}");
    } else {
        println!("  Detected LAN IPv4: unavailable");
    }
    println!(
        "  Public reachability: not tested. Router NAT, CGNAT, and firewall rules cannot be confirmed by this local check."
    );
    println!("  Security: do not share your public IP with untrusted people.");
    Ok(())
}

pub fn print_guide(config: &NetworkConfig) {
    println!("Networking guide (manual setup; Orion will not change router/firewall settings):");
    println!(
        "  1. Allow inbound TCP port {} in the host firewall, if needed.",
        config.port
    );
    println!(
        "  2. If hosting behind a router, forward TCP {} to this computer's LAN IPv4 address.",
        config.port
    );
    println!("  3. Keep the computer's LAN address stable (DHCP reservation is recommended).");
    println!(
        "  4. Check whether your ISP uses CGNAT; router forwarding may not work behind CGNAT."
    );
    println!(
        "  5. Test from a device outside your LAN. A local port check does not prove public reachability."
    );
    println!("  Never expose RCON or other management services to the public internet.");
}

#[cfg(test)]
mod tests {
    use super::*;
    use uuid::Uuid;
    fn dir() -> std::path::PathBuf {
        let p = std::env::temp_dir().join(format!("orion-network-{}", Uuid::new_v4()));
        fs::create_dir_all(&p).unwrap();
        p
    }

    #[test]
    fn reads_defaults_and_existing_values() {
        let p = dir();
        assert_eq!(
            read_config(&p).unwrap(),
            NetworkConfig {
                bind_address: String::new(),
                port: 25565
            }
        );
        fs::write(
            p.join("server.properties"),
            "motd=hello\nserver-port=25570\nserver-ip=127.0.0.1\n",
        )
        .unwrap();
        assert_eq!(
            read_config(&p).unwrap(),
            NetworkConfig {
                bind_address: "127.0.0.1".into(),
                port: 25570
            }
        );
        let _ = fs::remove_dir_all(p);
    }

    #[test]
    fn updates_properties_without_dropping_other_values() {
        let p = dir();
        fs::write(
            p.join("server.properties"),
            "motd=hello\nserver-port=25565\nview-distance=8\n",
        )
        .unwrap();
        set_port(&p, 25575).unwrap();
        set_bind(&p, "0.0.0.0").unwrap();
        let text = fs::read_to_string(p.join("server.properties")).unwrap();
        assert!(text.contains("motd=hello"));
        assert!(text.contains("view-distance=8"));
        assert!(text.contains("server-port=25575"));
        assert!(text.contains("server-ip=0.0.0.0"));
        let _ = fs::remove_dir_all(p);
    }

    #[test]
    fn rejects_invalid_bind_address() {
        assert!(validate_bind("not-an-ip").is_err());
    }
    #[test]
    fn rejects_zero_port() {
        assert!(validate_port(0).is_err());
    }
}
