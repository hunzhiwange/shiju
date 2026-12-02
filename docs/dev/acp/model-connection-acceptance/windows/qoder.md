# Qoder CLI · Windows 模型连接静态记录

2026-12-02 静态记录。Cargo 检查、编译、单元测试、红绿灯、Windows 回环及真实账户验收均未执行，实际执行用例数为 0。

| 原生 Rust host | 合约中的制品 | `qodercli.exe` SHA-256 |
| --- | --- | --- |
| `x86_64-pc-windows-msvc` | Qoder CLI 1.1.88 官方 x64 ZIP | `088973cb9f16eb880a5a20a33f42c5a773f9bc49f2ade2732d64055b70b361f0` |
| `aarch64-pc-windows-msvc` | Qoder CLI 1.1.88 官方 ARM64 ZIP | `52eeacf55fc61c8153eb1c0dc22722afeb5aac7ea9788049ea600220e7468e42` |

前序任务 49 静态核对了两份 ZIP 和 PE 架构，受管入口为绝对路径的 `qodercli.exe --acp`。Qoder 的 ACP 文档仍声明 Windows ARM64 暂不支持，固定版 ARM64 制品的启动与登录需原生回执确认。两架构均仅开放受管安装，`session_model` 与 `cli_local` 都关闭。生产注册表先核验受管运行目录的私有 DACL，再核对安装文件和 PE。 [任务 49 记录](../../windows/qoder.md) · [Windows 合约](../../../../../crates/libs/acp-agent-registry/src/managed_runtime/windows/qoder.json) · [Qoder ACP](https://docs.qoder.com/cli/acp)

Qoder 驱动固定使用 Chat 作为客户端协议。当前独立的 Windows ZIP 含原版 Bun EXE。受管绑定驱动依赖经审的模型桥，并将回环中继配置写入会话私有目录。现有 Windows 私有启动目录只为 GLM 接线，Qoder 的 DACL、重解析点、Job 隔离及受审模型桥在 Windows 上仍待接线或验证。旧聊天入口统一拒绝绑定连接，现行网关在选模入口报告具体平台门槛。旧版 Windows 探针仍匹配英文错误，本卡改为匹配现行 `UnsupportedCli` 文案，并覆盖旧文案和无关 HTTP 400 的误判。 [平台与协议分派](../../../../../crates/libs/llm-runtime/src/acp/model_source/drivers/mod.rs) · [Qoder 私有启动驱动](../../../../../crates/libs/llm-runtime/src/acp/model_source/drivers/qoder.rs) · [源选择校验](../../../../../crates/libs/llm-runtime/src/acp/source_selection.rs) · [专属探针](../../../../../scripts/acp_windows/qoder.py)

| 分支 | 双架构静态预期 | 推理请求 |
| --- | --- | --- |
| 合成 API key，Chat → Chat | 创建并选择独立供应商连接后，在 ACP 选模阶段返回 `UnsupportedCli`。两轮正向闭环、工具结果回放、取消和撤权待受管启动就绪。 | 预期为 0 |
| ChatGPT GPT-6.1 Sol，Chat → Responses | 共享验收入口的 Windows 分支目前预期创建连接时返回 `unsupported model connection method`。本机授权夹具接好后先核对现行平台拒绝。平台准入后按现有直接协议合同补验协议拒绝。 | 预期为 0 |
| 独立 `cli_local` | 当前选模预期返回 `UnsupportedCli`。供应商账户在隔离的 Qoder 配置目录独立验收。 | 待取证 |

Qoder ACP 沿用 CLI 的 Qoder 登录。官方 CLI BYOK 面向具备权益的个人账号，由 `/model` 的 Custom 向导按账户目录提供供应商、模型和凭据字段。手写 `settings.json` 的 BYOK 合同不适用。隔离对照使用独立 `QODER_CONFIG_DIR` 及获授权的 Qoder 账户。Qoder 账户及 API key 场景各自独立于 ChatGPT 登录。 [CLI BYOK 合同](https://docs.qoder.com/cli/custom-models) · [CLI 登录与配置目录](https://docs.qoder.com/cli/authentication) · [双架构绑定夹具](../../../../../crates/vw-agent/tests/fixtures/acp-model-connections/windows/qoder.json)

## 统一回归

在两台原生 Windows 主机分别核对 Rust host、制品版本、PE 架构及 SHA-256。使用任务 49 安装入口准备对应受管制品，将 `SHIJU_ACP_BOUND_RUNTIME_ROOT` 指向仅含受审制品的专用暂存树。共享验收入口目前用普通目录复制受管二进制，目标 `config/acp-runtime/windows` 缺少生产发现要求的受保护 DACL。任务 136 需在复制前调用现有 Windows 私有目录创建接口为该目标建目录，保留生产身份和重解析点核验。任务 8 已登记 `acp_bound_windows_qoder`。 [共享验收入口](../../../../../crates/vw-agent/tests/support/acp_bound.rs) · [Windows 运行时发现](../../../../../crates/libs/acp-agent-registry/src/managed_runtime/windows.rs) · [Windows 私有目录接口](../../../../../crates/libs/config-runtime-paths/src/windows_private_dir.rs)

```powershell
rustc -vV
py -3 -m unittest discover -s scripts/tests -p test_qoder_windows_probe.py
py -3 scripts/cargo_slot.py cargo test -j 1 -p llm-runtime --test acp_qoder_windows
py -3 scripts/cargo_slot.py cargo test -j 1 -p vw-agent --test model_connections_end_to_end --features model-connection-test-support acp_bound_windows_qoder -- --ignored --exact --nocapture
```

修前和修后使用同一个网关定向入口，每个原生架构预期命中两项 Rust 协议和门控测试、一项端到端测试。待启动接线后，从正式聊天入口用 Chat 回环复核两轮回复、同一工具调用 ID 及结果回放、取消关闭上游流、错误来源和撤权后的请求计数。分别记录回环与获授权的真实账户结果，保存实际 OS、Rust host、CLI 版本与制品摘要、源码版本、退出码、有效用例数及脱敏 `acp-bound-runtime`、`acp-bound-result`。请求协议与认证布尔值仅在实际发生推理时记录。
