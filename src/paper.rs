use anyhow::{Context, Result, bail};
use reqwest::blocking::Client;
use serde_json::Value;
use sha2::{Digest, Sha256};
use std::{
    fs,
    io::{Read, Write},
    path::{Path, PathBuf},
    time::Duration,
};

const API_BASE: &str = "https://fill.papermc.io/v3";
const USER_AGENT: &str = "Orion-Server/0.1.0-beta.1";

#[derive(Debug, Clone)]
pub struct PaperBuild {
    pub id: u32,
    pub channel: String,
    pub name: String,
    pub url: String,
    pub sha256: String,
    pub size: Option<u64>,
}

pub struct PaperClient {
    http: Client,
}

impl PaperClient {
    pub fn new() -> Result<Self> {
        let http = Client::builder()
            .user_agent(USER_AGENT)
            .timeout(Duration::from_secs(180))
            .connect_timeout(Duration::from_secs(20))
            .build()
            .context("failed to configure PaperMC HTTP client")?;
        Ok(Self { http })
    }

    fn get_json(&self, url: &str) -> Result<Value> {
        let response = self
            .http
            .get(url)
            .send()
            .with_context(|| format!("request failed: {url}"))?;
        let status = response.status();
        let body: Value = response
            .error_for_status()
            .with_context(|| format!("PaperMC returned HTTP {status} for {url}"))?
            .json()
            .context("PaperMC returned invalid JSON")?;
        if body.get("ok").and_then(Value::as_bool) == Some(false) {
            bail!(
                "PaperMC API error: {}",
                body.get("message")
                    .and_then(Value::as_str)
                    .unwrap_or("unknown error")
            );
        }
        Ok(body)
    }

    pub fn versions(&self) -> Result<Vec<String>> {
        let body = self.get_json(&format!("{API_BASE}/projects/paper"))?;
        let groups = body
            .get("versions")
            .and_then(Value::as_object)
            .context("PaperMC response did not contain a versions map")?;
        let mut versions: Vec<String> = groups
            .values()
            .filter_map(Value::as_array)
            .flat_map(|items| items.iter().filter_map(Value::as_str).map(str::to_owned))
            .collect();
        versions.sort_by(|a, b| version_cmp(b, a));
        versions.dedup();
        Ok(versions)
    }

    pub fn builds(&self, version: &str) -> Result<Vec<PaperBuild>> {
        validate_version(version)?;
        let body = self.get_json(&format!(
            "{API_BASE}/projects/paper/versions/{version}/builds"
        ))?;
        let list = body
            .as_array()
            .context("PaperMC builds response was not an array")?;
        let mut builds = Vec::new();
        for item in list {
            let channel = item
                .get("channel")
                .and_then(Value::as_str)
                .unwrap_or("UNKNOWN")
                .to_owned();
            let download = item.get("downloads").and_then(|v| v.get("server:default"));
            let Some(download) = download else { continue };
            let (Some(name), Some(url), Some(hash)) = (
                download.get("name").and_then(Value::as_str),
                download.get("url").and_then(Value::as_str),
                download
                    .get("checksums")
                    .and_then(|v| v.get("sha256"))
                    .and_then(Value::as_str),
            ) else {
                continue;
            };
            let id = item
                .get("id")
                .and_then(Value::as_u64)
                .context("Paper build has no numeric id")? as u32;
            builds.push(PaperBuild {
                id,
                channel,
                name: name.to_owned(),
                url: url.to_owned(),
                sha256: hash.to_ascii_lowercase(),
                size: download.get("size").and_then(Value::as_u64),
            });
        }
        builds.sort_by_key(|b| std::cmp::Reverse(b.id));
        Ok(builds)
    }

    pub fn download_verified(&self, build: &PaperBuild, destination: &Path) -> Result<()> {
        if !build.url.starts_with("https://fill-data.papermc.io/") {
            bail!("PaperMC returned an unexpected download host");
        }
        if build.sha256.len() != 64 || !build.sha256.bytes().all(|b| b.is_ascii_hexdigit()) {
            bail!("PaperMC returned an invalid SHA-256 checksum");
        }
        let parent = destination
            .parent()
            .context("download destination has no parent")?;
        fs::create_dir_all(parent)?;
        let temp = destination.with_extension(format!("jar.part-{}", std::process::id()));
        let result = (|| -> Result<()> {
            let mut response = self
                .http
                .get(&build.url)
                .send()
                .context("Paper JAR download request failed")?
                .error_for_status()
                .context("Paper JAR download returned an HTTP error")?;
            let mut file = fs::File::create(&temp)
                .with_context(|| format!("cannot create {}", temp.display()))?;
            let mut hasher = Sha256::new();
            let mut buffer = [0u8; 64 * 1024];
            let mut total = 0u64;
            loop {
                let count = response
                    .read(&mut buffer)
                    .context("failed while downloading Paper JAR")?;
                if count == 0 {
                    break;
                }
                total += count as u64;
                hasher.update(&buffer[..count]);
                file.write_all(&buffer[..count])
                    .context("failed to write downloaded Paper JAR")?;
            }
            file.sync_all()
                .context("failed to flush downloaded Paper JAR")?;
            if let Some(expected) = build.size
                && total != expected
            {
                bail!("download size mismatch: expected {expected} bytes, received {total}");
            }
            let actual = format!("{:x}", hasher.finalize());
            if actual != build.sha256 {
                bail!(
                    "SHA-256 verification failed: expected {}, received {actual}",
                    build.sha256
                );
            }
            fs::rename(&temp, destination).with_context(|| {
                format!("cannot move verified JAR to {}", destination.display())
            })?;
            Ok(())
        })();
        if result.is_err() {
            let _ = fs::remove_file(&temp);
        }
        result
    }
}

pub fn cache_path(data_dir: &Path, version: &str, build: u32) -> PathBuf {
    data_dir
        .join("paper-cache")
        .join(version)
        .join(format!("paper-{version}-{build}.jar"))
}

pub fn validate_version(version: &str) -> Result<()> {
    let parts: Vec<_> = version.split('.').collect();
    if parts.len() < 2
        || parts.len() > 3
        || parts
            .iter()
            .any(|p| p.is_empty() || !p.bytes().all(|b| b.is_ascii_digit()))
    {
        bail!("invalid Minecraft version '{version}'");
    }
    Ok(())
}

fn version_cmp(a: &str, b: &str) -> std::cmp::Ordering {
    let parse = |v: &str| {
        v.split('.')
            .map(|p| p.parse::<u32>().unwrap_or(0))
            .collect::<Vec<_>>()
    };
    parse(a).cmp(&parse(b))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn accepts_normal_minecraft_versions() {
        assert!(validate_version("1.21.4").is_ok());
        assert!(validate_version("1.21").is_ok());
        assert!(validate_version("26.1.2").is_ok());
    }

    #[test]
    fn rejects_path_like_versions() {
        assert!(validate_version("../1.21.4").is_err());
        assert!(validate_version("1.21/../../x").is_err());
        assert!(validate_version("latest").is_err());
    }

    #[test]
    fn sorts_numeric_version_components() {
        assert_eq!(
            version_cmp("1.21.10", "1.21.9"),
            std::cmp::Ordering::Greater
        );
        assert_eq!(version_cmp("1.22", "1.21.11"), std::cmp::Ordering::Greater);
    }

    #[test]
    fn cache_path_is_version_and_build_specific() {
        let path = cache_path(Path::new("/tmp/orion"), "1.21.4", 123);
        assert!(path.ends_with("paper-cache/1.21.4/paper-1.21.4-123.jar"));
    }
}
