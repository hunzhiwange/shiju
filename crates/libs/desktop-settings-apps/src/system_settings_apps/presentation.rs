use vw_api_app_identity::AppInstallationSource;

pub fn source_label(i18n: desktop_i18n::I18n, source: AppInstallationSource) -> &'static str {
    match source {
        AppInstallationSource::Homebrew => "Homebrew",
        AppInstallationSource::Nvm => "nvm",
        AppInstallationSource::Volta => "Volta",
        AppInstallationSource::Fnm => "fnm",
        AppInstallationSource::Mise => "mise",
        AppInstallationSource::Bun => "Bun",
        AppInstallationSource::Pnpm => "pnpm",
        AppInstallationSource::Scoop => "Scoop",
        AppInstallationSource::Pip => "pip",
        AppInstallationSource::System => i18n.__("系统安装"),
        AppInstallationSource::Native => i18n.__("官方安装"),
        AppInstallationSource::Unknown => i18n.__("来源待确认"),
    }
}
