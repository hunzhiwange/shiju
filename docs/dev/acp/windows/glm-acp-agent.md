# GLM Agent Windows 回执

x64 与 ARM64 沿用当前 `glm_compat` 网关接线。快速实施已补固定包身份、冷装和门禁探针、驱动空参数约束，以及 Windows 直达 Node 的协议对照用例。双架构运行证据待统一回归，支持矩阵维持现状。

## 制品与启动

- 固定 `glm-acp-agent@1.17.1`，Apache-2.0。下载的 npm 归档为 219159 字节，SHA-256 为 `e51ff3161f1cc825826135a978833eb57e0beec11f9f70be374fcb70f5d88b4a`。归档 SHA-512 与 npm 元数据和共享合约一致。npm 公布签名及来源证明，本轮只核对归档摘要。 [固定归档](https://registry.npmjs.org/glm-acp-agent/-/glm-acp-agent-1.17.1.tgz) · [发行元数据](https://registry.npmjs.org/glm-acp-agent/1.17.1)
- 两架构使用同一 `dist/index.js`，其 SHA-256 为 `d0d9237bffcbd5017a0085aa3c4625c29e2b750f87c358fa9c455d3cd4cdbd98`。归档未包含 PE 或 Node 原生扩展。上游声明 Node `^20.19.0 || ^22.13.0 || >=24`，依赖范围为 `@agentclientprotocol/sdk ^0.20.0`、`openai ^6.34.0`、`undici ^6.29.0` 和 `zod ^3.25.76`。Windows 兼容安装目前使用本机同架构的 Node 和相邻 npm CLI，依赖树缺固定锁。 [Windows 合约](../../../../crates/libs/acp-agent-registry/src/managed_runtime/windows/glm-acp-agent.json)
- 历史 Darwin arm64 回执使用 v2，当前 Windows 安装修订为 `1.17.1-model-source-v3`，应用技能及 MCP 名单补丁，补丁 LF SHA-256 为 `e2db663f36df65fc742dc51d02f1566360dd7306f21619ae3ecf498ecb927c01`。生产安装器校验归档完整性及补丁前后文件摘要。网关发现成功后返回绝对 JS 入口和空参数，ACP 客户端按原生 PE 架构选 Node 并启动该入口。上游 1.17.1 的 `initialize` 声明认证方法、HTTP MCP 与 load，且新建、加载和分叉代码都读取 `mcpServers`。静态源码为原版基线，实际会话行为待复验。 [当前补丁](../../../../patches/acp-model-source/glm-acp-agent/glm-acp-agent-1.17.1-skills.patch) · [Darwin 历史回执](../mcp-acceptance/glm-cross-platform.md)

## 任务 53 的共享接线

- **网关挂载首个静态断点**。`RuntimeHost::prepare_stdio_mcp_launch` 最终进入 `prepare_mcp_projection`。GLM 仅在 GNU Linux 走受审分支，Windows 进入 `mimo_mcp::prepare` 后会被 Darwin arm64 检查拒绝。为 GLM 接入 Windows 受审传输与启动绑定的回环投影，保持服务和工具双重授权、deny 优先及选集变更时的撤权。v3 补丁的 MCP 审批分支依赖 `SHIJU_GLM_SKILL_VIEW`，当前 Windows 目标门不会设置该变量。将审批绑定到受审 Windows 投影，补零下游执行、原调用 ID 续轮，以及无挂载、挂载、撤除、拒绝四种网关回执。 [网关分发](../../../../crates/vw-agent/src/session/llm/acp/model_source/mod.rs) · [投影门禁](../../../../crates/vw-agent/src/session/llm/acp/model_source/mimo_mcp.rs)
- **技能与发行回读**。`supports_session_view_target` 仅接受 Darwin arm64 和 GNU Linux。先用 Windows 私有视图验证重解析点、真实目标和文件身份，再接通 Windows 目标，覆盖同名项目与全局优先级和官方读取。检查 JS `realpathSync` 与 Rust Windows 路径格式在非 ASCII、空格和前缀上的一致性。`annotate_model_source` 仍会将已知版本的目标写成 `Darwin arm64`，按实际目标与已取得的证据回读。 [GLM 技能门](../../../../crates/libs/llm-runtime/src/acp/skill_mounts/glm_acp_agent.rs) · [能力回读](../../../../crates/libs/llm-runtime/src/acp/controls.rs)
- **兼容安装与进程身份**。`GlmCompat` 发现由共享兼容分支处理，当前只验证 Node PE 和少量 JS 文件摘要。补隔离的固定依赖安装及依赖树校验，使用 Windows 私有目录 API 复核运行时根、已发布目录和可执行路径。现有网关安装要求 PATH 下的 `python.exe` 和原生 `node.exe`，还需复跑 MSI 启动环境、Node 签名及摘要、异架构拒绝、取消重试和重启发现。共享验收需要从实际网关进程链捕获受管 Node PID、版本与架构，随后核对 Job 回收。 [安装及发布](../../../../crates/libs/acp-agent-registry/src/managed_runtime.rs) · [Windows 合约分发](../../../../crates/libs/acp-agent-registry/src/managed_runtime/windows.rs)

## 统一回归

在 Windows 11 x64 和 ARM64 原生标准用户环境分别运行，使用本架构 Node 和当前网关。`SHIJU_ACP_WINDOWS_GLM_ARCHIVE` 可指向私有目录中的固定 tgz 绝对路径。网关探针核对冷启动前后发现和模型源、原生入口握手与登录提示、重复安装、npm shim、额外 argv、摘要篡改和安装目录 junction。前置项齐全时仍以 `glm_gateway_deep_evidence_incomplete` 结束，待任务 53 接入有效模型回合与进程取证。直达 Node 的对照用例在回环服务验证官方读取、MCP 独立结果回传、混合名单 deny 优先、审批拒绝、load/fork 与撤除；它独立于网关投影。

```powershell
py -3 scripts/verify_acp_windows.py --agent glm-acp-agent --gateway "$env:SHIJU_ACP_WINDOWS_GATEWAY" --expect deep
py -3 -m unittest discover -s scripts/tests -p test_glm_acp_agent_windows_probe.py
node --test patches/acp-model-source/glm-acp-agent/managed-coexistence.test.mjs
py -3 scripts/cargo_slot.py cargo test -j 1 --locked -p llm-runtime --lib glm_state_directory_
py -3 scripts/cargo_slot.py cargo test -j 1 --locked -p llm-runtime --lib windows_glm_acp_agent_
py -3 scripts/cargo_slot.py cargo test -j 1 --locked -p vw-acp --test onboarding_glm_acp_agent
```

继续取证真实服务授权、登录退出重登、私有 DACL 与凭据目录重解析点、并发隔离、会话恢复和进程清理。静态核对 npm 归档数为 1。Cargo、单元测试、打包和实机验收均未运行。两架构原生有效用例数均为 0，本轮无原生终态、退出码或回收记录。
