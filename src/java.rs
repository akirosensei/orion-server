use anyhow::{Context, Result, bail};
use reqwest::blocking::Client;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use sha2::{Digest, Sha256};
use std::{
    env,
    fs::{self, File},
    io::{Read, Write},
    path::{Path, PathBuf},
    process::Command,
    time::Duration,
};

const API_BASE: &str = "https://api.adoptium.net/v3";
const USER_AGENT: &str = "Orion-Server/0.1.0-beta.1 (https://kuroi.dev/)";
const REGISTRY_FILE: &str = "java-registry.json";

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct JavaRuntime {
    pub distribution: String,
    pub package: String,
    pub major: u16,
    pub version: String,
    pub architecture: String,
    pub managed: bool,
    pub java_path: PathBuf,
}

#[derive(Debug, Default, Serialize, Deserialize)]
struct Registry {
    schema_version: u32,
    runtimes: Vec<JavaRuntime>,
}

#[derive(Debug, Clone)]
pub struct DetectedJava {
    pub major: u16,
    pub version: String,
    pub path: PathBuf,
}

pub fn detect_system() -> Result<Vec<DetectedJava>> {
    let mut candidates = Vec::new();
    if let Some(java_home) = env::var_os("JAVA_HOME") {
        candidates.push(PathBuf::from(java_home).join("bin").join("java"));
    }
    if let Some(path_value) = env::var_os("PATH") {
        for directory in env::split_paths(&path_value) {
            let candidate = directory.join("java");
            if candidate.is_file() {
                candidates.push(candidate);
            }
        }
    }
    candidates.sort();
    candidates.dedup();

    let mut found = Vec::new();
    for path in candidates {
        if let Ok(java) = inspect_java(&path)
            && !found
                .iter()
                .any(|existing: &DetectedJava| existing.path == java.path)
        {
            found.push(java);
        }
    }
    found.sort_by_key(|java| java.major);
    Ok(found)
}

fn inspect_java(path: &Path) -> Result<DetectedJava> {
    let output = Command::new(path)
        .arg("-version")
        .output()
        .with_context(|| format!("failed to execute {}", path.display()))?;
    if !output.status.success() {
        bail!("{} -version exited with {}", path.display(), output.status);
    }
    let text = format!(
        "{}\n{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    let version = text
        .lines()
        .find(|line| line.to_ascii_lowercase().contains("version"))
        .unwrap_or(text.trim())
        .trim()
        .to_owned();
    let major = parse_major_from_version(&version)?;
    let canonical = fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf());
    Ok(DetectedJava {
        major,
        version,
        path: canonical,
    })
}

pub fn list_managed(java_dir: &Path) -> Result<Vec<JavaRuntime>> {
    Ok(load_registry(java_dir)?.runtimes)
}

pub fn list_all(java_dir: &Path) -> Result<(Vec<JavaRuntime>, Vec<DetectedJava>)> {
    Ok((list_managed(java_dir)?, detect_system()?))
}

pub enum JavaSelection {
    Managed(JavaRuntime),
    System(DetectedJava),
}

/// Prefer an Orion-managed Temurin runtime, then fall back to compatible system Java.
pub fn resolve(java_dir: &Path, major: u16) -> Result<JavaSelection> {
    if let Some(runtime) = list_managed(java_dir)?
        .into_iter()
        .find(|runtime| runtime.major == major)
        && runtime.java_path.is_file()
        && let Ok(detected) = inspect_java(&runtime.java_path)
        && detected.major == major
    {
        return Ok(JavaSelection::Managed(runtime));
    }
    if let Some(system) = detect_system()?
        .into_iter()
        .find(|runtime| runtime.major == major)
    {
        return Ok(JavaSelection::System(system));
    }
    bail!(
        "Java {major} is unavailable: install the Temurin JRE with 'orion java install {major}' or install a compatible system Java"
    )
}

