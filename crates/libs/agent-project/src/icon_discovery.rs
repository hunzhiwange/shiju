use super::{Error, IconUpdate, Info, UpdateInput, Vcs, update};
use base64::Engine;
use std::path::PathBuf;
use vw_api_transport::id::ProjectScope;

#[cfg(target_arch = "wasm32")]
pub async fn discover(_scope: &ProjectScope, _input: &Info) -> Result<(), Error> {
    Ok(())
}

#[cfg(not(target_arch = "wasm32"))]
pub async fn discover(scope: &ProjectScope, input: &Info) -> Result<(), Error> {
    if input.vcs != Some(Vcs::Git) {
        return Ok(());
    }
    if input.icon.as_ref().is_some_and(|i| i.override_icon.is_some()) {
        return Ok(());
    }
    if input.icon.as_ref().is_some_and(|i| i.url.is_some()) {
        return Ok(());
    }

    let root = PathBuf::from(&input.worktree);
    if !root.is_dir() {
        return Ok(());
    }

    let candidates = tokio::task::spawn_blocking(move || {
        let mut found: Vec<PathBuf> = Vec::new();
        for entry in walkdir::WalkDir::new(&root)
            .follow_links(false)
            .into_iter()
            .flatten()
            .filter(|e| e.file_type().is_file())
        {
            let name = entry.file_name().to_string_lossy().to_ascii_lowercase();
            if name == "favicon.ico"
                || name == "favicon.png"
                || name == "favicon.svg"
                || name == "favicon.jpg"
                || name == "favicon.jpeg"
                || name == "favicon.webp"
            {
                found.push(entry.path().to_path_buf());
            }
        }
        found.sort_by_key(|p| p.to_string_lossy().len());
        found
    })
    .await
    .unwrap_or_default();

    let Some(shortest) = candidates.into_iter().next() else {
        return Ok(());
    };

    let bytes = tokio::fs::read(&shortest).await?;
    let ext = shortest.extension().and_then(|s| s.to_str()).unwrap_or("png").to_ascii_lowercase();

    let mime = match ext.as_str() {
        "ico" => "image/x-icon",
        "svg" => "image/svg+xml",
        "jpg" | "jpeg" => "image/jpeg",
        "webp" => "image/webp",
        "png" => "image/png",
        _ => "image/png",
    };

    let base64 = base64::engine::general_purpose::STANDARD.encode(bytes);
    let url = format!("data:{};base64,{}", mime, base64);

    let _ = update(
        scope,
        UpdateInput {
            project_id: input.id.clone(),
            name: None,
            icon: Some(IconUpdate { url: Some(Some(url)), override_icon: None, color: None }),
            commands: None,
        },
    )
    .await?;
    Ok(())
}

#[cfg(test)]
#[path = "icon_discovery_tests.rs"]
mod icon_discovery_tests;
