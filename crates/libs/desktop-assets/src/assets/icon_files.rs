use super::Icon;
use iced::widget::svg;
use std::collections::HashMap;

/// 根据文件名的扩展名选择图标，匹配时忽略大小写。
pub fn file_icon_for(name: &str) -> Icon {
    let lower = name.to_ascii_lowercase();
    match lower.rsplit_once('.').map(|(_, extension)| extension) {
        Some("rs") => Icon::Rust,
        Some("ts" | "tsx" | "mts" | "cts") => Icon::Typescript,
        Some("js" | "jsx" | "mjs" | "cjs") => Icon::Javascript,
        Some("json") => Icon::Json,
        Some("toml") => Icon::Toml,
        Some("yaml" | "yml") => Icon::Yaml,
        Some("md") => Icon::Markdown,
        Some("html" | "htm") => Icon::Html,
        Some("css") => Icon::Css,
        Some("py" | "pyi") => Icon::Python,
        Some("go") => Icon::Go,
        Some("c" | "h") => Icon::C,
        Some("cpp" | "cc" | "cxx" | "hpp" | "hh" | "hxx") => Icon::Cpp,
        Some("cs") => Icon::CSharp,
        Some("java") => Icon::Java,
        Some("kt" | "kts") => Icon::Kotlin,
        Some("swift") => Icon::Swift,
        Some("rb") => Icon::Ruby,
        Some("php") => Icon::Php,
        Some("lua") => Icon::Lua,
        Some("sql") => Icon::Sql,
        Some("sh" | "bash" | "zsh" | "fish") => Icon::Console,
        _ if matches!(
            lower.rsplit('.').next(),
            Some("png" | "jpg" | "jpeg" | "gif" | "bmp" | "webp" | "svg")
        ) => Icon::Image,
        _ => Icon::Document,
    }
}

pub(super) fn register_icons(m: &mut HashMap<Icon, svg::Handle>) {
    // === 文件类型图标 ===

    // Rust 语言文件图标
    m.insert(
        Icon::Rust,
        svg::Handle::from_memory(include_bytes!("../../../../../assets/icons/file-types/rust.svg")),
    );

    // TypeScript 语言文件图标
    m.insert(
        Icon::Typescript,
        svg::Handle::from_memory(include_bytes!(
            "../../../../../assets/icons/file-types/typescript.svg"
        )),
    );

    // JavaScript 语言文件图标
    m.insert(
        Icon::Javascript,
        svg::Handle::from_memory(include_bytes!(
            "../../../../../assets/icons/file-types/javascript.svg"
        )),
    );

    // JSON 文件图标
    m.insert(
        Icon::Json,
        svg::Handle::from_memory(include_bytes!("../../../../../assets/icons/file-types/json.svg")),
    );

    // TOML 配置文件图标
    m.insert(
        Icon::Toml,
        svg::Handle::from_memory(include_bytes!("../../../../../assets/icons/file-types/toml.svg")),
    );

    // YAML 配置文件图标
    m.insert(
        Icon::Yaml,
        svg::Handle::from_memory(include_bytes!("../../../../../assets/icons/file-types/yaml.svg")),
    );

    // Markdown 文件图标
    m.insert(
        Icon::Markdown,
        svg::Handle::from_memory(include_bytes!(
            "../../../../../assets/icons/file-types/markdown.svg"
        )),
    );

    // HTML 文件图标
    m.insert(
        Icon::Html,
        svg::Handle::from_memory(include_bytes!("../../../../../assets/icons/file-types/html.svg")),
    );

    // CSS 样式文件图标
    m.insert(
        Icon::Css,
        svg::Handle::from_memory(include_bytes!("../../../../../assets/icons/file-types/css.svg")),
    );

    // Python 语言文件图标
    m.insert(
        Icon::Python,
        svg::Handle::from_memory(include_bytes!(
            "../../../../../assets/icons/file-types/python.svg"
        )),
    );

    // Go 语言文件图标
    m.insert(
        Icon::Go,
        svg::Handle::from_memory(include_bytes!("../../../../../assets/icons/file-types/go.svg")),
    );

    let language_icons: &[(Icon, &[u8])] = &[
        (Icon::C, include_bytes!("../../../../../assets/icons/file-types/c.svg")),
        (Icon::Cpp, include_bytes!("../../../../../assets/icons/file-types/cpp.svg")),
        (Icon::CSharp, include_bytes!("../../../../../assets/icons/file-types/csharp.svg")),
        (Icon::Java, include_bytes!("../../../../../assets/icons/file-types/java.svg")),
        (Icon::Kotlin, include_bytes!("../../../../../assets/icons/file-types/kotlin.svg")),
        (Icon::Swift, include_bytes!("../../../../../assets/icons/file-types/swift.svg")),
        (Icon::Ruby, include_bytes!("../../../../../assets/icons/file-types/ruby.svg")),
        (Icon::Php, include_bytes!("../../../../../assets/icons/file-types/php.svg")),
        (Icon::Lua, include_bytes!("../../../../../assets/icons/file-types/lua.svg")),
        (Icon::Sql, include_bytes!("../../../../../assets/icons/file-types/database.svg")),
    ];
    for &(icon, asset) in language_icons {
        m.insert(icon, svg::Handle::from_memory(asset));
    }

    // 控制台图标
    m.insert(
        Icon::Console,
        svg::Handle::from_memory(include_bytes!(
            "../../../../../assets/icons/file-types/console.svg"
        )),
    );

    // 文档图标
    m.insert(
        Icon::Document,
        svg::Handle::from_memory(include_bytes!(
            "../../../../../assets/icons/file-types/document.svg"
        )),
    );

    // 二维码图标
    m.insert(
        Icon::QrCode,
        svg::Handle::from_memory(include_bytes!(
            "../../../../../assets/icons/bootstrap/qr-code.svg"
        )),
    );

    // 剪刀/剪切图标
    m.insert(
        Icon::Scissors,
        svg::Handle::from_memory(include_bytes!(
            "../../../../../assets/icons/bootstrap/scissors.svg"
        )),
    );

    // 复制图标
    m.insert(
        Icon::Copy,
        svg::Handle::from_memory(include_bytes!("../../../../../assets/icons/bootstrap/copy.svg")),
    );
}
#[cfg(test)]
#[path = "icon_files_tests.rs"]
mod icon_files_tests;
