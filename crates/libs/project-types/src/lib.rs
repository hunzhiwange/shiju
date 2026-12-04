//! 项目元信息与更新输入契约。

mod project;
mod work_properties;

pub use project::*;
pub use work_properties::*;

mod error;
pub use error::Error;
mod access;
pub use access::*;
