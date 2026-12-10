//! VibeWindow 自更新功能。
//!
//! 负责从发布源获取最新版本并执行本地替换安装。

use anyhow::{Context, Result, bail};
use std::env;
#[cfg(not(target_arch = "wasm32"))]
use std::fs;
#[cfg(not(target_arch = "wasm32"))]
use std::io::Write;
#[cfg(not(target_arch = "wasm32"))]
use std::path::{Path, PathBuf};
#[cfg(not(target_arch = "wasm32"))]
use std::time::Instant;

#[cfg(not(target_arch = "wasm32"))]
use super::binary::*;
use update_types::DEFAULT_RELEASE_API;
pub use update_types::{UpdateProgress, current_version};
const APP_UPDATE_API_ENV: &str = "VIBEWINDOW_APP_UPDATE_API";
#[cfg(not(target_arch = "wasm32"))]
pub const OFFICIAL_RELEASE_API: &str = DEFAULT_RELEASE_API;

#[derive(Debug, Clone)]
#[cfg_attr(target_arch = "wasm32", allow(dead_code))]
struct ReleaseManifest {
    version: String,
    assets: Vec<ReleaseAsset>,
}

#[derive(Debug, Clone)]
#[cfg_attr(target_arch = "wasm32", allow(dead_code))]
struct ReleaseAsset {
    name: String,
    download_url: String,
    binary_name: Option<String>,
    target: Option<String>,
}

#[derive(Debug, serde::Deserialize)]
struct GithubRelease {
    tag_name: String,
    assets: Vec<GithubAsset>,
}

#[derive(Debug, serde::Deserialize)]
struct GithubAsset {
    name: String,
    browser_download_url: String,
    #[cfg(not(target_arch = "wasm32"))]
    digest: Option<String>,
}

/// The exact portable CLI artifact for this build's platform, from a stable ShiJu release.
#[cfg(not(target_arch = "wasm32"))]
#[derive(Debug)]
pub struct ShijuCliRelease {
    version: semver::Version,
    asset: ReleaseAsset,
    sha256: String,
}

#[cfg(not(target_arch = "wasm32"))]
impl ShijuCliRelease {
    pub fn version(&self) -> &semver::Version {
        &self.version
    }

    async fn stage(&self) -> Result<(tempfile::TempDir, PathBuf)> {
        let stage = tempfile::tempdir().context("Failed to create CLI update staging directory")?;
        let binary = download_binary_checked(
            &self.asset,
            stage.path(),
            &[get_binary_name()],
            Some(&self.sha256),
            |_| {},
        )
        .await?;
        Ok((stage, binary))
    }

    /// Exercise the official updater on a standalone copy in a caller-owned private temp directory.
    #[cfg(unix)]
    pub async fn update_isolated_copy(
        &self,
        directory: &tempfile::TempDir,
        copy: &Path,
    ) -> Result<()> {
        use std::os::unix::fs::MetadataExt;

        let identity = || {
            let root = directory.path().canonicalize()?;
            let metadata = copy.symlink_metadata()?;
            if root != directory.path()
                || copy != root.join(get_binary_name())
                || !metadata.is_file()
                || metadata.nlink() != 1
                || copy == get_current_exe()?.canonicalize()?
            {
                bail!("Official CLI fixture update requires a private standalone copy");
            }
            Ok((metadata.dev(), metadata.ino()))
        };
        let before = identity()?;
        let (_stage, binary) = self.stage().await?;
        if identity()? != before {
            bail!("Official CLI fixture changed during download");
        }
        replace_binary(&binary, copy)
    }
}

