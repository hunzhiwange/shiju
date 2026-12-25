# 任务 6: 桌面端“管理原生 CLI”路径注册弹窗改造

先阅读并遵守 [公共执行规则](plan.md)，再执行本任务。

批次：【批次 3】 依赖：批次 2

状态：未开始

目的：改造桌面端“管理原生 CLI”弹窗状态与视图，移除第三方 CLI 固定版本选择器，支持查看真实 PATH 状态、手动输入或快捷切换可执行文件路径注册及自动定位。

来源任务：无

预计会话范围：仅修改 `crates/vw-desktop/src/app/components/system_settings_acp/` 下的 3 个文件，复用批次 1 已就绪的 `GatewayAppLifecycleClient::register_native_cli` 与 `desktop-i18n` 词条，与批次 3 的任务 5 无任何文件冲突。

## 文件

- 修改：`crates/vw-desktop/src/app/components/system_settings_acp/cli.rs`
- 修改：`crates/vw-desktop/src/app/components/system_settings_acp/cli_view.rs`
- 测试：`crates/vw-desktop/src/app/components/system_settings_acp/cli_tests.rs`

## 上下文

- 必须严格遵守仓库 `AGENTS.md` Iced UI 约定：
  - 输入框使用 `settings_text_input` / `settings_text_input_style`、`SETTINGS_CONTROL_PADDING`、`SETTINGS_CONTROL_TEXT_SIZE`；
  - 按钮使用 `primary_action_btn_style` / `rounded_action_btn_style`，显式设置内边距；弹窗复用 `settings_modal_layout`、`settings_modal_overlay`、`settings_close_button`，长内容在主体区滚动、固定标题和操作区，浮窗不穿透背部；
  - 严禁对非 ASCII/中文文本使用 `Font::MONOSPACE`（路径控件与中文标签必须拆分为独立控件）；
  - 操作反馈通过 `app.show_message_toast`（`toast.rs`）提示，所有中文文案通过 `I18n` 调用批次 1 已添加的多语言词条。

## 专属约束

- 遵守 `AGENTS.md`“未明确要求，不执行测试、不编译桌面客户端”约定：若执行会话已获得用户执行验证/任务计划回归的明确授权，按下方“验证”小节通过 `scripts/cargo_slot.py` 定向运行 `cli_tests`；若当前会话未被授权编译桌面客户端，完成静态代码与类型核对，如实记录未运行的 `vw-desktop` 检查命令并按公共收尾规则处理，严禁伪报已编译通过。

## 测试计划

- 行为：
  1. 弹窗收到 `NativeCliStatus` 后，路径输入框自动同步为 `status.registered_path`（若为空则预填首个探测到的安装路径）；切换应用或重新打开弹窗时重置旧输入与错误状态；
  2. 点击“注册路径”或某个非当前注册安装项旁的“设为使用路径”时，调用 `register_native_cli` 发送 `PUT /v1/agent-apps/native-cli/{app}/registration`，成功后刷新 `Dialog::status`、弹出成功 Toast 并触发 `cli_workbench::refresh_projects`；`422` 错误时展示清晰的路径无效提示；点击“自动定位”时发送 `NativeCliRegistrationRequest { path: None }` 清除手动覆盖并恢复自动探测；
  3. `installation_labels` 不再展示旧“识矩安装 / 外部安装，只读”，而是按 `status.registered_installation == Some(&inst.id)` 展示 `已注册`，按 `inst.is_path_default` 展示真实的 `PATH 默认`（若可运行但非 `is_path_default` 则展示 `未加入系统 PATH`），按 `status.workbench_installation` 展示 `工作台使用`；
  4. 除 `AppId::ShiJu` 继续查询并展示“官方最新版本：%s”外，第三方原生 CLI 不再请求 `/releases` 或渲染固定版本下拉框，`Dialog::request()` 直接基于 `Mode::InPlace` 生成安装（`Environment`）或升级（`Installation`）预览请求。
- 失败验证测试：`crates/vw-desktop/src/app/components/system_settings_acp/cli_tests.rs`（`native_cli_dialog_registers_and_clears_custom_executable_path`、`native_cli_labels_reflect_registered_and_non_path_default_state`）
- 失败验证命令：`python3 scripts/cargo_slot.py cargo test -j 1 -p vw-desktop --bin shi-ju native_cli_dialog_registers_and_clears_custom_executable_path`
- 预期失败原因：`Event` 中尚无路径编辑与注册事件，且 `cli_tests.rs` 中的 `NativeCliStatus` 构造及固定版本测试断言尚未适配新结构。
- 通过验证命令：`python3 scripts/cargo_slot.py cargo test -j 1 -p vw-desktop --bin shi-ju system_settings_acp::cli::tests`
- 开发验证：获得验证授权时运行上述 `vw-desktop` 定向测试过滤 `system_settings_acp::cli::tests`。
- 任务内验收：`system_settings_acp::cli::tests` 下全部单测通过，检查渲染代码确认无任何中文字符串绑定 `Font::MONOSPACE`。
- 统一回归：与任务 5 的网关 `PUT /agent-apps/native-cli/{app_id}/registration` 路由协议核对一致。
- 模拟策略：复用 `cli_tests.rs` 现有的本地 `TcpListener` HTTP 桩验证真实的 `GET` / `PUT` / `POST` 报文交互与 Iced `Task` 状态流转。

