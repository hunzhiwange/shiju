//! 本地供应商 API 密钥存储入口。
//!
//! 本模块封装本地认证存储路径解析，并把共享认证模型暴露给 agent
//! 运行时。公开函数只读写认证仓库，不记录或打印令牌内容。

pub use auth_types::{ApiInfo, Info, OAUTH_DUMMY_KEY};

use agent_paths as global;
use std::collections::HashMap;
use std::path::PathBuf;

/// 解析认证信息文件路径。
///
/// 路径由全局 home/data 目录派生，保持认证文件和运行时状态目录一致。
fn filepath() -> PathBuf {
    let paths = global::paths();
    auth_file_store::resolve_filepath(&paths.home, &paths.data)
}

#[cfg(test)]
#[path = "mod_tests.rs"]
mod mod_tests;

/// 读取指定 provider 的认证信息。
///
/// # 参数
///
/// - `provider_id`: provider 的稳定标识，例如模型供应商或集成名称。
///
/// # 返回值
///
/// 找到时返回认证信息；不存在或读取失败时返回 `None`，具体语义由共享
/// 存储层保持兼容。
pub fn get(provider_id: &str) -> Option<Info> {
    auth_file_store::get_from(&filepath(), provider_id)
}

/// 读取全部认证信息。
///
/// # 返回值
///
/// 返回以 provider id 为 key 的认证信息映射。该函数不暴露额外权限，
/// 只读取共享认证存储层已经保存的数据。
pub fn all() -> HashMap<String, Info> {
    auth_file_store::all_from(&filepath())
}

/// 写入指定 provider 的认证信息。
///
/// # 参数
///
/// - `key`: provider 的稳定标识。
/// - `info`: 要保存的认证信息。
///
/// # 错误处理
///
/// 文件创建、写入或序列化失败时返回底层 `std::io::Error`。
pub fn set(key: &str, info: &Info) -> Result<(), std::io::Error> {
    auth_file_store::set_to(&filepath(), key, info)
}

/// 删除指定 provider 的认证信息。
///
/// # 参数
///
/// - `key`: provider 的稳定标识。
///
/// # 错误处理
///
/// 删除或写回认证存储失败时返回底层 `std::io::Error`。
pub fn remove(key: &str) -> Result<(), std::io::Error> {
    auth_file_store::remove_from(&filepath(), key)
}
