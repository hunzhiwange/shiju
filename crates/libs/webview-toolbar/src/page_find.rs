use config_ui::DesktopLocale;
use desktop_i18n::I18n;

pub const PAGE_FIND_BAR_HTML: &str = include_str!("page_find_bar.html");

pub fn page_find_labels_script(locale: DesktopLocale) -> Result<String, serde_json::Error> {
    let i18n = I18n::new(locale);
    let language = match locale {
        DesktopLocale::SimplifiedChinese => "zh-CN",
        DesktopLocale::TraditionalChinese => "zh-TW",
        DesktopLocale::English => "en",
    };
    let labels = serde_json::to_string(&[
        i18n.__("在此页查找"),
        i18n.__("上一处"),
        i18n.__("下一处"),
        i18n.__("关闭查找"),
    ])?;
    Ok(format!(
        "document.documentElement.lang = '{language}'; window.ShijuFindBar?.labels(...{labels});"
    ))
}

pub fn page_find_query_script(query: &str, revision: u32) -> Result<String, serde_json::Error> {
    let query = serde_json::to_string(query)?;
    Ok(format!("window.ShijuPageFind?.query({query}, {revision});"))
}

pub fn page_find_reset_bar_script(query: &str) -> Result<String, serde_json::Error> {
    let query = serde_json::to_string(query)?;
    Ok(format!("window.ShijuFindBar?.reset({query});"))
}