pub fn install(java_dir: &Path, major: u16) -> Result<JavaRuntime> {
    if !(8..=99).contains(&major) {
        bail!("Java major version must be between 8 and 99");
    }
    let architecture = host_architecture()?;
    let registry = load_registry(java_dir)?;
    if registry
        .runtimes
        .iter()
        .any(|runtime| runtime.major == major)
    {
        bail!("Orion-managed Java {major} is already installed");
    }
    let destination = java_dir.join(format!("temurin-{major}"));
    if destination.exists() {
        bail!(
            "Java destination already exists: {}; inspect or remove it before reinstalling",
            destination.display()
        );
    }

    let http = Client::builder()
        .user_agent(USER_AGENT)
        .timeout(Duration::from_secs(600))
        .connect_timeout(Duration::from_secs(30))
        .build()
        .context("failed to configure Adoptium HTTP client")?;
    let metadata_url = format!(
        "{API_BASE}/assets/feature_releases/{major}/ga?architecture={architecture}&heap_size=normal&image_type=jre&jvm_impl=hotspot&os=linux&page_size=1&project=jdk&sort_order=DESC&vendor=eclipse"
    );
    let assets: Value = http
        .get(&metadata_url)
        .send()
        .context("failed to request Temurin release metadata")?
        .error_for_status()
        .context("Adoptium returned an HTTP error")?
        .json()
        .context("Adoptium returned invalid release metadata")?;
    let asset = assets
        .as_array()
        .and_then(|items| items.first())
        .context(format!(
            "no Temurin JRE {major} release found for Linux {architecture}"
        ))?;
    let binary = asset
        .pointer("/binaries/0")
        .context("Temurin metadata has no JRE binary")?;
    let package = binary
        .get("package")
        .context("Temurin metadata has no package details")?;
    let url = package
        .get("link")
        .and_then(Value::as_str)
        .context("Temurin metadata has no download URL")?;
    let expected_hash = package
        .get("checksum")
        .and_then(Value::as_str)
        .context("Temurin metadata has no SHA-256 checksum")?
        .to_ascii_lowercase();
    let expected_size = package.get("size").and_then(Value::as_u64);
    if !url.starts_with("https://") {
        bail!("Adoptium returned a non-HTTPS download URL");
    }
    if expected_hash.len() != 64 || !expected_hash.bytes().all(|byte| byte.is_ascii_hexdigit()) {
        bail!("Adoptium returned an invalid SHA-256 checksum");
    }
    let version = asset
        .get("release_name")
        .and_then(Value::as_str)
        .map(str::to_owned)
        .unwrap_or_else(|| major.to_string());

    fs::create_dir_all(java_dir)
        .with_context(|| format!("failed to create {}", java_dir.display()))?;
    let archive_path = java_dir.join(format!(
        ".temurin-{major}-{}.tar.gz.part",
        std::process::id()
    ));
    let staging_dir = java_dir.join(format!(".temurin-{major}-staging-{}", std::process::id()));
    let result = (|| -> Result<JavaRuntime> {
        let mut response = http
            .get(url)
            .send()
            .context("Temurin JRE download failed")?
            .error_for_status()
            .context("Temurin JRE download returned an HTTP error")?;
        let mut archive_file =
            File::create(&archive_path).context("failed to create temporary Java archive")?;
        let mut hasher = Sha256::new();
        let mut buffer = [0u8; 64 * 1024];
        let mut total = 0u64;
        loop {
            let count = response
                .read(&mut buffer)
                .context("failed while downloading Temurin JRE")?;
            if count == 0 {
                break;
            }
            total += count as u64;
            hasher.update(&buffer[..count]);
            archive_file
                .write_all(&buffer[..count])
                .context("failed to write Temurin archive")?;
        }
        archive_file
            .sync_all()
            .context("failed to flush Temurin archive")?;
        if let Some(size) = expected_size
            && total != size
        {
            bail!("Temurin archive size mismatch: expected {size}, received {total}");
        }
        let actual_hash = format!("{:x}", hasher.finalize());
        if actual_hash != expected_hash {
            bail!(
                "Temurin SHA-256 verification failed: expected {expected_hash}, received {actual_hash}"
            );
        }

        fs::create_dir(&staging_dir)
            .context("failed to create Java extraction staging directory")?;
        // Validate archive member paths before extraction and avoid adding heavyweight Rust archive dependencies.
        let listing = Command::new("tar")
            .arg("-tzf")
            .arg(&archive_path)
            .output()
            .context("could not run 'tar'; install the standard tar utility and retry")?;
        if !listing.status.success() {
            bail!("tar could not read the verified Temurin archive");
        }
        let listing_text = String::from_utf8_lossy(&listing.stdout);
        for member in listing_text.lines() {
            let member_path = Path::new(member.trim_end_matches('/'));
            if member_path.is_absolute()
                || member_path.components().any(|component| {
                    matches!(
                        component,
                        std::path::Component::ParentDir
                            | std::path::Component::RootDir
                            | std::path::Component::Prefix(_)
                    )
                })
            {
                bail!("Temurin archive contains an unsafe path: {member}");
            }
        }
        // GNU tar also applies its own extraction path protections.
        let extraction = Command::new("tar")
            .arg("-xzf")
            .arg(&archive_path)
            .arg("-C")
            .arg(&staging_dir)
            .status()
            .context("could not run 'tar'; install the standard tar utility and retry")?;
        if !extraction.success() {
            bail!(
                "tar failed to extract the verified Temurin JRE archive (exit status: {extraction})"
            );
        }
        let java_binary = find_java_binary(&staging_dir)?;
        let extracted_root = java_binary
            .parent()
            .and_then(Path::parent)
            .context("could not determine extracted Java home")?
            .to_path_buf();
        let checked = inspect_java(&java_binary)
            .context("downloaded Temurin runtime failed its version check")?;
        if checked.major != major {
            bail!(
                "downloaded Java major {} does not match requested Java {major}",
                checked.major
            );
        }
        let relative = java_binary
            .strip_prefix(&extracted_root)
            .context("Java binary is outside extracted runtime")?;
        fs::rename(&extracted_root, &destination)
            .context("failed to move Java runtime into its final location")?;
        let final_java = destination.join(relative);
        let runtime = JavaRuntime {
            distribution: "temurin".into(),
            package: "jre".into(),
            major,
            version,
            architecture: architecture.clone(),
            managed: true,
            java_path: final_java,
        };
        let mut registry = load_registry(java_dir)?;
        registry.runtimes.push(runtime.clone());
        registry.runtimes.sort_by_key(|item| item.major);
        if let Err(error) = save_registry(java_dir, &registry) {
            let _ = fs::remove_dir_all(&destination);
            return Err(error).context("failed to register the installed Temurin runtime");
        }
        Ok(runtime)
    })();
    let _ = fs::remove_file(&archive_path);
    let _ = fs::remove_dir_all(&staging_dir);
    result
}

