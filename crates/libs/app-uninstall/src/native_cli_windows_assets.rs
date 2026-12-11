//! Fixed Windows releases. Only digest-verified vendor bytes reach extraction.
use super::*;
use flate2::read::GzDecoder;
use std::io::Write;
use std::time::Duration;

#[path = "native_cli_windows_releases.rs"]
mod releases;
use releases::RELEASES;

pub(super) struct Asset {
    pub app: AppId,
    pub arch: HostPlatform,
    pub version: &'static str,
    pub url: &'static str,
    pub checksum: &'static str,
    pub member: &'static str,
    pub pe_sha256: &'static str,
}

fn candidates(app: AppId) -> impl Iterator<Item = &'static Asset> {
    RELEASES.iter().filter(move |a| a.app == app && a.arch == platform())
}
pub(super) fn versions(app: AppId) -> Vec<&'static str> {
    // Only the ordinary CLI wheel is eligible. The ARM64 ZIP is an ACP server.
    if app == AppId::Vibe && platform() == HostPlatform::WindowsX64 {
        return vec!["3.2.2", "3.2.1"];
    }
    candidates(app).map(|a| a.version).collect()
}
pub(super) fn find(app: AppId, version: &str) -> Option<&'static Asset> {
    candidates(app).find(|a| a.version == version)
}
pub(super) fn identify(app: AppId, path: &Path) -> Option<&'static str> {
    let hash = digest(path).ok()?;
    candidates(app).find(|a| a.pe_sha256 == hash).map(|a| a.version)
}

pub(super) fn resolve(
    asset: &Asset,
    root: &Path,
) -> Result<(PathBuf, PathBuf, Option<PathBuf>), String> {
    let program = root.join(asset.member);
    private_file(&program)?;
    if !is_host_pe(&program) || digest(&program)? != asset.pe_sha256 {
        return Err("unexpected Windows executable".into());
    }
    if asset.app == AppId::Cursor {
        let entry = program.with_file_name("cursor-agent.cmd");
        let js = program.with_file_name("index.js");
        private_file(&entry)?;
        private_file(&js)?;
        Ok((entry, js, Some(program)))
    } else {
        Ok((program.clone(), program, None))
    }
}

fn io_error(_: impl std::fmt::Display) -> String {
    "Windows release file unavailable".into()
}

fn download(asset: &Asset, path: &Path) -> Result<(), String> {
    let op = operations::current();
    process::block_on(async {
        let request = async {
            let client = reqwest::Client::builder()
                .https_only(true)
                .redirect(reqwest::redirect::Policy::limited(5))
                .timeout(Duration::from_secs(300))
                .build()
                .map_err(io_error)?;
            let mut response = client
                .get(asset.url)
                .send()
                .await
                .map_err(io_error)?
                .error_for_status()
                .map_err(io_error)?;
            let mut file = fs::File::create_new(path).map_err(io_error)?;
            let mut remaining = 768u64 * 1024 * 1024;
            while let Some(chunk) = response.chunk().await.map_err(io_error)? {
                remaining = remaining
                    .checked_sub(chunk.len() as u64)
                    .ok_or("oversized Windows download")?;
                file.write_all(&chunk).map_err(io_error)?;
            }
            Ok::<(), String>(())
        };
        if let Some(op) = op {
            tokio::select! { r=request=>r, _=op.cancelled()=>Err("operation cancelled".into()) }
        } else {
            request.await
        }
    })?;
    let hash =
        if asset.checksum.len() == 128 { hash_file::<sha2::Sha512>(path)? } else { digest(path)? };
    if hash != asset.checksum {
        return Err("Windows release checksum mismatch".into());
    }
    Ok(())
}