#[cfg(not(target_arch = "wasm32"))]
pub async fn fetch_shiju_cli_release(
    client: &reqwest::Client,
    endpoint: &str,
) -> Result<Option<ShijuCliRelease>> {
    let payload = fetch_release_payload(client, endpoint).await?;
    let release: GithubRelease =
        serde_json::from_value(payload).context("Invalid official ShiJu release metadata")?;
    let version = semver::Version::parse(
        release.tag_name.strip_prefix('v').context("Expected a ShiJu release tag")?,
    )?;
    if !version.pre.is_empty() || !version.build.is_empty() {
        bail!("Expected a stable ShiJu release tag");
    }
    let target = get_target_triple()?;
    let extension = if cfg!(windows) { "zip" } else { "tar.gz" };
    let name = format!("shiju-{target}.{extension}");
    let url = format!(
        "https://github.com/hunzhiwange/shiju/releases/download/{}/{name}",
        release.tag_name,
    );
    let Some(asset) = release.assets.into_iter().find(|asset| asset.name == name) else {
        return Ok(None);
    };
    if asset.browser_download_url != url {
        bail!("Unexpected source for official ShiJu CLI artifact");
    }
    let sha256 = asset
        .digest
        .as_deref()
        .and_then(|digest| digest.strip_prefix("sha256:"))
        .filter(|digest| digest.len() == 64 && digest.bytes().all(|byte| byte.is_ascii_hexdigit()))
        .context("Missing SHA-256 for official ShiJu CLI artifact")?
        .to_ascii_lowercase();
    Ok(Some(ShijuCliRelease {
        version,
        sha256,
        asset: ReleaseAsset {
            name,
            download_url: url,
            binary_name: Some(get_binary_name()),
            target: Some(target),
        },
    }))
}

#[derive(Debug, serde::Deserialize)]
struct CustomRelease {
    version: String,
    #[serde(default)]
    assets: Vec<CustomAsset>,
}

#[derive(Debug, serde::Deserialize)]
struct CustomAsset {
    #[serde(default)]
    name: Option<String>,
    url: String,
    #[serde(default)]
    target: Option<String>,
    #[serde(default)]
    binary_name: Option<String>,
}

/// 获取远端发布源声明的最新版本号。
pub async fn fetch_latest_version() -> Result<String> {
    Ok(fetch_release_manifest().await?.version)
}

/// 执行桌面端应用内自更新。
pub async fn desktop_self_update() -> Result<String> {
    desktop_self_update_with_progress(|_| {}).await
}

/// 执行桌面端应用内自更新，并在下载阶段报告进度。
pub async fn desktop_self_update_with_progress<F>(on_progress: F) -> Result<String>
where
    F: FnMut(UpdateProgress) + Send,
{
    #[cfg(windows)]
    {
        let _ = on_progress;
        bail!("Windows 暂未支持应用内自更新，请下载新版本后手动覆盖安装。");
    }

    #[cfg(target_arch = "wasm32")]
    {
        let _ = on_progress;
        bail!("WebAssembly 暂未支持应用内自更新。");
    }

    #[cfg(all(not(windows), not(target_arch = "wasm32")))]
    {
        let mut on_progress = on_progress;
        let release = fetch_release_manifest().await?;
        if normalize_version(&release.version) == normalize_version(current_version()) {
            return Ok(format!("当前已是最新版本 {}", release.version));
        }

        let current_exe = get_current_exe()?;
        let asset = find_asset_for_platform(&release)?;
        let temp_dir = tempfile::tempdir().context("Failed to create temp directory")?;
        let preferred_binary_names =
            candidate_binary_names(&current_exe, asset.binary_name.as_deref());
        let new_binary =
            download_binary_with_progress(asset, temp_dir.path(), &preferred_binary_names, |p| {
                on_progress(p);
            })
            .await?;
        replace_binary(&new_binary, &current_exe)?;
        Ok(format!("已更新到 {}，重启后即可使用新版本。", release.version))
    }
}

fn current_release_api() -> String {
    env::var(APP_UPDATE_API_ENV)
        .ok()
        .map(|value| value.trim().to_string())
        .filter(|value| !value.is_empty())
        .unwrap_or_else(|| DEFAULT_RELEASE_API.to_string())
}

#[cfg(not(target_arch = "wasm32"))]
fn get_target_triple() -> Result<String> {
    let os = env::consts::OS;
    let arch = env::consts::ARCH;
    let target = match (os, arch) {
        ("linux", "x86_64") => "x86_64-unknown-linux-gnu",
        ("linux", "aarch64") => "aarch64-unknown-linux-gnu",
        ("linux", "arm") => "armv7-unknown-linux-gnueabihf",
        ("macos", "x86_64") => "x86_64-apple-darwin",
        ("macos", "aarch64") => "aarch64-apple-darwin",
        ("windows", "x86_64") => "x86_64-pc-windows-msvc",
        ("windows", "aarch64") => "aarch64-pc-windows-msvc",
        _ => bail!("Unsupported platform: {}-{}", os, arch),
    };
    Ok(target.to_string())
}