fn find_java_binary(root: &Path) -> Result<PathBuf> {
    for entry in fs::read_dir(root).context("failed to inspect extracted Temurin archive")? {
        let path = entry?.path();
        if path.is_dir() {
            let candidate = path.join("bin").join("java");
            if candidate.is_file() {
                return Ok(candidate);
            }
        }
    }
    bail!("Temurin archive did not contain the expected bin/java executable")
}

fn host_architecture() -> Result<String> {
    if env::consts::OS != "linux" {
        bail!("Temurin JRE installation currently supports Linux only");
    }
    match env::consts::ARCH {
        "x86_64" => Ok("x64".into()),
        "aarch64" => Ok("aarch64".into()),
        other => bail!(
            "unsupported Linux architecture '{other}'; supported architectures are x86_64 and aarch64"
        ),
    }
}

pub fn remove(java_dir: &Path, major: u16) -> Result<()> {
    let mut registry = load_registry(java_dir)?;
    let index = registry
        .runtimes
        .iter()
        .position(|runtime| runtime.major == major)
        .context(format!("Orion-managed Java {major} is not installed"))?;
    let runtime = registry.runtimes[index].clone();
    if !runtime.managed || runtime.distribution != "temurin" {
        bail!("refusing to remove a runtime not managed by Orion");
    }
    fs::remove_dir_all(java_dir.join(format!("temurin-{major}")))
        .with_context(|| format!("failed to remove Java runtime directory for Java {major}"))?;
    registry.runtimes.remove(index);
    save_registry(java_dir, &registry)
}

fn registry_path(java_dir: &Path) -> PathBuf {
    java_dir.join(REGISTRY_FILE)
}

fn load_registry(java_dir: &Path) -> Result<Registry> {
    let path = registry_path(java_dir);
    if !path.exists() {
        return Ok(Registry {
            schema_version: 1,
            runtimes: Vec::new(),
        });
    }
    let text =
        fs::read_to_string(&path).with_context(|| format!("failed to read {}", path.display()))?;
    let registry: Registry =
        serde_json::from_str(&text).context("Java registry contains invalid JSON")?;
    if registry.schema_version != 1 {
        bail!(
            "unsupported Java registry schema version {}",
            registry.schema_version
        );
    }
    Ok(registry)
}

fn save_registry(java_dir: &Path, registry: &Registry) -> Result<()> {
    fs::create_dir_all(java_dir)?;
    let path = registry_path(java_dir);
    let temp = java_dir.join(format!(".java-registry-{}.tmp", uuid::Uuid::new_v4()));
    let bytes = serde_json::to_vec_pretty(registry)?;
    fs::write(&temp, bytes).context("failed to write Java registry")?;
    fs::rename(&temp, &path).context("failed to replace Java registry")
}

fn parse_major_from_version(line: &str) -> Result<u16> {
    let quoted = line
        .split('"')
        .nth(1)
        .context("Java version string is missing quotes")?;
    let first = quoted.split('.').next().unwrap_or("");
    if first == "1" {
        Ok(quoted
            .split('.')
            .nth(1)
            .context("invalid legacy Java version")?
            .parse()?)
    } else {
        Ok(first.parse()?)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn parses_legacy_and_modern_java_versions() {
        let old = parse_major_from_version("java version \"1.8.0_402\"").unwrap();
        let new = parse_major_from_version("openjdk version \"21.0.2\"").unwrap();
        assert_eq!(old, 8);
        assert_eq!(new, 21);
    }
}
