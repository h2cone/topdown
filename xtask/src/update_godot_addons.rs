use crate::cli::{GodotAddonSelection, UpdateGodotAddonsArgs};
use crate::paths::ProjectPaths;
use anyhow::{Context, Result};
use serde_json::Value;
use std::{
    fs,
    io::{self, Read},
    path::{Path, PathBuf},
    process::Command as ProcessCommand,
};

#[derive(Clone, Copy, Debug)]
enum DownloadKind {
    /// Prefer the release's published .zip asset (cleaner layout, no zipball wrapper).
    ReleaseAssetZip,
    /// GitHub auto-generated zipball (always available, wrapped in `<repo>-<sha>/`).
    Zipball,
}

#[derive(Clone, Copy, Debug)]
struct AddonSpec {
    label: &'static str,
    repo: &'static str,
    /// Directory name inside the zip that holds the addon (the one with `plugin.cfg`).
    package_dir: &'static str,
    /// Path relative to `godot/` where the addon lives in this repo.
    target_dir: &'static str,
    download: DownloadKind,
}

const LDTK: AddonSpec = AddonSpec {
    label: "LDtk Importer",
    repo: "heygleeson/godot-ldtk-importer",
    package_dir: "ldtk-importer",
    target_dir: "addons/ldtk-importer",
    download: DownloadKind::ReleaseAssetZip,
};

const ASEPRITE: AddonSpec = AddonSpec {
    label: "Aseprite Wizard",
    repo: "viniciusgerevini/godot-aseprite-wizard",
    package_dir: "AsepriteWizard",
    target_dir: "addons/AsepriteWizard",
    download: DownloadKind::Zipball,
};

struct Release {
    tag: String,
    download_url: String,
}

pub fn execute(paths: &ProjectPaths, args: UpdateGodotAddonsArgs) -> Result<()> {
    let addons = selected_addons(args.addon);
    if args.ref_name.is_some() && addons.len() != 1 {
        anyhow::bail!("--ref can only be used with --addon ldtk or --addon aseprite");
    }

    for addon in addons {
        update_addon(paths, addon, args.ref_name.as_deref(), args.dry_run)?;
    }

    Ok(())
}

fn selected_addons(selection: GodotAddonSelection) -> Vec<AddonSpec> {
    match selection {
        GodotAddonSelection::All => vec![LDTK, ASEPRITE],
        GodotAddonSelection::Ldtk => vec![LDTK],
        GodotAddonSelection::Aseprite => vec![ASEPRITE],
    }
}

fn update_addon(
    paths: &ProjectPaths,
    addon: AddonSpec,
    requested_ref: Option<&str>,
    dry_run: bool,
) -> Result<()> {
    let target = paths.godot_dir.join(addon.target_dir);
    assert_inside(&target, &paths.root)?;

    let current_version = read_plugin_version(&target.join("plugin.cfg"))
        .unwrap_or_else(|_| "unknown".to_owned());

    let release = match requested_ref {
        Some(ref_name) => fetch_release_by_ref(addon, ref_name)?,
        None => fetch_latest_release(addon)?,
    };

    // Tag short-circuit: when the upstream tag maps to the installed version, skip the
    // download entirely. Only safe when the user didn't pin --ref (otherwise we want to
    // honor the pin even if it appears to match).
    if requested_ref.is_none() && release_tag_matches_version(&release.tag, &current_version) {
        println!(
            "{}: already at {} ({})",
            addon.label, current_version, release.tag
        );
        return Ok(());
    }

    if dry_run {
        println!(
            "{}: would update {} -> {}",
            addon.label, current_version, release.tag
        );
        return Ok(());
    }

    let bytes = download_bytes(
        &release.download_url,
        matches!(addon.download, DownloadKind::ReleaseAssetZip),
    )?;
    let temp = tempfile::tempdir().context("failed to create temp dir")?;
    extract_zip(&bytes, temp.path())?;

    let source = find_plugin_dir(temp.path(), addon.package_dir)
        .with_context(|| format!("{} package directory not found", addon.package_dir))?;
    let new_version = read_plugin_version(&source.join("plugin.cfg"))?;

    // Content-level diff catches re-packaged-same-tag releases and any local drift.
    if release_files_match(&source, &target)? {
        println!(
            "{}: already matches {} ({})",
            addon.label, new_version, release.tag
        );
        return Ok(());
    }

    let uid_files = collect_uid_files(&target)?;
    replace_dir(&source, &target)?;
    restore_uid_files(&target, uid_files)?;

    println!(
        "{}: updated {} -> {} ({})",
        addon.label, current_version, new_version, release.tag
    );
    Ok(())
}

