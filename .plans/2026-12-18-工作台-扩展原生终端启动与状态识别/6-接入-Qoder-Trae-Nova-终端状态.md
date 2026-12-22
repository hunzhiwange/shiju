# 任务 6: 接入 Qoder、TRAE、Nova 终端状态

先阅读并遵守 [公共执行规则](plan.md)，再执行本任务。

批次：【批次 2】 依赖：批次 1

状态：未开始

目的：基于本机已安装产物核查并实现 `"qoder"`（Qoder CLI）、`"trae"`（TRAE CLI，`traecli`）与 `"nova"`（Nova CLI）三款扩展原生 CLI 的分层状态识别。

来源任务：无

预计会话范围：仅修改 `activity/qoder_trae_nova.rs` 并新建独立单测 `activity/qoder_trae_nova_tests.rs`，与同批次其余任务零文件冲突。

## 文件

- 新建：
  - `crates/libs/app-launch/src/workbench_pty/activity/qoder_trae_nova_tests.rs`
- 修改：
  - `crates/libs/app-launch/src/workbench_pty/activity/qoder_trae_nova.rs`
- 测试：
  - `crates/libs/app-launch/src/workbench_pty/activity/qoder_trae_nova_tests.rs`

## 上下文

本机已安装三款产品：`qoder`（`/opt/homebrew/lib/node_modules/@qoder-ai/qodercli`）、`traecli`（`~/.local/share/trae-cli/trae-cli`，`AppId::Trae` 键为 `"trae"`）、`nova`（`/opt/homebrew/lib/node_modules/@compass-ai/nova`）。

## 专属约束

只在 `qoder_trae_nova.rs` 内部通过 `#[cfg(test)] #[path = "qoder_trae_nova_tests.rs"] mod tests;` 挂载单测，不修改 `activity.rs`、`osc.rs` 或 `launch.rs`。所有信号必须源自本机包源码或二进制实查；若某款二进制经实查在某子状态无稳定屏幕边界，按实证仅实现可确证状态并记录清晰注释，严禁硬凑伪规则。发现无侵入状态上报环境变量时记录在模块顶部注释供任务 9 接线。

## 测试计划

- 行为：`program_status` 对 `"qoder"`、`"trae"`、`"nova"` 基于已核实的协议/标题/有界底栏准确输出 `Working`、`Blocked`、`Idle`，且不受正文引用或跨应用序列干扰。
- 失败验证测试：`crates/libs/app-launch/src/workbench_pty/activity/qoder_trae_nova_tests.rs` 中的 `cli_workbench_activity_qoder_trae_and_nova_live_turns`
- 失败验证命令：`python3 scripts/cargo_slot.py cargo test -j 1 -p app-launch --lib cli_workbench_activity_qoder_trae_and_nova_live_turns`
- 预期失败原因：`qoder_trae_nova.rs` 初始桩函数恒返回 `None`，无法识别三款产品的协议或 TUI 活动帧。
- 通过验证命令：`python3 scripts/cargo_slot.py cargo test -j 1 -p app-launch --lib cli_workbench_activity_qoder_trae_and_nova_live_turns`
- 开发验证：`python3 scripts/cargo_slot.py cargo test -j 1 -p app-launch --lib cli_workbench_activity_qoder_trae_and_nova_`
- 任务内验收：三款产品各自覆盖已证实状态的完整流转、窄屏折行、纯 OSC 零 `vt100::Parser` 分配、正文同名提示反例与跨 `app_id` 隔离。
- 统一回归：任务 9 汇总环境变量接线并执行网关 46 项身份跨层回归。
- 模拟策略：使用真实 `WorkbenchPty` 回放实查脱敏后的控制序列与终端网格帧，不访问外部网络。

## 步骤

1. 核查本机 `@qoder-ai/qodercli`、`~/.local/share/trae-cli/trae-cli`（及同目录资源）与 `@compass-ai/nova` 源码/产物，确认三者在交互终端下的 `OSC 7501`、`OSC 9;4`、`OSC 0/2` 标题及底部工作指示、审批/提问面板与输入提示栏格式。
2. 在 `qoder_trae_nova.rs` 末尾挂载 `#[cfg(test)] #[path = "qoder_trae_nova_tests.rs"] mod tests;`，先编写失败测试 `cli_workbench_activity_qoder_trae_and_nova_live_turns`。
3. 分别实现 `"qoder"`、`"trae"`、`"nova"` 的分层判定：
   - 优先消费 `snapshot.osc7501()`（兼容 `"trae"` 与 `"traecli"` 别名）及经证实的 `OSC 9;4` / 状态标题；
   - 在有可见屏幕字节时按需读取底部有界区域，识别活跃审批/提问阻塞面板（`Blocked`）、底部执行与取消提示栏（`Working`）及空闲输入区（`Idle`）。
4. 补充重绘、窗口缩窄、正文干扰反例、纯 OSC 零分配与跨应用隔离单测，并在文件顶部注释记录各产品版本、信号依据与启动环境变量结论。

## 验证

- 运行：`python3 scripts/cargo_slot.py cargo test -j 1 -p app-launch --lib cli_workbench_activity_qoder_trae_and_nova_`
- 预期：三款产品的正向流转与反例隔离测试全部通过，失败数为 0。
- 所需证据：记录槽位号、双缓存目录绝对路径、三款产品核查版本与信号来源、失败与通过验证输出、有效测试数及任务 9 环境变量结论。
