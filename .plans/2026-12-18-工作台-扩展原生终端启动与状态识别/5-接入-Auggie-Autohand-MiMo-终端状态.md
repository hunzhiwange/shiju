# 任务 5: 接入 Auggie、Autohand、MiMo Code 终端状态

先阅读并遵守 [公共执行规则](plan.md)，再执行本任务。

批次：【批次 2】 依赖：批次 1

状态：未开始

目的：基于本机已安装产物核查并实现 `"auggie"`（Auggie CLI）、`"autohand"`（Autohand Code）与 `"mimo-code"`（小米 MiMo Code）三款扩展原生 CLI 的分层状态识别。

来源任务：无

预计会话范围：仅修改 `activity/auggie_autohand_mimo.rs` 并新建独立单测 `activity/auggie_autohand_mimo_tests.rs`，与同批次其余任务零文件冲突。

## 文件

- 新建：
  - `crates/libs/app-launch/src/workbench_pty/activity/auggie_autohand_mimo_tests.rs`
- 修改：
  - `crates/libs/app-launch/src/workbench_pty/activity/auggie_autohand_mimo.rs`
- 测试：
  - `crates/libs/app-launch/src/workbench_pty/activity/auggie_autohand_mimo_tests.rs`

## 上下文

本机已安装三款 Node CLI：`auggie`（`/opt/homebrew/lib/node_modules/@augmentcode/auggie`）、`autohand`（`/opt/homebrew/lib/node_modules/autohand-cli`）、`mimo`（`/opt/homebrew/Cellar/node/*/lib/node_modules/@mimo-ai/cli`，`AppId::MiMoCode` 键为 `"mimo-code"`，必须与 MiniMax `"mcode"` 严格隔离）。

## 专属约束

只在 `auggie_autohand_mimo.rs` 内部通过 `#[cfg(test)] #[path = "auggie_autohand_mimo_tests.rs"] mod tests;` 挂载单测，不修改 `activity.rs`、`osc.rs`、`mcode_dsh.rs` 或 `launch.rs`。必须验证 `"mimo-code"` 的终端帧传入 `"mcode"` 仍返回 `None`，绝不交叉污染。若核查发现某款支持无侵入环境变量开启原生 OSC 状态上报（如 `pi-tui` 系或自有开关），记录在模块顶部注释交由任务 9 接线。

## 测试计划

- 行为：`program_status` 对 `"auggie"`、`"autohand"`、`"mimo-code"` 准确识别经实证的 `Working`、`Blocked`、`Idle` 状态，排除正文同名文本，且与 `"mcode"`、`"shell"` 严格隔离。
- 失败验证测试：`crates/libs/app-launch/src/workbench_pty/activity/auggie_autohand_mimo_tests.rs` 中的 `cli_workbench_activity_auggie_autohand_and_mimo_live_turns`
- 失败验证命令：`python3 scripts/cargo_slot.py cargo test -j 1 -p app-launch --lib cli_workbench_activity_auggie_autohand_and_mimo_live_turns`
- 预期失败原因：`auggie_autohand_mimo.rs` 初始桩函数恒返回 `None`，三款产品的活跃轮次帧均无法识别。
- 通过验证命令：`python3 scripts/cargo_slot.py cargo test -j 1 -p app-launch --lib cli_workbench_activity_auggie_autohand_and_mimo_live_turns`
- 开发验证：`python3 scripts/cargo_slot.py cargo test -j 1 -p app-launch --lib cli_workbench_activity_auggie_autohand_and_mimo_`
- 任务内验收：三款产品分别具备两轮完整交互流转、窄屏重绘、纯 OSC 零 `vt100::Parser` 分配、正文干扰反例及 `"mimo-code"` vs `"mcode"` 双向隔离断言。
- 统一回归：任务 9 补齐环境变量接线（如有）并执行网关 46 项身份跨层回归。
- 模拟策略：使用真实 `WorkbenchPty` 回放从本机三个 npm 包源码中核实的脱敏 ANSI/OSC 序列，不启动真实网络请求。

## 步骤

1. 核查本机 `@augmentcode/auggie`、`autohand-cli` 与 `@mimo-ai/cli` 的打包源码，确认各自是否发送 `OSC 7501`（如 `app=mimo` / `app=mimo-code` / `app=auggie` / `app=autohand`）、`OSC 9;4`、`OSC 0/2` 标题，以及底部工作 spinner/中断提示栏、工具审批/提问对话框与空闲输入框的真实结构。
2. 在 `auggie_autohand_mimo.rs` 末尾挂载 `#[cfg(test)] #[path = "auggie_autohand_mimo_tests.rs"] mod tests;`，先编写失败测试 `cli_workbench_activity_auggie_autohand_and_mimo_live_turns`。
3. 分别实现 `"auggie"`、`"autohand"`、`"mimo-code"` 的分层状态判定：
   - 优先消费 `snapshot.osc7501()`（兼容 `"mimo-code"` 与 `"mimo"`）及已证实的协议/状态标题；
   - 在存在可见终端字节时按需检查有界底部区域，按 `Blocked`（权限审批/提问确认/登录信任框）→ `Working`（底部活跃轮次指示与中断提示）→ `Idle`（底部就绪输入框）顺序判定，模糊画面返回 `None`。
4. 补充正文同名提示反例、窗口缩窄、纯 OSC 零分配与 `"mcode"` 隔离测试，在模块顶部注释记录核查版本与启动环境变量结论。

## 验证

- 运行：`python3 scripts/cargo_slot.py cargo test -j 1 -p app-launch --lib cli_workbench_activity_auggie_autohand_and_mimo_`
- 预期：三款产品的正向轮次、反例与 `"mcode"` 隔离测试全部通过，失败数为 0。
- 所需证据：记录槽位号、双缓存目录绝对路径、三款产品核查版本与源码依据、失败与通过验证输出、有效测试数及任务 9 环境变量结论。
