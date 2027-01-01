use super::catalog::{I18n, RuntimeCatalog, parse_catalog};
use config_ui::DesktopLocale;

#[test]
fn desktop_gettext_catalog_uses_chinese_keys() {
    for (locale, expected) in [
        (DesktopLocale::SimplifiedChinese, "语言"),
        (DesktopLocale::TraditionalChinese, "語言"),
        (DesktopLocale::English, "Language"),
    ] {
        let i18n = I18n::new(locale);
        assert_eq!(i18n.__("语言"), expected);
        assert_eq!(i18n.__("尚未收录的中文"), "尚未收录的中文");
    }
}

#[test]
fn desktop_gettext_catalog_rejects_invalid_structure() {
    for source in [
        r#"{"语言":"a","语言":"b"}"#,
        r#"{"语言":{}}"#,
        r#"{"语言":1}"#,
        r#"{"language":"Language"}"#,
        r#"{"settings.语言":"Language"}"#,
        "[]",
        "{} trailing",
    ] {
        assert!(parse_catalog(source).is_err(), "{source}");
    }
    assert!(parse_catalog(r#"{"语言":"Language"}"#).is_ok());
}

#[test]
fn desktop_gettext_catalog_embedded_catalogs_have_matching_coverage() {
    let en = parse_catalog(include_str!("locales/en.json")).unwrap();
    let tw = parse_catalog(include_str!("locales/zh-TW.json")).unwrap();
    assert!(!en.is_empty());
    assert_eq!(en.keys().collect::<Vec<_>>(), tw.keys().collect::<Vec<_>>());
}

#[test]
fn desktop_gettext_catalog_runtime_falls_back_for_blank_or_invalid_catalog() {
    use std::sync::LazyLock;

    assert_eq!(
        I18n::new(DesktopLocale::SimplifiedChinese).translate_with_catalogs(
            "语言",
            || panic!("Simplified Chinese must not load English"),
            || panic!("Simplified Chinese must not load Traditional Chinese"),
        ),
        "语言",
    );

    for broken_locale in [DesktopLocale::English, DesktopLocale::TraditionalChinese] {
        for (json, expected) in [
            (r#"{"语言":"Translated","空串":"","空白":" \t\n　"}"#, "Translated"),
            ("{}", "语言"),
            ("{", "语言"),
            (r#"{"语言":"a","语言":"b"}"#, "a"),
            (
                r#"{"settings.语言":"wrong","语言":"Translated","坏值":{},"尾项":"Last"}"#,
                "Translated",
            ),
            (r#"{"语言":{}}"#, "语言"),
            ("[]", "语言"),
        ] {
            let en = LazyLock::new(|| RuntimeCatalog::load(json));
            let zh_tw = LazyLock::new(|| RuntimeCatalog::load(json));
            let healthy_en = LazyLock::new(|| RuntimeCatalog::load(r#"{"语言":"Language"}"#));
            let healthy_tw = LazyLock::new(|| RuntimeCatalog::load(r#"{"语言":"語言"}"#));
            let check = |en: &RuntimeCatalog, zh_tw: &RuntimeCatalog| {
                for _ in 0..2 {
                    let broken = I18n::new(broken_locale);
                    for source in ["缺项", "空串", "空白", "坏值", "settings.语言"] {
                        assert_eq!(broken.translate_with_catalogs(source, || en, || zh_tw), source);
                    }
                    assert_eq!(broken.translate_with_catalogs("语言", || en, || zh_tw), expected);
                    if json.contains("尾项") {
                        assert_eq!(broken.translate_with_catalogs("尾项", || en, || zh_tw), "Last");
                    }
                    let (healthy_locale, expected) = match broken_locale {
                        DesktopLocale::English => (DesktopLocale::TraditionalChinese, "語言"),
                        _ => (DesktopLocale::English, "Language"),
                    };
                    assert_eq!(
                        I18n::new(healthy_locale).translate_with_catalogs("语言", || en, || zh_tw),
                        expected
                    );
                    assert_eq!(
                        I18n::new(DesktopLocale::SimplifiedChinese).translate_with_catalogs(
                            "语言",
                            || en,
                            || zh_tw
                        ),
                        "语言"
                    );
                }
            };
            match broken_locale {
                DesktopLocale::English => check(&en, &healthy_tw),
                _ => check(&healthy_en, &zh_tw),
            }
        }
    }
}

#[test]
fn desktop_gettext_catalog_embedded_translations_preserve_format_signatures() {
    for source in [include_str!("locales/en.json"), include_str!("locales/zh-TW.json")] {
        let catalog = parse_catalog(source).unwrap();
        for (key, translation) in catalog {
            assert!(!translation.trim().is_empty(), "blank translation: {key}");
            if key.contains('%') && !matches!(key.as_str(), "错误率（%）" | "%Y年%m月") {
                assert_eq!(
                    crate::format::validate_translation(&key, &translation),
                    Ok(()),
                    "invalid translation: {key} -> {translation}"
                );
            }
        }
    }
}

#[test]
fn desktop_gettext_catalog_covers_native_cli_registration_keys() {
    const KEYS: [&str; 11] = [
        "可执行文件路径",
        "输入原生 CLI 可执行文件或所在目录的绝对路径",
        "注册路径",
        "自动定位",
        "设为使用路径",
        "已注册",
        "未加入系统 PATH",
        "已保存原生 CLI 路径注册。",
        "已清除手动路径并重新自动定位。",
        "路径无效或与当前原生 CLI 不匹配，请检查可执行文件路径。",
        "将在网关主机的官方默认目录中安装或升级，完成后自动记录可执行文件位置。",
    ];
    let en: serde_json::Map<String, serde_json::Value> =
        serde_json::from_str(include_str!("locales/en.json")).unwrap();
    let tw: serde_json::Map<String, serde_json::Value> =
        serde_json::from_str(include_str!("locales/zh-TW.json")).unwrap();
    let i18n_en = I18n::new(DesktopLocale::English);
    let i18n_tw = I18n::new(DesktopLocale::TraditionalChinese);
    for key in KEYS {
        let en_val = en
            .get(key)
            .and_then(serde_json::Value::as_str)
            .unwrap_or_else(|| panic!("missing en.json key: {key}"));
        let tw_val = tw
            .get(key)
            .and_then(serde_json::Value::as_str)
            .unwrap_or_else(|| panic!("missing zh-TW.json key: {key}"));
        assert!(!en_val.trim().is_empty(), "empty en.json translation: {key}");
        assert!(!tw_val.trim().is_empty(), "empty zh-TW.json translation: {key}");
        assert_eq!(i18n_en.__(key), en_val);
        assert_eq!(i18n_tw.__(key), tw_val);
    }
}

#[test]
fn desktop_gettext_catalog_covers_visual_material_and_icon_keys() {
    const KEYS: [&str; 60] = [
        "视觉质感与性能",
        "渲染质量",
        "极致玻璃",
        "平衡流畅",
        "降低透明度",
        "窗口原生毛玻璃",
        "跟随主题",
        "开启系统毛玻璃",
        "关闭",
        "当前平台不支持系统原生毛玻璃，已自动回退为应用内预模糊玻璃",
        "输入舱微光氛围",
        "开启悬浮输入舱星尘微光与受光高光效果；低配设备可关闭以节省 GPU",
        "玻璃与光影",
        "图标定制",
        "壁纸与融合贴图",
        "玻璃材质风格",
        "纯色实底",
        "经典磨砂",
        "液态玻璃",
        "黑曜石玻璃",
        "模糊半径",
        "顶边高光强度",
        "发丝分割线透明度",
        "微光氛围",
        "无微光",
        "克制微晕",
        "冰霜星尘",
        "极光呼吸",
        "窗口背景穿透",
        "系统毛玻璃",
        "云母 Mica",
        "亚克力 Acrylic",
        "界面密度",
        "极简留白",
        "均衡",
        "紧凑",
        "侧边栏透明度",
        "顶栏透明度",
        "弹窗透明度",
        "侧边栏渐隐高度",
        "侧边栏融合底图",
        "输入舱冰霜纹理",
        "图标风格族",
        "线条粗细",
        "细线",
        "常规",
        "加粗",
        "图标着色模式",
        "单色克制",
        "主题强调色",
        "玻璃自适应",
        "搜索内置图标",
        "上传自定义 SVG",
        "恢复默认图标",
        "自定义图标槽位",
        "已覆盖",
        "使用主题默认",
        "无效的 SVG 图标文件",
        "黑曜石玻璃 Obsidian Glass",
        "凝脂瓷白 Porcelain Glass",
    ];
    let en: serde_json::Map<String, serde_json::Value> =
        serde_json::from_str(include_str!("locales/en.json")).unwrap();
    let tw: serde_json::Map<String, serde_json::Value> =
        serde_json::from_str(include_str!("locales/zh-TW.json")).unwrap();
    let i18n_en = I18n::new(DesktopLocale::English);
    let i18n_tw = I18n::new(DesktopLocale::TraditionalChinese);
    for key in KEYS {
        let en_val = en
            .get(key)
            .and_then(serde_json::Value::as_str)
            .unwrap_or_else(|| panic!("missing en.json key: {key}"));
        let tw_val = tw
            .get(key)
            .and_then(serde_json::Value::as_str)
            .unwrap_or_else(|| panic!("missing zh-TW.json key: {key}"));
        assert!(!en_val.trim().is_empty(), "empty en.json translation: {key}");
        assert!(!tw_val.trim().is_empty(), "empty zh-TW.json translation: {key}");
        assert_eq!(i18n_en.__(key), en_val);
        assert_eq!(i18n_tw.__(key), tw_val);
    }
}

#[test]
fn desktop_gettext_catalog_covers_classic_and_game_skin_keys() {
    const KEYS: [&str; 22] = [
        "Windows XP 经典版",
        "Windows XP 经典怀旧灰",
        "穿越火线",
        "穿越火线 运输激战",
        "QQ飞车",
        "QQ飞车 十一城漂移",
        "极品飞车",
        "极品飞车 热力追踪 · 白昼",
        "极品飞车 热力追踪 · 雨夜",
        "战地之王",
        "战地之王 钢铁防线",
        "王者荣耀 王者峡谷",
        "王者荣耀 暗夜主宰",
        "dota1 远古遗迹",
        "dota1 冰封王座",
        "Dota 2 辉夜地图",
        "Dota 2 夜魇圣战",
        "劲舞团",
        "劲舞团 天台斗舞",
        "劲舞团 午夜对决",
        "QQ炫舞",
        "QQ炫舞 浪漫舞台",
        "反恐精英 CS",
        "反恐精英 炙热沙城",
        "千千静听",
        "千千静听 经典频谱",
    ];
    let en: serde_json::Map<String, serde_json::Value> =
        serde_json::from_str(include_str!("locales/en.json")).unwrap();
    let tw: serde_json::Map<String, serde_json::Value> =
        serde_json::from_str(include_str!("locales/zh-TW.json")).unwrap();
    let i18n_en = I18n::new(DesktopLocale::English);
    let i18n_tw = I18n::new(DesktopLocale::TraditionalChinese);
    for key in KEYS {
        let en_val = en
            .get(key)
            .and_then(serde_json::Value::as_str)
            .unwrap_or_else(|| panic!("missing en.json key: {key}"));
        let tw_val = tw
            .get(key)
            .and_then(serde_json::Value::as_str)
            .unwrap_or_else(|| panic!("missing zh-TW.json key: {key}"));
        assert!(!en_val.trim().is_empty(), "empty en.json translation: {key}");
        assert!(!tw_val.trim().is_empty(), "empty zh-TW.json translation: {key}");
        assert_eq!(i18n_en.__(key), en_val);
        assert_eq!(i18n_tw.__(key), tw_val);
    }
}
