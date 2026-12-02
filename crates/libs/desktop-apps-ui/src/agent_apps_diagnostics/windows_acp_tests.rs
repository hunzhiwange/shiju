use config_ui::DesktopLocale;
use desktop_i18n::{I18n, apps::acp_install_availability};

#[test]
fn windows_acp_diagnostics_preserve_gateway_architecture_and_review_reasons() {
    let en = I18n::new(DesktopLocale::English);
    let zh_tw = I18n::new(DesktopLocale::TraditionalChinese);
    for (reported, english, traditional) in [
        (
            "当前 Windows 架构暂无受审 ACP 托管制品",
            "No reviewed managed ACP package is available for the gateway’s Windows architecture.",
            "目前的 Windows 架構沒有經審核的 ACP 受管套件。",
        ),
        (
            "当前网关架构不支持 Windows ACP 托管安装",
            "The gateway architecture does not support managed Windows ACP installation.",
            "目前的閘道架構不支援 Windows ACP 受管安裝。",
        ),
    ] {
        let label = acp_install_availability(false, Some(reported));
        assert_eq!(en.__(label), english);
        assert_eq!(zh_tw.__(label), traditional);
    }
}

#[test]
fn windows_acp_diagnostics_legacy_gateway_reports_only_its_install_flag() {
    assert_eq!(acp_install_availability(false, None), "网关不提供一键安装");
    assert_eq!(acp_install_availability(true, None), "网关支持一键安装");
}
