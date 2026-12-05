//! 运行时通用工具的兼容导出；实现由各独立领域库持有。

pub use agent_async::{abort, eventloop, lock, queue, task_set, timeout};
pub use agent_context::{context, defer, r#fn, iife, lazy, proxied, scrap};
pub use agent_text::{color, keybind, token, wildcard};

pub use agent_util::archive as archive;
pub use agent_util::filesystem as filesystem;
pub use agent_util::format as format;
pub use agent_util::locale as locale;
pub use agent_log as log;
pub use agent_util::rpc as rpc;
pub use agent_async::signal as signal;

pub use agent_util::{spawn, truncate_with_ellipsis, floor_utf8_char_boundary, MaybeSet};