fn member(root: &Path, name: &str) -> Result<PathBuf, String> {
    let mut path = root.to_owned();
    let name = name.trim_end_matches('/');
    if name.len() > 4096 || name.split('/').count() > 40 {
        return Err("invalid archive depth".into());
    }
    for part in name.split('/') {
        private::validate_file_name(part.as_ref()).map_err(io_error)?;
        path.push(part);
    }
    Ok(path)
}
fn unpack_file(path: &Path, input: impl Read, budget: &mut u64) -> Result<(), String> {
    fs::create_dir_all(path.parent().ok_or("missing archive root")?).map_err(io_error)?;
    let mut out = fs::File::create_new(path).map_err(io_error)?;
    let written = io::copy(&mut input.take(*budget + 1), &mut out).map_err(io_error)?;
    *budget = budget.checked_sub(written).ok_or("Windows release exceeds unpacking budget")?;
    Ok(())
}

pub(super) fn install(
    asset: &Asset,
    stage: &Path,
    root: &Path,
    write: &WriteEnvironment,
) -> Result<(), String> {
    operations::phase(operations::Phase::Executing);
    let path = stage.join(if asset.app == AppId::Kiro { "release.msi" } else { "release" });
    download(asset, &path)?;
    check_cancelled()?;
    let file = private_file(&path)?;
    let mut budget = 2u64 * 1024 * 1024 * 1024;
    if asset.app == AppId::Kiro {
        // Reuse the signed MSI reader only. No ACP installation, entry arguments
        // or registry writes. The extracted original belongs to this stage.
        drop(file);
        let python = write.tool("python")?;
        let mut cmd = process::isolated(&python, stage, &[])?;
        let script = concat!(
            include_str!("../../acp-agent-registry/src/managed_runtime/windows_msi.py"),
            "\nimport json,sys\nextract(Path(sys.argv[1]),Path(sys.argv[2]),json.loads(sys.argv[3])['x86_64'],'x86_64')\n"
        );
        cmd.args(["-I", "-S", "-c", script])
            .arg(&path)
            .arg(root)
            .arg(include_str!("../../acp-agent-registry/src/managed_runtime/windows/kiro.json"));
        process::execute(cmd, true, false)?;
    } else if asset.url.ends_with(".exe") {
        unpack_file(&root.join(asset.member), file, &mut budget)?;
    } else if asset.url.ends_with(".zip") {
        let mut zip = zip::ZipArchive::new(file).map_err(io_error)?;
        if zip.len() > 8192 {
            return Err("too many ZIP members".into());
        }
        for i in 0..zip.len() {
            check_cancelled()?;
            let entry = zip.by_index(i).map_err(io_error)?;
            let name = entry.name().map_err(io_error)?.replace('\\', "/");
            let path = member(root, &name)?;
            if entry.is_symlink() {
                return Err("links are forbidden in Windows ZIPs".into());
            }
            if !entry.is_dir() {
                unpack_file(&path, entry, &mut budget)?;
            }
        }
    } else {
        let mut archive = tar::Archive::new(GzDecoder::new(file));
        let mut links = Vec::new();
        for (i, item) in archive.entries().map_err(io_error)?.enumerate() {
            check_cancelled()?;
            if i >= 24576 {
                return Err("too many tar members".into());
            }
            let entry = item.map_err(io_error)?;
            let name = entry.path_bytes();
            let name = std::str::from_utf8(&name).map_err(io_error)?;
            let path = member(root, name)?;
            let kind = entry.header().entry_type();
            if kind.is_dir() {
                fs::create_dir_all(path).map_err(io_error)?;
            } else if kind.is_file() {
                unpack_file(&path, entry, &mut budget)?;
            } else if kind.is_symlink()
                && asset.app == AppId::CortexCode
                && matches!(
                    name.split_once('/').map(|(_, rest)| rest),
                    Some(
                        "node_modules/@playwright/mcp/node_modules/.bin/playwright-core"
                            | "node_modules/playwright/node_modules/.bin/playwright-core"
                    )
                )
                && entry.link_name_bytes().as_deref()
                    == Some(b"../playwright-core/cli.js".as_slice())
            {
                links.push(path);
            } else {
                return Err("unreviewed Windows archive member".into());
            }
        }
        for path in links {
            let source = path
                .parent()
                .and_then(Path::parent)
                .ok_or("missing npm tree")?
                .join("playwright-core/cli.js");
            unpack_file(&path, private_file(&source)?, &mut budget)?;
        }
    }
    operations::phase(operations::Phase::Postflight);
    check_cancelled()
}
