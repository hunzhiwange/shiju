use std::{path::{Path, PathBuf}, process::Command};

pub struct ProviderLaunch {
    pub(crate) directory: PathBuf,
    pub(crate) env: Vec<(&'static str, String)>,
    pub(crate) agy: Option<crate::agy::Lease>,
    pub(crate) _agy_catalog: Option<std::fs::File>,
    pub(crate) agy_account: Option<std::fs::File>,
}
impl ProviderLaunch {
    pub fn apply_resume_credentials(&self, command: &mut Command) -> Result<(), String> {
        if let Some(lease) = &self.agy {
            lease.validate().map_err(|_| "Agy profile changed before resume")?;
        }
        let selected = command.get_args().filter_map(|a| a.to_str())
            .find_map(|a| a.strip_prefix("--gemini_dir="))
            .ok_or("Agy resume directory missing")?;
        if Path::new(selected) != self.directory {
            return Err("Agy provider does not own this resume directory".into());
        }
        for (key, value) in &self.env { command.env(key, value); }
        Ok(())
    }

    pub fn hold_agy_account(&mut self, lease: std::fs::File) {
        self.agy_account = Some(lease);
    }
}
