// 验证任务看板消息测试模块已接入编译路径。

#[test]
fn test_module_is_wired() {
    let module = std::hint::black_box(module_path!());

    assert!(module.ends_with("message_tests"));
}
