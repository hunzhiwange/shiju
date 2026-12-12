use std::time::Duration;

pub(crate) const FEISHU_BASE_URL: &str = "https://open.feishu.cn/open-apis";

pub(crate) const FEISHU_WS_BASE_URL: &str = "https://open.feishu.cn";

pub(crate) const LARK_ACK_REACTIONS_ZH_CN: &[&str] =
    &["OK", "JIAYI", "APPLAUSE", "THUMBSUP", "MUSCLE", "SMILE", "DONE"];

pub(crate) const LARK_ACK_REACTIONS_ZH_TW: &[&str] =
    &["OK", "JIAYI", "APPLAUSE", "THUMBSUP", "FINGERHEART", "SMILE", "DONE"];

pub(crate) const LARK_ACK_REACTIONS_EN: &[&str] =
    &["OK", "THUMBSUP", "THANKS", "MUSCLE", "FINGERHEART", "APPLAUSE", "SMILE", "DONE"];

pub(crate) const LARK_ACK_REACTIONS_JA: &[&str] =
    &["OK", "THUMBSUP", "THANKS", "MUSCLE", "FINGERHEART", "APPLAUSE", "SMILE", "DONE"];

pub(crate) const WS_HEARTBEAT_TIMEOUT: Duration = Duration::from_secs(300);

pub(crate) const LARK_TOKEN_REFRESH_SKEW: Duration = Duration::from_secs(120);

pub(crate) const LARK_DEFAULT_TOKEN_TTL: Duration = Duration::from_secs(7200);

pub(crate) const LARK_INVALID_ACCESS_TOKEN_CODE: i64 = 99_991_663;

pub(crate) const LARK_IMAGE_DOWNLOAD_FALLBACK_TEXT: &str =
    "[Image message received but could not be downloaded]";

#[cfg(test)]
#[path = "constants_tests.rs"]
mod constants_tests;