#[cfg(not(target_arch = "wasm32"))]
fn get_archive_name(target: &str) -> String {
    if target.contains("windows") {
        format!("vibewindow-{}.zip", target)
    } else {
        format!("vibewindow-{}.tar.gz", target)
    }
}

async fn fetch_release_manifest() -> Result<ReleaseManifest> {
    let client = reqwest::Client::builder()
        .user_agent(format!("vibewindow/{}", current_version()))
        .build()
        .context("Failed to create HTTP client")?;
    let payload = fetch_release_payload(&client, &current_release_api()).await?;
    parse_release_manifest(payload)
}

async fn fetch_release_payload(
    client: &reqwest::Client,
    endpoint: &str,
) -> Result<serde_json::Value> {
    let response = client
        .get(endpoint)
        .header(reqwest::header::USER_AGENT, format!("shiju/{}", current_version()))
        .header(reqwest::header::ACCEPT, "application/vnd.github+json")
        .timeout(std::time::Duration::from_secs(15))
        .send()
        .await
        .with_context(|| format!("Failed to fetch release information from {}", endpoint))?;

    if !response.status().is_success() {
        bail!("Update API returned status: {}", response.status());
    }

    response.json::<serde_json::Value>().await.context("Failed to parse update payload")
}

fn parse_release_manifest(payload: serde_json::Value) -> Result<ReleaseManifest> {
    if payload.get("tag_name").is_some() {
        let release: GithubRelease =
            serde_json::from_value(payload).context("Failed to parse GitHub release payload")?;
        return Ok(ReleaseManifest {
            version: release.tag_name,
            assets: release
                .assets
                .into_iter()
                .map(|asset| ReleaseAsset {
                    name: asset.name,
                    download_url: asset.browser_download_url,
                    binary_name: None,
                    target: None,
                })
                .collect(),
        });
    }

    if payload.get("version").is_some() {
        let release: CustomRelease =
            serde_json::from_value(payload).context("Failed to parse custom update payload")?;
        return Ok(ReleaseManifest {
            version: release.version,
            assets: release
                .assets
                .into_iter()
                .map(|asset| {
                    let inferred_name = asset
                        .url
                        .rsplit('/')
                        .next()
                        .map(str::to_string)
                        .filter(|value| !value.is_empty())
                        .unwrap_or_else(|| "vibewindow-update.bin".to_string());
                    ReleaseAsset {
                        name: asset.name.unwrap_or(inferred_name),
                        download_url: asset.url,
                        binary_name: asset.binary_name,
                        target: asset.target,
                    }
                })
                .collect(),
        });
    }

    bail!("Unsupported update payload: expected `tag_name` or `version` field")
}

#[cfg(not(target_arch = "wasm32"))]
fn find_asset_for_platform(release: &ReleaseManifest) -> Result<&ReleaseAsset> {
    let target = get_target_triple()?;
    let archive_name = get_archive_name(&target);

    release
        .assets
        .iter()
        .find(|asset| asset.target.as_deref() == Some(target.as_str()))
        .or_else(|| release.assets.iter().find(|asset| asset.name == archive_name))
        .or_else(|| release.assets.iter().find(|asset| asset.name.contains(&target)))
        .or_else(|| {
            release.assets.iter().find(|asset| {
                asset.download_url.contains(&archive_name) || asset.download_url.contains(&target)
            })
        })
        .with_context(|| {
            format!("No release asset found for platform {} (looking for {})", target, archive_name)
        })
}

#[cfg(not(target_arch = "wasm32"))]
async fn download_binary(
    asset: &ReleaseAsset,
    temp_dir: &Path,
    preferred_binary_names: &[String],
) -> Result<PathBuf> {
    download_binary_with_progress(asset, temp_dir, preferred_binary_names, |_| {}).await
}