/// Match upstream tag against plugin.cfg version with a small tolerance.
///
/// Many addon authors tag their releases like `v9.8.0-4` while `plugin.cfg` only
/// records `9.8.0`. Treat such tags as "same version" so we don't redownload on
/// every run.
fn release_tag_matches_version(tag: &str, version: &str) -> bool {
    let tag = tag.trim_start_matches('v');
    tag == version
        || tag
            .strip_prefix(version)
            .is_some_and(|rest| matches!(rest.as_bytes().first(), Some(b'-' | b'+' | b'_')))
}

fn fetch_latest_release(addon: AddonSpec) -> Result<Release> {
    let url = format!(
        "https://api.github.com/repos/{}/releases/latest",
        addon.repo
    );
    let json: Value = ureq::get(&url)
        .set("User-Agent", "topdown-xtask")
        .call()
        .with_context(|| format!("GitHub API request failed: {url}"))?
        .into_json()
        .context("failed to parse GitHub release response")?;
    parse_release(addon, &json)
}

fn fetch_release_by_ref(addon: AddonSpec, ref_name: &str) -> Result<Release> {
    // Resolve as a release tag first so we can prefer the published asset zip.
    // Fall back to a raw zipball at the requested ref (which may be a branch).
    let release_url = format!(
        "https://api.github.com/repos/{}/releases/tags/{ref_name}",
        addon.repo
    );
    match ureq::get(&release_url)
        .set("User-Agent", "topdown-xtask")
        .call()
    {
        Ok(resp) => {
            let json: Value = resp
                .into_json()
                .context("failed to parse GitHub release response")?;
            parse_release(addon, &json)
        }
        Err(_) => Ok(Release {
            tag: ref_name.to_owned(),
            download_url: format!(
                "https://api.github.com/repos/{}/zipball/{ref_name}",
                addon.repo
            ),
        }),
    }
}

fn parse_release(addon: AddonSpec, json: &Value) -> Result<Release> {
    let tag = json["tag_name"]
        .as_str()
        .context("GitHub release response missing tag_name")?
        .to_owned();
    let zipball = json["zipball_url"]
        .as_str()
        .context("GitHub release response missing zipball_url")?;
    let download_url = match addon.download {
        DownloadKind::Zipball => zipball,
        DownloadKind::ReleaseAssetZip => json["assets"]
            .as_array()
            .and_then(|assets| {
                assets.iter().find_map(|asset| {
                    let name = asset["name"].as_str()?;
                    let url = asset["browser_download_url"].as_str()?;
                    name.ends_with(".zip").then_some(url)
                })
            })
            .unwrap_or(zipball),
    }
    .to_owned();
    Ok(Release { tag, download_url })
}

fn download_bytes(url: &str, accept_octet_stream: bool) -> Result<Vec<u8>> {
    match download_bytes_ureq(url, accept_octet_stream) {
        Ok(bytes) => Ok(bytes),
        Err(first_error) => download_bytes_curl(url, accept_octet_stream)
            .with_context(|| format!("ureq failed ({first_error:#}); curl fallback failed")),
    }
}

fn download_bytes_ureq(url: &str, accept_octet_stream: bool) -> Result<Vec<u8>> {
    let mut bytes = Vec::new();
    let mut request = ureq::get(url).set("User-Agent", "topdown-xtask");
    if accept_octet_stream {
        request = request.set("Accept", "application/octet-stream");
    }
    request
        .call()
        .with_context(|| format!("download failed: {url}"))?
        .into_reader()
        .read_to_end(&mut bytes)
        .with_context(|| format!("failed to read download: {url}"))?;
    Ok(bytes)
}

fn download_bytes_curl(url: &str, accept_octet_stream: bool) -> Result<Vec<u8>> {
    let file = tempfile::NamedTempFile::new().context("failed to create temp download file")?;
    let mut command = ProcessCommand::new("curl");
    command.args([
        "-L",
        "--fail",
        "--silent",
        "--show-error",
        "-A",
        "topdown-xtask",
    ]);
    if accept_octet_stream {
        command.args(["-H", "Accept: application/octet-stream"]);
    }
    let status = command
        .arg("-o")
        .arg(file.path())
        .arg(url)
        .status()
        .context("failed to start curl")?;
    if !status.success() {
        anyhow::bail!("curl exited with {status}");
    }
    fs::read(file.path()).context("failed to read curl download")
}

