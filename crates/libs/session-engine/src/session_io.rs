use session_info::{Info, Error};
use std::future::Future;
use permission_runtime::next as permission_next;
#[derive(Debug, Clone, Default)]
pub struct CreateInput {
    pub parent_id: Option<String>,
    pub title: Option<String>,
    pub directory: String,
    pub permission: Option<permission_next::Ruleset>,
}


pub trait SessionIo: Send + Sync + 'static {
    fn home() -> std::path::PathBuf;
    fn get(id: &str) -> impl Future<Output=Result<Info,Error>> + Send;
    fn get_any(id: &str) -> impl Future<Output=Result<Info,Error>> + Send;
    fn update(id: &str, f: impl FnOnce(&mut Info) + Send) -> impl Future<Output=Result<Info,Error>> + Send;
    fn create_next(input: CreateInput) -> impl Future<Output=Result<Info,Error>> + Send;
    #[cfg(not(target_arch="wasm32"))]
    fn reserve_next(input: CreateInput) -> impl Future<Output=Result<Info,Error>> + Send;
    #[cfg(not(target_arch="wasm32"))]
    fn reserve_visible_task(input: CreateInput) -> impl Future<Output=Result<Info,Error>> + Send;
    fn children_including_pending(id: &str) -> impl Future<Output=Result<Vec<Info>,Error>> + Send;
}
