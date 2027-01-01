use anyhow::{Context, Result, bail};
use directories::BaseDirs;
use serde::{Deserialize, Serialize};
use std::{
    fs,
    path::{Path, PathBuf},
};
use uuid::Uuid;

const DEFAULT_CONFIG: &str = include_str!("../../config/default.toml");
const METADATA_SCHEMA_VERSION: u32 = 1;

#[derive(Debug, Clone)]
pub struct OrionPaths {
    pub data_dir: PathBuf,
    pub config_file: PathBuf,
    pub instances_dir: PathBuf,
    pub profiles_dir: PathBuf,
    pub java_dir: PathBuf,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct ServerProfile {
    pub schema_version: u32,
    pub id: Uuid,
    pub name: String,
    pub created_at_unix: u64,
    pub java_major: u16,
    pub min_memory: String,
    pub max_memory: String,
    pub paper_version: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct InstanceMetadata {
    pub schema_version: u32,
    pub id: Uuid,
    pub name: String,
    pub created_at_unix: u64,
    pub profile_name: String,
    pub java_major: u16,
    pub min_memory: String,
    pub max_memory: String,
    pub paper_version: String,
    #[serde(default)]
    pub paper_build: Option<u32>,
    #[serde(default)]
    pub paper_sha256: Option<String>,
}

pub fn initialize() -> Result<OrionPaths> {
    let base_dirs = BaseDirs::new().context("could not determine the user's home directories")?;
    let data_dir = base_dirs.data_dir().join("orion-server");
    let config_dir = base_dirs.config_dir().join("orion-server");
    let config_file = config_dir.join("config.toml");
    let instances_dir = data_dir.join("instances");
    let profiles_dir = data_dir.join("profiles");
    let java_dir = data_dir.join("java");

    for directory in [
        data_dir.clone(),
        config_dir,
        instances_dir.clone(),
        profiles_dir.clone(),
        java_dir.clone(),
        data_dir.join("logs"),
    ] {
        fs::create_dir_all(&directory)
            .with_context(|| format!("failed to create {}", directory.display()))?;
    }

    if config_file.exists() {
        let contents = fs::read_to_string(&config_file)
            .with_context(|| format!("failed to read {}", config_file.display()))?;
        toml::from_str::<toml::Value>(&contents)
            .with_context(|| format!("{} contains invalid TOML", config_file.display()))?;
    } else {
        fs::write(&config_file, DEFAULT_CONFIG)
            .with_context(|| format!("failed to write {}", config_file.display()))?;
    }

    Ok(OrionPaths {
        data_dir,
        config_file,
        instances_dir,
        profiles_dir,
        java_dir,
    })
}

pub fn create_profile(paths: &OrionPaths, profile: ServerProfile) -> Result<()> {
    validate_name(&profile.name)?;
    validate_profile(&profile)?;
    let path = profile_path(paths, &profile.name);
    if path.exists() {
        bail!("profile '{}' already exists", profile.name);
    }
    write_json_atomically(&path, &profile)?;
    Ok(())
}

pub fn load_profile(paths: &OrionPaths, name: &str) -> Result<ServerProfile> {
    validate_name(name)?;
    let path = profile_path(paths, name);
    let profile: ServerProfile = read_json(&path)?;
    validate_profile(&profile)?;
    if profile.name != name {
        bail!("profile metadata name does not match its directory name");
    }
    Ok(profile)
}

pub fn list_profiles(paths: &OrionPaths) -> Result<Vec<ServerProfile>> {
    let mut profiles = Vec::new();
    for entry in fs::read_dir(&paths.profiles_dir)
        .with_context(|| format!("failed to read {}", paths.profiles_dir.display()))?
    {
        let entry = entry?;
        if entry.file_type()?.is_file() && entry.path().extension().is_some_and(|ext| ext == "json")
        {
            let profile: ServerProfile = read_json(&entry.path())?;
            validate_profile(&profile)?;
            profiles.push(profile);
        }
    }
    profiles.sort_by(|a, b| a.name.cmp(&b.name));
    Ok(profiles)
}

pub fn create_instance(
    paths: &OrionPaths,
    name: &str,
    profile: &ServerProfile,
) -> Result<InstanceMetadata> {
    validate_name(name)?;
    validate_profile(profile)?;
    let instance_dir = paths.instances_dir.join(name);
    if instance_dir.exists() {
        bail!("server instance '{}' already exists", name);
    }

    let metadata = InstanceMetadata {
        schema_version: METADATA_SCHEMA_VERSION,
        id: Uuid::new_v4(),
        name: name.to_owned(),
        created_at_unix: now_unix(),
        profile_name: profile.name.clone(),
        java_major: profile.java_major,
        min_memory: profile.min_memory.clone(),
        max_memory: profile.max_memory.clone(),
        paper_version: profile.paper_version.clone(),
        paper_build: None,
        paper_sha256: None,
    };

    fs::create_dir(&instance_dir)
        .with_context(|| format!("failed to create {}", instance_dir.display()))?;
    for child in ["logs", "plugins", "world"] {
        if let Err(error) = fs::create_dir(instance_dir.join(child)) {
            let _ = fs::remove_dir_all(&instance_dir);
            return Err(error)
                .with_context(|| format!("failed to create instance directory '{child}'"));
        }
    }

    let metadata_path = instance_dir.join("instance.json");
    if let Err(error) = write_json_atomically(&metadata_path, &metadata) {
        let _ = fs::remove_dir_all(&instance_dir);
        return Err(error).context("failed to write instance metadata");
    }

    Ok(metadata)
}

pub fn load_instance(paths: &OrionPaths, name: &str) -> Result<InstanceMetadata> {
    validate_name(name)?;
    let path = paths.instances_dir.join(name).join("instance.json");
    let metadata: InstanceMetadata = read_json(&path)?;
    validate_instance(&metadata)?;
    if metadata.name != name {
        bail!("instance metadata name does not match its directory name");
    }
    Ok(metadata)
}

pub fn list_instances(paths: &OrionPaths) -> Result<Vec<InstanceMetadata>> {
    let mut instances = Vec::new();
    for entry in fs::read_dir(&paths.instances_dir)
        .with_context(|| format!("failed to read {}", paths.instances_dir.display()))?
    {
        let entry = entry?;
        if entry.file_type()?.is_dir() {
            let metadata_path = entry.path().join("instance.json");
            if metadata_path.is_file() {
                let metadata: InstanceMetadata = read_json(&metadata_path)?;
                validate_instance(&metadata)?;
                instances.push(metadata);
            }
        }
    }
    instances.sort_by(|a, b| a.name.cmp(&b.name));
    Ok(instances)
}

pub fn record_paper_install(
    paths: &OrionPaths,
    instance_name: &str,
    build: u32,
    sha256: &str,
) -> Result<()> {
    let mut metadata = load_instance(paths, instance_name)?;
    metadata.paper_build = Some(build);
    metadata.paper_sha256 = Some(sha256.to_ascii_lowercase());
    let metadata_path = paths
        .instances_dir
        .join(instance_name)
        .join("instance.json");
    write_json_atomically(&metadata_path, &metadata)
}

pub fn set_instance_java(paths: &OrionPaths, instance_name: &str, major: u16) -> Result<()> {
    if !(8..=99).contains(&major) {
        bail!("Java major version must be between 8 and 99");
    }
    let mut metadata = load_instance(paths, instance_name)?;
    metadata.java_major = major;
    let metadata_path = paths
        .instances_dir
        .join(instance_name)
        .join("instance.json");
    write_json_atomically(&metadata_path, &metadata)
}

pub fn validate_name(name: &str) -> Result<()> {
    if name.is_empty() || name.len() > 48 {
        bail!("name must contain between 1 and 48 characters");
    }
    if !name
        .bytes()
        .all(|byte| byte.is_ascii_alphanumeric() || byte == b'-' || byte == b'_')
    {
        bail!("name may contain only ASCII letters, numbers, hyphens and underscores");
    }
    if name == "." || name == ".." {
        bail!("name cannot be a path component");
    }
    Ok(())
}

fn validate_profile(profile: &ServerProfile) -> Result<()> {
    if profile.schema_version != METADATA_SCHEMA_VERSION {
        bail!(
            "unsupported profile schema version: {}",
            profile.schema_version
        );
    }
    validate_name(&profile.name)?;
    if !(8..=99).contains(&profile.java_major) {
        bail!("Java major version must be between 8 and 99");
    }
    validate_memory(&profile.min_memory)?;
    validate_memory(&profile.max_memory)?;
    if memory_megabytes(&profile.min_memory)? > memory_megabytes(&profile.max_memory)? {
        bail!("minimum memory cannot be greater than maximum memory");
    }
    validate_paper_version(&profile.paper_version)?;
    Ok(())
}

fn validate_instance(instance: &InstanceMetadata) -> Result<()> {
    if instance.schema_version != METADATA_SCHEMA_VERSION {
        bail!(
            "unsupported instance schema version: {}",
            instance.schema_version
        );
    }
    validate_name(&instance.name)?;
    validate_name(&instance.profile_name)?;
    if !(8..=99).contains(&instance.java_major) {
        bail!("invalid Java major version in instance metadata");
    }
    validate_memory(&instance.min_memory)?;
    validate_memory(&instance.max_memory)?;
    if memory_megabytes(&instance.min_memory)? > memory_megabytes(&instance.max_memory)? {
        bail!("instance minimum memory cannot exceed maximum memory");
    }
    validate_paper_version(&instance.paper_version)?;
    if let Some(hash) = &instance.paper_sha256
        && (hash.len() != 64 || !hash.bytes().all(|b| b.is_ascii_hexdigit()))
    {
        bail!("invalid SHA-256 value in instance metadata");
    }
    Ok(())
}

fn validate_memory(value: &str) -> Result<()> {
    let number = value.strip_suffix('M').or_else(|| value.strip_suffix('G'));
    let Some(number) = number else {
        bail!("invalid memory value '{value}'; use a positive value such as 1024M or 2G");
    };
    if number.is_empty()
        || !number.bytes().all(|byte| byte.is_ascii_digit())
        || number.parse::<u64>().unwrap_or(0) == 0
    {
        bail!("invalid memory value '{value}'; use a positive whole number followed by M or G");
    }
    Ok(())
}

fn memory_megabytes(value: &str) -> Result<u64> {
    validate_memory(value)?;
    let amount = value[..value.len() - 1].parse::<u64>()?;
    Ok(if value.ends_with('G') {
        amount.saturating_mul(1024)
    } else {
        amount
    })
}

fn validate_paper_version(value: &str) -> Result<()> {
    let parts: Vec<&str> = value.split('.').collect();
    if parts.len() < 2
        || parts.len() > 3
        || parts
            .iter()
            .any(|part| part.is_empty() || !part.bytes().all(|b| b.is_ascii_digit()))
    {
        bail!("invalid Paper version '{value}'; expected a version such as 1.21.4");
    }
    Ok(())
}

fn profile_path(paths: &OrionPaths, name: &str) -> PathBuf {
    paths.profiles_dir.join(format!("{name}.json"))
}

fn read_json<T: for<'de> Deserialize<'de>>(path: &Path) -> Result<T> {
    let contents =
        fs::read_to_string(path).with_context(|| format!("failed to read {}", path.display()))?;
    serde_json::from_str(&contents).with_context(|| format!("invalid JSON in {}", path.display()))
}

fn write_json_atomically<T: Serialize>(path: &Path, value: &T) -> Result<()> {
    let parent = path.parent().context("JSON path has no parent directory")?;
    fs::create_dir_all(parent)?;
    let temp_path = path.with_extension(format!("json.tmp-{}", Uuid::new_v4()));
    let contents = serde_json::to_vec_pretty(value).context("failed to serialize JSON")?;
    fs::write(&temp_path, contents)
        .with_context(|| format!("failed to write temporary file {}", temp_path.display()))?;
    if let Err(error) = fs::rename(&temp_path, path) {
        let _ = fs::remove_file(&temp_path);
        return Err(error)
            .with_context(|| format!("failed to move metadata into {}", path.display()));
    }
    Ok(())
}

fn now_unix() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn test_paths() -> OrionPaths {
        let root = std::env::temp_dir().join(format!("orion-test-{}", Uuid::new_v4()));
        fs::create_dir_all(root.join("instances")).unwrap();
        fs::create_dir_all(root.join("profiles")).unwrap();
        OrionPaths {
            data_dir: root.clone(),
            config_file: root.join("config.toml"),
            instances_dir: root.join("instances"),
            profiles_dir: root.join("profiles"),
            java_dir: root.join("java"),
        }
    }

    fn sample_profile(name: &str) -> ServerProfile {
        ServerProfile {
            schema_version: METADATA_SCHEMA_VERSION,
            id: Uuid::new_v4(),
            name: name.to_owned(),
            created_at_unix: now_unix(),
            java_major: 21,
            min_memory: "1G".into(),
            max_memory: "2G".into(),
            paper_version: "1.21.4".into(),
        }
    }

    #[test]
    fn validates_safe_names() {
        assert!(validate_name("survival-01").is_ok());
        assert!(validate_name("../escape").is_err());
        assert!(validate_name("two words").is_err());
    }

    #[test]
    fn rejects_invalid_memory_and_ranges() {
        assert!(validate_memory("2G").is_ok());
        assert!(validate_memory("0G").is_err());
        let mut profile = sample_profile("test");
        profile.min_memory = "3G".into();
        profile.max_memory = "2G".into();
        assert!(validate_profile(&profile).is_err());
    }

    #[test]
    fn profile_and_instance_round_trip() {
        let paths = test_paths();
        let profile = sample_profile("survival");
        create_profile(&paths, profile.clone()).unwrap();
        assert_eq!(load_profile(&paths, "survival").unwrap(), profile);
        let instance = create_instance(&paths, "survival-01", &profile).unwrap();
        assert_eq!(load_instance(&paths, "survival-01").unwrap(), instance);
        assert_eq!(list_instances(&paths).unwrap().len(), 1);
        assert_eq!(list_profiles(&paths).unwrap().len(), 1);
        let _ = fs::remove_dir_all(paths.data_dir);
    }

    #[test]
    fn updates_instance_java_without_changing_other_metadata() {
        let paths = test_paths();
        let profile = sample_profile("survival");
        create_instance(&paths, "survival-01", &profile).unwrap();
        let before = load_instance(&paths, "survival-01").unwrap();
        set_instance_java(&paths, "survival-01", 17).unwrap();
        let after = load_instance(&paths, "survival-01").unwrap();
        assert_eq!(after.java_major, 17);
        assert_eq!(after.id, before.id);
        assert_eq!(after.paper_version, before.paper_version);
        assert!(set_instance_java(&paths, "survival-01", 7).is_err());
        let _ = fs::remove_dir_all(paths.data_dir);
    }

    #[test]
    fn refuses_duplicate_profiles_and_instances() {
        let paths = test_paths();
        let profile = sample_profile("survival");
        create_profile(&paths, profile.clone()).unwrap();
        assert!(create_profile(&paths, profile.clone()).is_err());
        create_instance(&paths, "survival-01", &profile).unwrap();
        assert!(create_instance(&paths, "survival-01", &profile).is_err());
        let _ = fs::remove_dir_all(paths.data_dir);
    }

    #[test]
    fn embedded_default_config_is_valid_toml() {
        assert!(toml::from_str::<toml::Value>(DEFAULT_CONFIG).is_ok());
    }
}