fn extract_zip(bytes: &[u8], dest: &Path) -> Result<()> {
    let reader = std::io::Cursor::new(bytes);
    let mut archive = zip::ZipArchive::new(reader).context("failed to open zip archive")?;
    for index in 0..archive.len() {
        let mut file = archive.by_index(index)?;
        let enclosed = file
            .enclosed_name()
            .context("zip archive contains an unsafe path")?
            .to_owned();
        let out = dest.join(enclosed);
        if file.is_dir() {
            fs::create_dir_all(&out)?;
            continue;
        }
        if let Some(parent) = out.parent() {
            fs::create_dir_all(parent)?;
        }
        let mut output = fs::File::create(&out)?;
        io::copy(&mut file, &mut output)?;
    }
    Ok(())
}

fn find_plugin_dir(root: &Path, name: &str) -> Result<PathBuf> {
    let mut stack = vec![root.to_path_buf()];
    while let Some(dir) = stack.pop() {
        if dir.file_name().and_then(|part| part.to_str()) == Some(name)
            && dir.join("plugin.cfg").is_file()
        {
            return Ok(dir);
        }
        for entry in fs::read_dir(&dir)? {
            let entry = entry?;
            if entry.file_type()?.is_dir() {
                stack.push(entry.path());
            }
        }
    }
    anyhow::bail!("plugin directory not found: {name}")
}

fn read_plugin_version(path: &Path) -> Result<String> {
    let text =
        fs::read_to_string(path).with_context(|| format!("failed to read {}", path.display()))?;
    let version = text
        .lines()
        .find_map(|line| line.trim().strip_prefix("version=\""))
        .and_then(|rest| rest.strip_suffix('"'))
        .context("plugin.cfg missing version")?;
    Ok(version.to_owned())
}

fn release_files_match(source: &Path, target: &Path) -> Result<bool> {
    if !target.is_dir() {
        return Ok(false);
    }
    let files = list_files(source)?;
    for rel in files {
        let left = fs::read(source.join(&rel))?;
        let right = match fs::read(target.join(&rel)) {
            Ok(bytes) => bytes,
            Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(false),
            Err(error) => return Err(error.into()),
        };
        if left != right {
            return Ok(false);
        }
    }
    Ok(true)
}

/// Snapshot `.uid` files before replacing the addon directory.
///
/// Godot 4.x records `uid://...` identifiers in sibling `.uid` files. Most upstream
/// addons don't ship `.uid` in their releases, so a blind copy would let Godot
/// regenerate fresh UIDs and break every scene/resource referencing those scripts.
fn collect_uid_files(target: &Path) -> Result<Vec<(PathBuf, Vec<u8>)>> {
    if !target.is_dir() {
        return Ok(Vec::new());
    }
    let mut files = Vec::new();
    for rel in list_files(target)? {
        if rel.extension().and_then(|ext| ext.to_str()) == Some("uid") {
            files.push((rel.clone(), fs::read(target.join(rel))?));
        }
    }
    Ok(files)
}

fn restore_uid_files(target: &Path, files: Vec<(PathBuf, Vec<u8>)>) -> Result<()> {
    for (rel, bytes) in files {
        let uid_path = target.join(&rel);
        if uid_path.exists() {
            continue;
        }
        let Some(stem) = uid_path.file_stem() else {
            continue;
        };
        // Only restore the .uid if its companion script/resource survived the upgrade.
        if !uid_path.with_file_name(stem).exists() {
            continue;
        }
        if let Some(parent) = uid_path.parent() {
            fs::create_dir_all(parent)?;
        }
        fs::write(uid_path, bytes)?;
    }
    Ok(())
}

/// Atomic-ish directory replacement: stage the new tree to a sibling temp dir,
/// then remove the old and rename. A failure during copy leaves the old tree intact.
fn replace_dir(source: &Path, target: &Path) -> Result<()> {
    let parent = target
        .parent()
        .with_context(|| format!("{} has no parent", target.display()))?;
    fs::create_dir_all(parent).with_context(|| format!("failed to create {}", parent.display()))?;
    let file_name = target
        .file_name()
        .context("target directory has no file name")?
        .to_string_lossy();
    let temp_target = parent.join(format!(".{file_name}.upgrade-tmp"));
    if temp_target.exists() {
        fs::remove_dir_all(&temp_target)
            .with_context(|| format!("failed to remove {}", temp_target.display()))?;
    }
    copy_dir(source, &temp_target)?;
    if target.exists() {
        fs::remove_dir_all(target)
            .with_context(|| format!("failed to remove {}", target.display()))?;
    }
    fs::rename(&temp_target, target).with_context(|| {
        format!(
            "failed to move {} to {}",
            temp_target.display(),
            target.display()
        )
    })?;
    Ok(())
}