#[cfg(not(target_arch = "wasm32"))]
async fn download_binary_with_progress<F>(
    asset: &ReleaseAsset,
    temp_dir: &Path,
    preferred_binary_names: &[String],
    on_progress: F,
) -> Result<PathBuf>
where
    F: FnMut(UpdateProgress),
{
    download_binary_checked(asset, temp_dir, preferred_binary_names, None, on_progress).await
}

#[cfg(not(target_arch = "wasm32"))]
async fn download_binary_checked<F>(
    asset: &ReleaseAsset,
    temp_dir: &Path,
    preferred_binary_names: &[String],
    expected_sha256: Option<&str>,
    mut on_progress: F,
) -> Result<PathBuf>
where
    F: FnMut(UpdateProgress),
{
    use sha2::{Digest, Sha256};

    let extension = asset.name.rsplit('.').next().unwrap_or_default();
    if ["dmg", "rpm", "msi", "pkg", "deb"].iter().any(|kind| extension.eq_ignore_ascii_case(kind)) {
        bail!(
            "Installer packages require the desktop installer handoff; refusing binary replacement"
        );
    }

    let client = reqwest::Client::builder()
        .user_agent(format!("vibewindow/{}", current_version()))
        .build()
        .context("Failed to create HTTP client")?;

    let response = client
        .get(&asset.download_url)
        .send()
        .await
        .with_context(|| format!("Failed to download release asset {}", asset.download_url))?;

    if !response.status().is_success() {
        bail!("Download failed with status: {}", response.status());
    }

    let archive_path = temp_dir.join(&asset.name);
    let total_bytes = response.content_length();
    let mut archive_file =
        fs::File::create(&archive_path).context("Failed to create archive temp file")?;
    let mut hasher = expected_sha256.map(|_| Sha256::new());
    let mut response = response;
    let start = Instant::now();
    let mut last_tick = start;
    let mut downloaded_bytes = 0_u64;
    on_progress(UpdateProgress {
        asset_name: asset.name.clone(),
        download_url: asset.download_url.clone(),
        downloaded_bytes,
        total_bytes,
        bytes_per_second: 0.0,
        average_bytes_per_second: 0.0,
    });

    while let Some(chunk) = response.chunk().await.context("Failed to read download content")? {
        archive_file.write_all(&chunk).context("Failed to write archive to temp file")?;
        if let Some(hasher) = &mut hasher {
            hasher.update(&chunk);
        }
        downloaded_bytes = downloaded_bytes.saturating_add(chunk.len() as u64);
        let now = Instant::now();
        let elapsed = now.duration_since(start).as_secs_f64();
        let tick_elapsed = now.duration_since(last_tick).as_secs_f64();
        let bytes_per_second =
            if tick_elapsed > 0.0 { chunk.len() as f64 / tick_elapsed } else { 0.0 };
        let average_bytes_per_second =
            if elapsed > 0.0 { downloaded_bytes as f64 / elapsed } else { 0.0 };
        on_progress(UpdateProgress {
            asset_name: asset.name.clone(),
            download_url: asset.download_url.clone(),
            downloaded_bytes,
            total_bytes,
            bytes_per_second,
            average_bytes_per_second,
        });
        last_tick = now;
    }
    archive_file.flush().context("Failed to flush archive temp file")?;
    if let Some((expected, hasher)) = expected_sha256.zip(hasher)
        && hex::encode(hasher.finalize()) != expected
    {
        bail!("Official ShiJu CLI archive SHA-256 mismatch");
    }

    let binary_path = if asset.name.ends_with(".tar.gz") {
        extract_tar_gz(&archive_path, temp_dir)?;
        find_extracted_binary(temp_dir, preferred_binary_names)?
    } else if asset.name.ends_with(".zip") {
        extract_zip(&archive_path, temp_dir)?;
        find_extracted_binary(temp_dir, preferred_binary_names)?
    } else {
        let direct_binary_name = asset
            .binary_name
            .clone()
            .or_else(|| preferred_binary_names.first().cloned())
            .unwrap_or_else(get_binary_name);
        let direct_binary_path = temp_dir.join(direct_binary_name);
        if archive_path != direct_binary_path {
            fs::rename(&archive_path, &direct_binary_path)
                .context("Failed to stage downloaded binary")?;
        }
        direct_binary_path
    };

    if expected_sha256.is_some()
        && (binary_path.file_name().and_then(|name| name.to_str())
            != Some(get_binary_name().as_str())
            || !binary_path.symlink_metadata()?.is_file()
            || !binary_path.canonicalize()?.starts_with(temp_dir.canonicalize()?))
    {
        bail!("Official ShiJu CLI archive is missing its executable");
    }
    ensure_executable(&binary_path)?;
    Ok(binary_path)
}

