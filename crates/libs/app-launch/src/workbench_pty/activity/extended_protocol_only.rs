//! 在 app-discovery 搜索目录和 /Applications 未发现以下 CLI 的安装入口。
//! npm、bun、pnpm 缓存中未找到可核实的 aionrs、codebuddy、cortex-code、goose、
//! harn、junie、kilocode、kiro、poolside、snow、stakpak、vibe、vtcode 包源码。
//! 以下 npm 缓存未见可确认身份的状态协议，通用标题和进度不能归属到根代理。
//! amp (package/dist/main.js)
//! /Users/xiangmin/.npm/_cacache/content-v2/sha512/f8/36/3cbb3870abb8bd0654b07d3c080da3d7e9476c4e870e8dd3f6ba77f74ce1243bc595eaf3f923fc589252470ab7325fbc0c521c302c9082547fb05f802f9d
//! iflow (package/bundle/iflow.js)
//! /Users/xiangmin/.npm/_cacache/content-v2/sha512/70/e4/0d2d72408ea70aaba5d0a71e3b11457ca1c639b1d2d78b2ecc7c99be6f59a24653099ab42fb9e4fbe70d61f54ab3ae514f8a8d9596e4f16cb441a11fd004
//! qwen (package/chunks/chunk-6TO5PHBA.js)
//! /Users/xiangmin/.npm/_cacache/content-v2/sha512/b1/11/56c266a4a6f1776d605f1b533f8a3a191b987c631b34202e1c5d93f77492f211b6d31c8b72873332486e28e02ccb18521fa1f02bba6990268ff172083079
//! sigit
//! /Users/xiangmin/.npm/_npx/408adfda2b08a385/node_modules/@smbcloud/sigit/lib/index.js
//! 仅透传同身份根级 OSC 7501。任务 9 无需注入未经证实的环境变量。

use super::{Osc7501State, ProgramStatus, Snapshot};

pub(super) fn detect(app_id: &str, snapshot: &Snapshot<'_>) -> Option<ProgramStatus> {
    match app_id {
        "aionrs" | "amp" | "codebuddy" | "cortex-code" | "goose" | "harn" | "iflow" | "junie"
        | "kilocode" | "kiro" | "poolside" | "qwen" | "sigit" | "snow" | "stakpak" | "vibe"
        | "vtcode" => snapshot.osc7501().and_then(Osc7501State::status),
        _ => None,
    }
}

#[cfg(test)]
#[path = "extended_protocol_only_tests.rs"]
mod tests;
