# 任务 4｜验证 Linux 非交互启动与子进程回收

先阅读并遵守 [公共执行规则](plan.md)，再执行本任务。

批次：【批次 1】　依赖：无

状态：未开始

目的：保证 Linux 网关可靠解析命令并回收自己启动的进程。

来源：shell_command::resolve_executable、AcpClient::spawn_child 和 process_signals

会话范围：覆盖共享命令环境与子进程所有权。逐供应商的 argv 和定制沙箱由对应任务完成。

## 文件

- 独占 `crates/libs/shell-command/src/{environment.rs,tests.rs}` 与 `crates/libs/acp-client/src/client/{process.rs,process_tests.rs,process_signals.rs,process_signals_tests.rs}` 的共享逻辑。已有专用 VT Code 沙箱段落留给任务 46。
- 读取 `crates/libs/acp-owner-process/src/queue_owner_process.rs` 及 `docs/shiju/ACP-对外接入.md` 以对照生命周期，保留宿主现有所有权规则。

## 步骤

1. 验证登录 shell 与非交互桌面/服务启动环境的 PATH、XDG 用户目录、Node/Python shim、含空格或中文目录、权限位、缺命令与失效链接。仅传递允许的环境参数。需要变更则修复已有进程或命令解析层。
2. 用真实短生命周期子进程覆盖取消、EOF、崩溃、无视 TERM 和已重挂父进程。根据会话、PID 与进程组收回拥有的 CLI/MCP/中继，核对无归属的对照进程仍存活。验证 IPC 句柄和临时目录回收，以及两会话各自续轮。

## 测试计划

- 前后运行 `python3 scripts/cargo_slot.py cargo test -j 1 -p shell-command --lib acp_linux_noninteractive_` 和 `python3 scripts/cargo_slot.py cargo test -j 1 -p acp-client --lib acp_linux_process_cleanup_`。新增用例从缺 PATH、错误 PGID 或残留复现出发。现有代码正确的情况保留其通过证据。
- 对照 `python3 scripts/cargo_slot.py cargo test -j 1 -p acp-client --lib acp_platform_process_cleanup_excludes_unrelated_process_group` 至少一条有效用例。提交记录真实进程终止、旁路进程存活及检测时限。
