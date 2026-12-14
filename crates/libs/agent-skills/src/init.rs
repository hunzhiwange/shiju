use anyhow::Result;
use std::path::Path;

pub fn prepare_skills_dir(dir: &Path) -> Result<()> {
    std::fs::create_dir_all(dir)?;

    let readme = dir.join("README.md");
    if !readme.exists() {
        std::fs::write(
            &readme,
            "# VibeWindow Skills\n\n\
             Each subdirectory is a skill. Create a `SKILL.toml` or `SKILL.md` file inside.\n\n\
             ## SKILL.toml format\n\n\
             ```toml\n\
             [skill]\n\
             name = \"my-skill\"\n\
             description = \"What this skill does\"\n\
             version = \"0.1.0\"\n\
             author = \"your-name\"\n\
             tags = [\"productivity\", \"automation\"]\n\n\
             [[tools]]\n\
             name = \"my_tool\"\n\
             description = \"What this tool does\"\n\
             kind = \"shell\"\n\
             command = \"echo hello\"\n\
             ```\n\n\
             ## SKILL.md format (simpler)\n\n\
             Just write a markdown file with instructions for the agent.\n\
             The agent will read it and follow the instructions.\n\n\
             ## Installing community skills\n\n\
             ```bash\n\
             shiju skills install <source>\n\
             shiju skills list\n\
             ```\n",
        )?;
    }

    Ok(())
}

use crate::catalog::skills_dir;
use crate::policy::load_or_init_skill_download_policy;

pub fn init_skills_dir(workspace_dir: &Path) -> Result<()> {
    let dir = skills_dir(workspace_dir);
    prepare_skills_dir(&dir)?;
    load_or_init_skill_download_policy(&dir)?;
    Ok(())
}
