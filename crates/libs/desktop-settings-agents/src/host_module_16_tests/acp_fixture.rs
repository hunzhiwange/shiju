use crate::acp_state::AcpSettingsState;
#[derive(Default)]
pub(super) struct AcpFixture {
    pub acp_settings: AcpSettingsState,
    pub status_animation_frame: usize,
}
impl AcpFixture {
    pub fn input(&self) -> crate::acp_view::Input<'_> {
        static THEME: iced::Theme = iced::Theme::Light;
        crate::acp_view::Input {
            help: super::selectable_help,
            state: &self.acp_settings,
            locale: config_ui::DesktopLocale::SimplifiedChinese,
            theme: &THEME,
            frame: self.status_animation_frame,
            employee_icon: None,
            last_copied_code_hash: None,
        }
    }
}
