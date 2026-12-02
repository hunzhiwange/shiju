use std::{fs, io, path::Path};

const SKILL_ARGUMENTS: &str = "\"CURSOR_BOUND_SKILL_ARGUMENTS\"";

pub(super) fn prepare(fixture: &[u8], workspace: &Path) -> io::Result<Vec<u8>> {
    let fixture = std::str::from_utf8(fixture).map_err(io::Error::other)?;
    if fixture.matches(SKILL_ARGUMENTS).count() != 1 {
        return Err(io::Error::other("expected one Cursor skill argument placeholder"));
    }

    let skill = workspace.join(".cursor/skills/cursor-bound-probe");
    fs::create_dir_all(&skill)?;
    fs::write(
        skill.join("SKILL.md"),
        "---\nname: cursor-bound-probe\ndescription: Synthetic Cursor regression skill\n---\nRead the bundled probe.txt for the marker.\n",
    )?;
    let probe = skill.join("probe.txt");
    fs::write(&probe, "CURSOR_BOUND_TOOL_RESULT\n")?;

    // Chat encodes function arguments as a JSON string inside the outer SSE frame.
    let path = probe.to_str().ok_or_else(|| io::Error::other("fixture path is not UTF-8"))?;
    let arguments = serde_json::json!({ "path": path }).to_string();
    let encoded = serde_json::to_string(&arguments).map_err(io::Error::other)?;
    Ok(fixture.replace(SKILL_ARGUMENTS, &encoded).into_bytes())
}

#[cfg(test)]
#[path = "acp_bound_cursor_macos_tests.rs"]
mod tests;