fn normalize_version(value: &str) -> &str {
    value.trim().trim_start_matches('v')
}

/// 检查当前版本是否存在可更新版本。
pub async fn check_for_update() -> Result<Option<String>> {
    let release = fetch_release_manifest().await?;
    let latest_version = normalize_version(&release.version);

    if latest_version == normalize_version(current_version()) {
        Ok(None)
    } else {
        Ok(Some(format!("{} (current: {})", release.version, current_version())))
    }
}

/// 为 CLI 场景执行检查或自更新流程。
pub async fn self_update(force: bool, check_only: bool) -> Result<()> {
    #[cfg(target_arch = "wasm32")]
    {
        let _ = (force, check_only);
        bail!("WebAssembly 暂未支持 CLI 自更新。");
    }

    #[cfg(not(target_arch = "wasm32"))]
    {
        println!("VibeWindow Self-Update");
        println!();

        let current_exe = get_current_exe()?;
        println!("Current binary: {}", current_exe.display());
        println!("Current version: v{}", current_version());
        println!();

        let release = fetch_release_manifest().await?;
        let latest_version = normalize_version(&release.version);

        println!("Latest version:  {}", release.version);

        println!();
        if latest_version == normalize_version(current_version()) && !force {
            println!("✅ Already up to date!");
            return Ok(());
        }

        if check_only {
            println!("Update available: {} -> {}", current_version(), latest_version);
            println!("Run `shiju update` to install the update.");
            return Ok(());
        }

        println!("Updating from v{} to {}...", current_version(), latest_version);

        let asset = find_asset_for_platform(&release)?;
        println!("Downloading: {}", asset.name);

        let temp_dir = tempfile::tempdir().context("Failed to create temp directory")?;
        let preferred_binary_names = vec![get_binary_name()];
        let new_binary = download_binary(asset, temp_dir.path(), &preferred_binary_names).await?;

        println!("Installing update...");
        replace_binary(&new_binary, &current_exe)?;

        println!();
        println!("✅ Successfully updated to {}!", release.version);
        println!();
        println!("Restart VibeWindow to use the new version.");

        Ok(())
    }
}

/// Official CLI command. `check_only` never stages or writes an executable.
#[cfg(target_arch = "wasm32")]
pub async fn official_cli_self_update(_check_only: bool) -> Result<()> {
    bail!("WebAssembly 暂未支持 CLI 自更新。")
}

#[cfg(not(target_arch = "wasm32"))]
pub async fn official_cli_self_update(check_only: bool) -> Result<()> {
    let client = reqwest::Client::new();
    let release = fetch_shiju_cli_release(&client, OFFICIAL_RELEASE_API)
        .await?
        .context("No official ShiJu CLI archive for this platform")?;
    let current = semver::Version::parse(normalize_version(current_version()))?;
    println!("Current version: {current}");
    println!("Official release: {}", release.version());
    if release.version().cmp_precedence(&current).is_le() {
        println!("No newer official release available.");
        return Ok(());
    }
    if check_only {
        println!("Stop other ShiJu processes, then run `shiju update --apply`.");
        return Ok(());
    }
    #[cfg(windows)]
    bail!("Windows 暂未支持应用内自更新，请下载新版本后手动覆盖安装。");
    #[cfg(not(windows))]
    {
        let executable = get_current_exe()?;
        let (_stage, binary) = release.stage().await?;
        replace_binary(&binary, &executable)?;
        println!("Updated to {}. Restart ShiJu to use the new version.", release.version());
        Ok(())
    }
}

#[cfg(test)]
#[path = "update_tests.rs"]
mod update_tests;