## 步骤

1. 在 `crates/vw-desktop/src/app/components/system_settings_acp/cli.rs` 中扩展 `Dialog` 与 `Event`：
   - `Dialog` 增加 `path_input: String`、`registering: bool`、`registration_error: Option<String>`（或结构化错误枚举以映射多语言词条）；
   - `Event` 增加 `PathInputChanged(String)`、`SubmitRegistration`、`RegisterInstallation(String)`、`ResetRegistration`、`Registered(ReadKey, bool, Result<NativeCliStatus, ReadError>)`；
   - `needs_releases` 调整为仅 `status.entry.id == AppId::ShiJu` 时返回 `true`；
   - `Dialog::request()` 移除第三方 CLI 的 `Mode::Selectable | Mode::FixedRelease` 版本下拉依赖，按 `Mode::InPlace` 构造 `Install`（无已安装项且 `can_install`）或 `Update`（存在 `managed_installation` 且 `can_update`）请求；
   - 处理注册请求时调用 `GatewayAppLifecycleClient::register_native_cli(HOST_ID, key.product, &NativeCliRegistrationRequest { path })`：`422` 映射为 `ReadError::InvalidPath`（对应词条 `"路径无效或与当前原生 CLI 不匹配，请检查可执行文件路径。"`），成功后更新 `dialog.status` 与 `dialog.path_input`、标记 `invalidate = true` 以刷新摘要和工作台项目列表，并通过 `Notice` 触发成功 Toast（`"已保存原生 CLI 路径注册。"` 或 `"已清除手动路径并重新自动定位。"`）。
2. 在 `crates/vw-desktop/src/app/components/system_settings_acp/cli_view.rs` 中更新视图：
   - 更新 `installation_labels`：显示版本、来源、若匹配 `status.registered_installation` 显示 `i18n.__("已注册")`、可运行状态、若 `inst.is_path_default` 显示 `i18n.__("PATH 默认")`（否则若可运行显示 `i18n.__("未加入系统 PATH")`）、若匹配 `status.workbench_installation` 显示 `i18n.__("工作台使用")`；
   - 当某安装项可运行且不是当前 `registered_installation`（且非 `AppId::ShiJu`）时，在该安装卡片右侧或底部提供 `rounded_action_btn_style` 按钮 `i18n.__("设为使用路径")`，点击触发 `Event::RegisterInstallation(inst.path.clone())`；
   - 对非 `AppId::ShiJu` 应用新增“可执行文件路径”表单区块：使用 `settings_field_label(i18n.__("可执行文件路径"))`、`settings_text_input(i18n.__("输入原生 CLI 可执行文件或所在目录的绝对路径"), &dialog.path_input)`（不设置含中文的 `Font::MONOSPACE`），下方配 `注册路径`（`rounded_action_btn_style` 或无安装操作时主按钮，忙碌或输入为空时禁用）与 `自动定位`（`rounded_action_btn_style`，当存在已注册路径或输入被修改时可点击）按钮，若有注册错误用 `settings_error_banner` 展示；
   - 说明文案更新为 `i18n.__("将在网关主机的官方默认目录中安装或升级，完成后自动记录可执行文件位置。")`（当 `can_install || can_update` 时）。
3. 更新 `crates/vw-desktop/src/app/components/system_settings_acp/cli_tests.rs`：
   - 适配 `NativeCliStatus` 新增字段及 `Mode::InPlace` 流程；
   - 新增手动输入路径保存、快捷切换安装路径、自动定位清除（`{"path":null}`）、`422` 错误反馈以及 `已注册` / `PATH 默认` / `未加入系统 PATH` 标签渲染测试。

## 验证

- 运行：`python3 scripts/cargo_slot.py cargo test -j 1 -p vw-desktop --bin shi-ju system_settings_acp::cli::tests`
- 预期：在获得桌面验证授权执行时，退出码为 0，`system_settings_acp::cli::tests` 全部测试通过。
- 所需证据：失败验证输出与通过验证的实际槽位路径、退出码、运行测试数（若未获编译桌面客户端授权，记录静态核对项与待回归命令）。
