use anyhow::{Context, Result};
use std::path::PathBuf;

pub struct ProjectPaths {
    pub root: PathBuf,
    pub rust_dir: PathBuf,
    pub godot_dir: PathBuf,
}

impl ProjectPaths {
    pub fn discover() -> Result<Self> {
        let manifest_dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
        let root = manifest_dir
            .parent()
            .context("xtask manifest directory has no parent")?
            .to_path_buf();
        let rust_dir = root.join("rust");
        let godot_dir = root.join("godot");
        if !rust_dir.join("Cargo.toml").is_file() {
            anyhow::bail!("required file not found: rust/Cargo.toml");
        }
        if !godot_dir.join("project.godot").is_file() {
            anyhow::bail!("required file not found: godot/project.godot");
        }
        if !godot_dir.join("addons").is_dir() {
            anyhow::bail!("required directory not found: godot/addons");
        }
        Ok(Self {
            root,
            rust_dir,
            godot_dir,
        })
    }
}
