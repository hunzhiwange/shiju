// 验证任务看板顶层测试集合已纳入编译路径。

#[test]
fn test_module_is_wired() {
    let module = std::hint::black_box(module_path!());

    assert!(module.ends_with("task_board_tests"));
}
