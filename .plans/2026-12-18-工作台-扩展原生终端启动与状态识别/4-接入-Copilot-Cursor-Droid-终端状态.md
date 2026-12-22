# 任务 4: 接入 Copilot、Cursor、Factory Droid 终端状态

先阅读并遵守 [公共执行规则](plan.md)，再执行本任务。

批次：【批次 2】 依赖：批次 1

状态：未开始

目的：基于本机已安装产物核查并实现 `"copilot"`（GitHub Copilot CLI）、`"cursor"`（`cursor-agent`）与 `"droid"`（Factory Droid）三款扩展原生 CLI 的分层状态识别。

来源任务：无

预计会话范围：仅修改 `activity/copilot_cursor_droid.rs` 并新建独立单测 `activity/copilot_cursor_droid_tests.rs`，与同批次其余任务零文件冲突。

## 文件

- 新建：
  - `crates/libs/app-launch/src/workbench_pty/activity/copilot_cursor_droid_tests.rs`
- 修改：
  - `crates/libs/app-launch/src/workbench_pty/activity/copilot_cursor_droid.rs`
- 测试：
  - `crates/libs/app-launch/src/workbench_pty/activity/copilot_cursor_droid_tests.rs`

## 上下文

本机已安装三款产品：`copilot`（`/opt/homebrew/lib/node_modules/@github/copilot`）、`cursor-agent`（`~/.local/share/cursor-agent/versions/`，`AppId::Cursor` 键为 `"cursor"`）、`droid`（`~/.local/bin/droid`，`AppId::Droid` 键为 `"droid"`）。工作台扩展 CLI 默认不注入免审批参数，工具审批与提问面板在交互终端中均可正常触发。

## 专属约束

只在 `copilot_cursor_droid.rs` 内部通过 `#[cfg(test)] #[path = "copilot_cursor_droid_tests.rs"] mod tests;` 挂载单测，不修改 `activity.rs`、`osc.rs` 或 `launch.rs`。所有匹配锚点必须来自本机真实包产物/二进制字符串或解包前端bundle实查，禁止凭其他产品盲猜；若发现某款支持无侵入环境变量开启原生 OSC 状态上报，记录在模块顶部注释交由任务 9 接线。

## 测试计划

- 行为：`program_status` 对 `"copilot"`、`"cursor"`、`"droid"` 准确识别经实证的 `Working`、`Blocked`、`Idle` 状态，忽略正文引用干扰且不与 `"shell"` 或其他应用串台。
- 失败验证测试：`crates/libs/app-launch/src/workbench_pty/activity/copilot_cursor_droid_tests.rs` 中的 `cli_workbench_activity_copilot_cursor_and_droid_live_turns`
- 失败验证命令：`python3 scripts/cargo_slot.py cargo test -j 1 -p app-launch --lib cli_workbench_activity_copilot_cursor_and_droid_live_turns`
- 预期失败原因：`copilot_cursor_droid.rs` 初始桩函数恒返回 `None`，三款产品的活跃轮次帧断言失败。
- 通过验证命令：`python3 scripts/cargo_slot.py cargo test -j 1 -p app-launch --lib cli_workbench_activity_copilot_cursor_and_droid_live_turns`
- 开发验证：`python3 scripts/cargo_slot.py cargo test -j 1 -p app-launch --lib cli_workbench_activity_copilot_cursor_and_droid_`
- 任务内验收：三款产品分别覆盖完整轮次流转（空闲 → 工作 → 审批/提问等待 → 继续工作 → 空闲）、窄屏换行、纯 OSC 零 `vt100::Parser` 分配、正文同名提示反例及跨 `app_id` 隔离。
- 统一回归：任务 9 补齐环境变量接线（如有）并执行网关 46 项身份矩阵回归。
- 模拟策略：使用真实 `WorkbenchPty` 回放从本机安装包提取的真实脱敏控制序列与底部网格帧，不发起外部网络请求。

## 步骤

1. 核查本机 `/opt/homebrew/lib/node_modules/@github/copilot`、`~/.local/share/cursor-agent/versions/*` 与 `~/.local/bin/droid` 的包源码或内嵌 TUI bundle，提取各自关于 `OSC 7501`、`OSC 9;4`、`OSC 0/2` 标题、底部运行指示行、工具权限确认/提问选择框及空闲输入框的真实渲染结构。
2. 在 `copilot_cursor_droid.rs` 末尾挂载 `#[cfg(test)] #[path = "copilot_cursor_droid_tests.rs"] mod tests;`，基于核查样本先编写失败测试 `cli_workbench_activity_copilot_cursor_and_droid_live_turns`。
3. 分别实现 `"copilot"`、`"cursor"`、`"droid"` 分层判定：
   - 优先消费对应身份的 `snapshot.osc7501()`（兼容 `"cursor"` 与 `"cursor-agent"` 别名）及经源码证实的 `OSC 9;4` / 动态状态标题；
   - 仅当 `snapshot.has_visible_output()`（或存在非 OSC 可见字节）时按需读取有界底部行，区分当前活跃权限确认/用户提问/登录信任弹窗（`Blocked`）、底部活跃执行/中断状态栏（`Working`）与就绪输入区（`Idle`）；模糊滚屏或普通菜单保持 `None`。
4. 编写正文引用干扰、窗口缩窄、纯 OSC 零分配与跨 `app_id` 反例测试，并在文件顶部模块注释写明三款产品的核查版本、信号出处与环境变量核查结论。

## 验证

- 运行：`python3 scripts/cargo_slot.py cargo test -j 1 -p app-launch --lib cli_workbench_activity_copilot_cursor_and_droid_`
- 预期：三款产品的状态流转、反例防误报与隔离测试全部通过，失败数为 0。
- 所需证据：记录槽位号、双缓存目录绝对路径、三款产品核查版本与信号来源、失败与通过验证输出、有效测试数及任务 9 环境变量结论。
