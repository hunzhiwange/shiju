//! Boots a fixed build recipe independently of the reviewed output hashes.
//! Persistent discovery trusts compiled output hashes, never a local receipt.

use super::{
    Stage,
    linux_profiles::{InstallFuture, Reviewed},
    linux_session_runtime::{
        LinuxRuntimeContract, LinuxRuntimeEntry, LinuxRuntimeFile, directory_id, installed,
        measure_file, validate,
    },
    publish_linux_runtime,
};
use crate::install::InstallLog;
use serde::Serialize;
use sha2::{Digest, Sha256};
use std::{
    collections::BTreeMap,
    fs::DirBuilder,
    os::unix::fs::DirBuilderExt,
    path::{Path, PathBuf},
};

/// Compile this metadata into the provider module from a reviewed recipe.
#[derive(serde::Deserialize, Serialize)]
pub struct LinuxSourceRecipe {
    pub revision: String,
    pub version: String,
    pub target: String,
    /// SHA-256 of the fixed source, patch, dependency-lock and toolchain recipe.
    pub recipe_sha256: String,
    pub entry: PathBuf,
    pub args: Vec<String>,
    pub native: Option<LinuxRuntimeEntry>,
    /// Exact relative output paths and whether each must be executable.
    pub files: BTreeMap<PathBuf, bool>,
    /// Reviewed hashes for this target. None permits a candidate build only.
    pub reviewed_files: Option<BTreeMap<PathBuf, String>>,
}

pub(super) type RecipeForTarget = fn() -> Result<Option<LinuxSourceRecipe>, String>;
/// Write the candidate to staging_root/<revision> without publishing it.
pub(super) type Build = for<'a> fn(&'a Path, &'a mut InstallLog) -> InstallFuture<'a>;

impl LinuxSourceRecipe {
    fn contract(
        &self,
        mut digest: impl FnMut(&Path, bool) -> Result<String, String>,
    ) -> Result<LinuxRuntimeContract, String> {
        let files = self
            .files
            .iter()
            .map(|(path, executable)| {
                Ok((
                    path.clone(),
                    LinuxRuntimeFile {
                        sha256: digest(path, *executable)?,
                        executable: *executable,
                    },
                ))
            })
            .collect::<Result<BTreeMap<_, _>, String>>()?;
        Ok(LinuxRuntimeContract {
            revision: self.revision.clone(),
            version: self.version.clone(),
            target: self.target.clone(),
            entry: self.entry.clone(),
            args: self.args.clone(),
            native: self.native.clone(),
            files,
        })
    }

    pub(super) fn identity(&self) -> Result<[u8; 32], String> {
        if !hex::decode(&self.recipe_sha256)
            .is_ok_and(|bytes| bytes.len() == 32 && bytes.iter().any(|&byte| byte != 0))
            || self.recipe_sha256.bytes().any(|byte| byte.is_ascii_uppercase())
        {
            return Err("Invalid reviewed Linux source recipe digest".into());
        }
        // Validate the path, executable layout and target before calling the build hook.
        // These placeholder hashes are never returned by discovery or used as proof.
        validate(&self.contract(|_, _| Ok("0".repeat(64)))?)?;
        let bytes = serde_json::to_vec(self).map_err(|_| "Cannot encode Linux source recipe")?;
        Ok(Sha256::digest(bytes).into())
    }
    pub(super) fn approved_contract(&self) -> Result<Option<LinuxRuntimeContract>, String> {
        let Some(files) = &self.reviewed_files else { return Ok(None) };
        if files.len() != self.files.len() {
            return Err(
                "Reviewed Linux source hashes do not cover the complete output layout".into()
            );
        }
        let contract = self.contract(|path, _| {
            files.get(path).cloned().ok_or("Missing reviewed Linux build output digest".into())
        })?;
        validate(&contract)?;
        Ok(Some(contract))
    }
}

pub(super) fn checked_recipe(
    reviewed: &Reviewed,
    recipe: RecipeForTarget,
) -> Result<Option<LinuxSourceRecipe>, String> {
    if !reviewed.supports_current_target() || reviewed.discover_host.is_none() {
        return Ok(None);
    }
    let Some(recipe) = recipe()? else { return Ok(None) };
    recipe.identity()?;
    recipe.approved_contract()?;
    Ok(Some(recipe))
}

pub(super) fn verify_layout(
    directory: &Path,
    contract: &LinuxRuntimeContract,
) -> Result<(), String> {
    for entry in directory.read_dir().map_err(|_| "Cannot list Linux source build outputs")? {
        let entry = entry.map_err(|_| "Cannot inspect Linux source build output")?;
        let name = entry.file_name();
        if !contract.files.keys().any(|path| path.starts_with(Path::new(&name))) {
            return Err("Unexpected file in Linux source build output".into());
        }
    }
    Ok(())
}

pub(super) async fn install(
    agent: &str,
    root: &Path,
    reviewed: &Reviewed,
    recipe: &LinuxSourceRecipe,
    build: Build,
    log: &mut InstallLog,
) -> Result<(), String> {
    recipe.identity()?;
    let approved = recipe.approved_contract()?;
    if let Some(contract) = &approved
        && let Some(current) = installed(root, reviewed, contract)?
    {
        verify_layout(&current.directory, contract)?;
        return Ok(());
    }

    DirBuilder::new()
        .recursive(true)
        .mode(0o700)
        .create(root)
        .map_err(|_| "Cannot create private Linux source installation root")?;
    let root = root.canonicalize().map_err(|_| "Cannot resolve Linux source installation root")?;
    directory_id(&root, false)?;
    let staged = Stage::new(agent, &root)?;
    let staging_root =
        staged.0.canonicalize().map_err(|_| "Cannot resolve Linux source build stage")?;
    directory_id(&staging_root, true)?;
    build(&staging_root, log).await?;
    let runtime = staging_root.join(&recipe.revision);
    directory_id(&runtime, true)?;
    let actual = recipe
        .contract(|relative, executable| measure_file(&runtime.join(relative), executable))?;
    verify_layout(&runtime, &actual)?;
    let Some(approved) = approved else {
        for (name, file) in &actual.files {
            log.steps.push(format!("Linux candidate {} SHA-256 {}", name.display(), file.sha256));
        }
        return Err(
            "Linux source build completed; reviewed output digests are required before publication"
                .into(),
        );
    };
    if validate(&actual)? != validate(&approved)? {
        return Err("Linux source build differs from the reviewed output digests".into());
    }
    installed(&staging_root, reviewed, &approved)?
        .ok_or("The Linux source build has no reviewed staged entry")?;

    let destination = root.join(&recipe.revision);
    publish_linux_runtime(&runtime, &destination)?;
    let actual = installed(&root, reviewed, &approved)?
        .ok_or("The Linux source build has no reviewed installed entry")?;
    verify_layout(&actual.directory, &approved)
}

#[cfg(test)]
#[path = "linux_source_runtime_tests.rs"]
mod tests;
