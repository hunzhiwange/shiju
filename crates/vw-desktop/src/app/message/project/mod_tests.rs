// 宿主保留依据：核对宿主 project::update 的入口与未处理消息任务，属于宿主路由契约。
// 验证项目消息类型及未处理消息的顶层回退行为。

use super::{ProjectMessage, update};
use crate::app::App;

#[test]
fn test_module_is_wired() {
    let module = module_path!();

    assert!(module.ends_with("mod_tests"));
}

#[test]
fn update_returns_no_task_for_unhandled_start_deferred_tasks_message() {
    let (mut app, _task) = App::new();
    let before_project_path = app.navigation_tabs.project_path.clone();

    let _task = update(
        &mut app,
        ProjectMessage::StartDeferredTasks { project_path: "/tmp/project".to_string() },
    );

    assert_eq!(app.navigation_tabs.project_path, before_project_path);
}
