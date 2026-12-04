# 任务 6 · Windows 本机 ChatGPT 授权

先阅读并遵守 [公共执行规则](plan.md)。

批次：【批次 1】 依赖：无

状态：待回归

目的：确认并补齐 Windows 本机 ChatGPT 连接的安全授权前置能力。

来源任务：本计划共用链路。

预计会话范围：集中完成 Windows 本机 ChatGPT 授权 的实现和定向验收。

## 文件

- 修改：`crates/vw-agent/src/provider/connections/chatgpt.rs`、`crates/vw-agent/src/provider/model_catalog.rs` 中 ChatGPT 连接分支；必要时复用 `crates/libs/app-auth/src/auth/credential_file.rs` 的现有跨平台保护。
- 测试：`crates/vw-agent/src/provider/connections/chatgpt_tests.rs`，新增 `model_connection_chatgpt_windows_local_scope`。

## 上下文

chatgpt::available_locally 当前要求 Unix。读 Windows 槽位/账户存储、回调和本机网关检查。现有 Windows ACP 深度接入负责 CLI 侧安装与隔离。

## 测试计划

- 失败验证：先增加或增强指定测试。原生 Windows 环境满足同等本机条件时，当前 Unix 门槛仍拒绝 ChatGPT 方法。远端和转发来源始终必须拒绝。
- 红灯命令：`py -3 scripts/cargo_slot.py cargo test -j 1 -p vw-agent --lib model_connection_chatgpt_windows_local_scope`
- 绿灯命令：`py -3 scripts/cargo_slot.py cargo test -j 1 -p vw-agent --lib model_connection_chatgpt_windows_local_scope`
- 模拟策略：使用生产边界，只用回环或固定合法事件代替远端服务。Windows 对应任务在原生 PowerShell 执行。

## 步骤

验证 Windows 用户隔离、私有文件 DACL、回调来源、作用域与撤销。沿原有可审计实现移植，Windows 先用回环 OAuth 响应再按已有授权验真实浏览器。有合同或原生保护缺口时保留拒绝及确切证据，各 Windows 卡继续测试原生协议供应商连接。

## 验证

- MSVC x64 和 ARM64 分开证明授权、异用户拒绝、撤销和远端拒绝。无原生宿主证据时按规则记录。
- 记录实际命令、退出码、有效测试数、预期红灯或已通过基线、绿灯和未执行项。跨任务复跑归任务 136。

## 实施与回归交接

- 已接入 Windows 当前进程用户私有 DACL、账户分域、跨进程租约、原子凭据写入和本机标识。现有本机网关、OAuth 回调、选模及撤销路径共用该适配器。目录或文件保护校验失败时拒绝操作。
- 已写 `model_connection_chatgpt_windows_local_scope`。用例覆盖远端与转发请求拒绝、异网关用户拒绝、错误回调状态、仅身份授权、推理授权、刷新、撤销、租约互斥及宽松文件 DACL 拒绝。
- 本轮只执行文本差异检查和 Rust 源码的 rustfmt 解析。红灯、绿灯和其他 Cargo 命令均未执行，无退出码，有效测试数为 0。当前宿主为 Darwin arm64，Windows 原生、第二个 Windows OS 用户和真实浏览器回执均待统一回归。
- Windows 生产门槛保持关闭，正向流程仅在本单元测试夹具中接线。下一轮在原生 MSVC x64 和 ARM64 各自执行 `rustc -vV` 和上方槽位命令，确认该过滤条件实际执行 1 项。用两个 Windows OS 用户分别验证隔离，在已授权私有环境完成真实浏览器、撤销和远端拒绝验收。取得两种原生架构回执后再开放 Windows 本机入口。
