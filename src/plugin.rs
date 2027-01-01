use anyhow::{Context, Result, bail};
use std::{
    fs::{self, File, OpenOptions},
    io,
    path::{Path, PathBuf},
};
use uuid::Uuid;

#[derive(Debug, Clone)]
pub struct PluginFile {
    pub filename: String,
    pub size: u64,
}

pub fn upload(instance_dir: &Path, sources: &[PathBuf], force: bool) -> Result<Vec<PluginFile>> {
    if sources.is_empty() {
        bail!("provide at least one local plugin JAR file");
    }
    let plugins_dir = instance_dir.join("plugins");
    if !plugins_dir.is_dir() {
        bail!("plugin directory does not exist: {}", plugins_dir.display());
    }

    // Preflight every source and destination before copying any file.
    let mut plan = Vec::new();
    let mut names = std::collections::HashSet::new();
    for source in sources {
        let filename = source
            .file_name()
            .and_then(|name| name.to_str())
            .context("plugin filename must be valid UTF-8")?;
        validate_jar_filename(filename)?;
        if !names.insert(filename.to_owned()) {
            bail!("the upload list contains duplicate filename '{filename}'");
        }
        let metadata = fs::metadata(source)
            .with_context(|| format!("cannot access plugin file {}", source.display()))?;
        if !metadata.is_file() {
            bail!("plugin source is not a regular file: {}", source.display());
        }
        if metadata.len() == 0 {
            bail!("plugin file is empty: {}", source.display());
        }
        let destination = plugins_dir.join(filename);
        if destination.exists() && !force {
            bail!(
                "plugin '{}' already exists; use --force to replace it",
                filename
            );
        }
        plan.push((source.clone(), filename.to_owned(), destination));
    }

    let mut uploaded = Vec::new();
    for (source, filename, destination) in plan {
        let temp = plugins_dir.join(format!(".orion-upload-{}.tmp", Uuid::new_v4()));
        let result = (|| -> Result<u64> {
            let mut input =
                File::open(&source).with_context(|| format!("cannot open {}", source.display()))?;
            let mut output = OpenOptions::new()
                .write(true)
                .create_new(true)
                .open(&temp)
                .with_context(|| {
                    format!("cannot create temporary plugin file {}", temp.display())
                })?;
            let copied =
                io::copy(&mut input, &mut output).context("failed while copying plugin JAR")?;
            output
                .sync_all()
                .context("failed to flush uploaded plugin JAR")?;
            if destination.exists() && !force {
                bail!(
                    "plugin '{}' appeared during upload; refusing to overwrite",
                    filename
                );
            }
            fs::rename(&temp, &destination)
                .with_context(|| format!("failed to install plugin {}", destination.display()))?;
            Ok(copied)
        })();
        if result.is_err() {
            let _ = fs::remove_file(&temp);
        }
        uploaded.push(PluginFile {
            filename,
            size: result?,
        });
    }
    Ok(uploaded)
}

pub fn list(instance_dir: &Path) -> Result<Vec<PluginFile>> {
    let plugins_dir = instance_dir.join("plugins");
    if !plugins_dir.is_dir() {
        bail!("plugin directory does not exist: {}", plugins_dir.display());
    }
    let mut plugins = Vec::new();
    for entry in fs::read_dir(&plugins_dir)
        .with_context(|| format!("failed to read {}", plugins_dir.display()))?
    {
        let entry = entry?;
        let file_type = entry.file_type()?;
        if file_type.is_file()
            && entry
                .path()
                .extension()
                .is_some_and(|ext| ext.to_string_lossy().eq_ignore_ascii_case("jar"))
        {
            let metadata = entry.metadata()?;
            plugins.push(PluginFile {
                filename: entry.file_name().to_string_lossy().into_owned(),
                size: metadata.len(),
            });
        }
    }
    plugins.sort_by(|a, b| a.filename.cmp(&b.filename));
    Ok(plugins)
}

pub fn remove(instance_dir: &Path, filename: &str) -> Result<()> {
    validate_jar_filename(filename)?;
    let path = instance_dir.join("plugins").join(filename);
    let metadata = fs::symlink_metadata(&path)
        .with_context(|| format!("plugin '{}' was not found", filename))?;
    if !metadata.file_type().is_file() {
        bail!("refusing to remove a non-regular plugin file");
    }
    fs::remove_file(&path).with_context(|| format!("failed to remove plugin '{}'", filename))
}

fn validate_jar_filename(filename: &str) -> Result<()> {
    if filename.is_empty()
        || filename == "."
        || filename == ".."
        || filename.contains('/')
        || filename.contains('\\')
    {
        bail!("invalid plugin filename");
    }
    if !Path::new(filename)
        .extension()
        .is_some_and(|ext| ext.to_string_lossy().eq_ignore_ascii_case("jar"))
    {
        bail!("plugin file '{}' must have a .jar extension", filename);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn rejects_non_jar_and_path_names() {
        assert!(validate_jar_filename("EssentialsX.jar").is_ok());
        assert!(validate_jar_filename("plugin.zip").is_err());
        assert!(validate_jar_filename("../escape.jar").is_err());
        assert!(validate_jar_filename("folder\\plugin.jar").is_err());
    }

    #[test]
    fn uploads_lists_and_removes_plugin() {
        let root = std::env::temp_dir().join(format!("orion-plugin-test-{}", Uuid::new_v4()));
        let instance = root.join("instances").join("test");
        let plugins = instance.join("plugins");
        fs::create_dir_all(&plugins).unwrap();
        let source = root.join("Example.jar");
        fs::write(&source, b"test-jar-content").unwrap();
        let uploaded = upload(&instance, &[source], false).unwrap();
        assert_eq!(uploaded.len(), 1);
        assert_eq!(list(&instance).unwrap()[0].filename, "Example.jar");
        remove(&instance, "Example.jar").unwrap();
        assert!(list(&instance).unwrap().is_empty());
        let _ = fs::remove_dir_all(root);
    }
}