fn copy_dir(source: &Path, target: &Path) -> Result<()> {
    fs::create_dir_all(target)?;
    for entry in fs::read_dir(source)? {
        let entry = entry?;
        let source_path = entry.path();
        let target_path = target.join(entry.file_name());
        if entry.file_type()?.is_dir() {
            copy_dir(&source_path, &target_path)?;
        } else {
            fs::copy(&source_path, &target_path)?;
        }
    }
    Ok(())
}

fn list_files(root: &Path) -> Result<Vec<PathBuf>> {
    let mut files = Vec::new();
    list_files_into(root, root, &mut files)?;
    Ok(files)
}

fn list_files_into(root: &Path, dir: &Path, files: &mut Vec<PathBuf>) -> Result<()> {
    for entry in fs::read_dir(dir)? {
        let entry = entry?;
        let path = entry.path();
        if entry.file_type()?.is_dir() {
            list_files_into(root, &path, files)?;
        } else {
            files.push(path.strip_prefix(root)?.to_path_buf());
        }
    }
    Ok(())
}

/// Reject writes that escape the repo root — last-line defense against a malformed spec.
fn assert_inside(path: &Path, root: &Path) -> Result<()> {
    let path = path.canonicalize().unwrap_or_else(|_| path.to_path_buf());
    let root = root.canonicalize()?;
    if path.starts_with(&root) {
        Ok(())
    } else {
        anyhow::bail!("refusing to edit outside repo: {}", path.display())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::TempDir;

    #[test]
    fn release_tags_match_plugin_versions() {
        assert!(release_tag_matches_version("2.0.1", "2.0.1"));
        assert!(release_tag_matches_version("v2.0.1", "2.0.1"));
        assert!(release_tag_matches_version("v9.8.0-4", "9.8.0"));
        assert!(!release_tag_matches_version("2.0.1", "2.0"));
        assert!(!release_tag_matches_version("2.10.0", "2.1"));
    }

    #[test]
    fn selected_single_addon_is_exact() {
        let addons = selected_addons(GodotAddonSelection::Aseprite);
        assert_eq!(addons.len(), 1);
        assert_eq!(addons[0].target_dir, "addons/AsepriteWizard");
    }

    #[test]
    fn reads_plugin_version() {
        let temp = TempDir::new().unwrap();
        let cfg = temp.path().join("plugin.cfg");
        fs::write(&cfg, "[plugin]\nversion=\"2.0.1\"\n").unwrap();
        assert_eq!(read_plugin_version(&cfg).unwrap(), "2.0.1");
    }

    #[test]
    fn replace_dir_copies_nested_files_and_removes_old_files() {
        let temp = TempDir::new().unwrap();
        let source = temp.path().join("source");
        let target = temp.path().join("target");
        fs::create_dir_all(source.join("nested")).unwrap();
        fs::create_dir_all(&target).unwrap();
        fs::write(source.join("plugin.cfg"), "[plugin]\nversion=\"1\"\n").unwrap();
        fs::write(source.join("nested/file.gd"), "new").unwrap();
        fs::write(target.join("old.gd"), "old").unwrap();

        replace_dir(&source, &target).unwrap();

        assert_eq!(
            fs::read_to_string(target.join("nested/file.gd")).unwrap(),
            "new"
        );
        assert!(!target.join("old.gd").exists());
        assert_eq!(
            read_plugin_version(&target.join("plugin.cfg")).unwrap(),
            "1"
        );
    }

    #[test]
    fn restore_uid_files_preserves_uid_when_script_exists() {
        let temp = TempDir::new().unwrap();
        let target = temp.path();
        fs::write(target.join("script.gd"), "extends Node").unwrap();
        let files = vec![(PathBuf::from("script.gd.uid"), b"uid://abc".to_vec())];
        restore_uid_files(target, files).unwrap();
        assert_eq!(
            fs::read(target.join("script.gd.uid")).unwrap(),
            b"uid://abc"
        );
    }

    #[test]
    fn restore_uid_files_skips_uid_when_script_missing() {
        let temp = TempDir::new().unwrap();
        let target = temp.path();
        let files = vec![(PathBuf::from("gone.gd.uid"), b"uid://abc".to_vec())];
        restore_uid_files(target, files).unwrap();
        assert!(!target.join("gone.gd.uid").exists());
    }
}
