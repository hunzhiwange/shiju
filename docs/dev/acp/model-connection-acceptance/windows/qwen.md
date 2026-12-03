# Qwen Code Windows 模型连接

## 2026-12-03 受管 x64 制备与驱动实施

本轮已实际制备受管运行树，不再停留于原版安装：生产 x64 合约固定五个原版输入和补丁输出，新增内置 `qwen.patch`（SHA-256 `220d2f4856963a2e9b0bbb08e9aa6cebec552cb550e0f4d18a3d0a9bfc09590e`）。私有制备目录为 `/tmp/shiju-qwen-windows-managed-20261203-v2`，`runtime/` 内含完整 1,418 文件，`receipt.json` 保存来源、摘要及零供应商进程执行记录。原版输入缓存 `/tmp/shiju-qwen-win.2dJQQI/qwen-win-x64.zip` 已按固定 SHA-256 回读；没有下载新版本或纳入无来源文件。

制备入口 `patches/acp-model-source/qwen/prepare_windows.py` 校验 ZIP、完整原版清单、受审 recipe 和五个输出，再生成生产 unified patch 与合同。首次无上下文 diff 暴露共享补丁器对纯插入行的定位差异，现改为一行上下文，使用生产 `apply_reviewed_patch` 重新制备后 1,418 文件摘要全部一致；这是制品制造步骤，不是单元测试或实机验收。Windows 权限指纹固定整个运行树为 `40010e2b33815279b42595e4ede1f4c31713177e8afd1abfbfead88abec4ecf2`，包括 Node、脚本、权限实现及原生依赖，不只识别 Node 名称。驱动验证完整 Node/JS 安装身份，私有 QWEN_HOME 与请求凭据随 profile 回收，历史按租户/项目/会话持久化并跨模型修订保留；Windows 受管环境使用既有清空继承凭据路径。

已编写 Windows 私有配置正向用例（主辅模型、私有中继、回收）、历史轮换隔离用例、权限身份及制备单元测试；尚未运行。`cli_local` 仍关闭。第一阶段暂不打开 `session_model`，等待本波任务 115 的共有文件写入完成后立即接续以下精确接线，避免并发覆盖：

- `model_source/profile.rs::new_for_agent` 允许 Qwen 分配既有私有目录，但分配前验证空配置环境与完整 Qwen 安装身份；`bind_state_root` 为 Qwen 持有状态父目录 guard。
- `managed_runtime/windows.rs::verify_launch` 对 Qwen 受管参数先调用 `acp_access_policy::access_policy::qwen::verified_entry` 核对完整固定树与精确七项受管后缀，再用前三项基参数核对已发现安装，不放宽其它 key 或本地来源。
- `windows.rs::native_directory` 给 Qwen 受管补丁单独的摘要目录身份，避免旧原版 0.26.7 目录与补丁版冲突；同步本卡回环夹具位置。
- `acp-client/src/client/process.rs` 的 Qwen NPM pin 使用 Windows argv 首项的绝对 JS 作为 bootstrap，不得误把 node.exe 写入 bootstrap。

制备复跑（不执行供应商代码）：

```powershell
py -3 patches/acp-model-source/qwen/prepare_windows.py --archive "$env:SHIJU_QWEN_FIXED_ZIP" --output "$env:SHIJU_QWEN_PRIVATE_OUTPUT"
```

回归沿用下文定向命令，新增 `py -3 scripts/cargo_slot.py cargo test -j 1 --locked -p acp-access-policy windows_qwen_`。完整受管树的权限身份原生静态验证需设 `SHIJU_QWEN_WINDOWS_REVIEWED_RUNTIME` 指向上述 `runtime/`，再单独运行 `py -3 scripts/cargo_slot.py cargo test -j 1 --locked -p acp-access-policy windows_qwen_permission_identity_matches_reviewed_tree -- --ignored --exact`（名称需包含实际模块路径时使用定向过滤并确认命中数）。Cargo、单元测试与原生验收继续留待统一回归。

任务 134 静态复核，2026-12-03。前序提交 `103ce6f7f6` 已接入 x64 原版 0.26.7 的 `reviewed` 固定 ZIP 安装与发现，固定 1,418 个文件并返回受审 Node 与绝对 JS 参数。ARM64 仍为 `pending`，缺包含原生搜索工具及完整实际依赖的受审固定 ZIP。两个模型来源保持关闭，安装与发现不证明可聊天。 [任务 50 回执](../../windows/qwen.md) · [Windows 制品合同](../../../../../crates/libs/acp-agent-registry/src/managed_runtime/windows/qwen.json)

| 原生 Rust host | 候选 0.26.7 与启动方式 | 候选 Node 22.23.4 文件 SHA-256 |
| --- | --- | --- |
| `x86_64-pc-windows-msvc` | 官方 ZIP 内 `qwen-code/node/node.exe qwen-code/lib/cli-entry.js --acp --experimental-skills` | `dccc52de28d8df2ee22d2062424f8c563070d95d8ad70c54c4bf01d590dec14f` |
| `aarch64-pc-windows-msvc` | 同版本 npm JS 与原生 Node 候选组合，启动参数为 `node.exe cli-entry.js --acp --experimental-skills` | `64d9f6e69b4703870e8cd30a3477127df8b683ea04feb03660e439396549042a` |

原版 `cli-entry.js` 的合同 SHA-256 为 `113efe4104a9fc66f507d34bfd6abbd896ceb77de47f4b468a0825a327fdc6a5`，静态补丁输出为 `89c392458627a27448ffaed32102554f0cb72a70f4ec1e60527fa56068afb387`。上表来自合同，原生架构、版本和摘要仍待回读。

共享提交 `5fe52fb082` 将旧流入口对 ACP 绑定连接的统一拒绝改为按平台、模型和协议准入。Qwen 正式分派的客户端协议固定为 Chat。共享驱动用私有设置固定 OpenAI Provider、会话模型别名和回环 `/v1`。补丁通过 `extra_body.model` 将主请求与辅助内容生成请求绑定到所选模型，并通过环境使用会话私有中继令牌。Windows 的完整 Node/JS 安装身份已由共享 `16d86e170a` 接通，历史目录 DACL 准备与固定管理员路径也已编写。正式 `session_model` 仍缺共享 Windows 私有启动 profile（当前只允许 GLM/Kimi）、Qwen 驱动对已核验 JS 首参数的支持及受管补丁安装。x64 生产合约交付原版 CLI，不能直接替代受管补丁运行时。`cli_local` 另缺 Node/JS 权限指纹和原版配置、信任/审批/撤权审核。 [选模入口](../../../../../crates/libs/llm-runtime/src/acp/source_selection.rs) · [协议分派](../../../../../crates/libs/llm-runtime/src/acp/model_source/drivers/mod.rs) · [Qwen 驱动](../../../../../crates/libs/llm-runtime/src/acp/model_source/drivers/qwen.rs) · [受审补丁](../../../../../patches/acp-model-source/qwen/patch.json)

| 场景 | 两架构的静态预期 | 推理请求预期 |
| --- | --- | --- |
| 合成 API key，`qwen3-coder-plus`，Chat → Chat | 网关创建并选中连接，`session_model` 选模按 `UnsupportedCli` 拒绝。该场景独立于 ChatGPT 登录。 | 0 |
| ChatGPT，`gpt-6.1-sol`，Chat → Responses | 当前 Windows 在连接阶段返回 `unsupported model connection method`。本机登录可用后，独立校验原生 Chat 路由准入，Responses 型绑定当前没有 Qwen 所需的原生 Chat 路由。 | 0 |
| 独立 `cli_local` | 当前生产准入拒绝。受审启动接通后，用私有原版配置复验。可选原版探针只记录版本和 ACP 握手。 | 待验 |

## 统一回归

预登记入口 `acp_bound_windows_qwen` 的双架构夹具继续使用 `runtime: null`，表示未提供可用于模型启动的运行时，不代表 x64 缺少安装制品。共享提交 `20f8c0ed88` 已让 `parse_card` 调用 `validate_prelaunch_rejections`，接纳只含连接或选模拒绝的无运行时卡；旧 `missing reviewed runtime metadata` 解析缺口已消除。本卡两种拒绝场景可独立进入正式网关回归，无需等待正向运行时。 [双架构夹具](../../../../../crates/vw-agent/tests/fixtures/acp-model-connections/windows/qwen.json) · [预登记入口](../../../../../crates/vw-agent/tests/model_connections_end_to_end.rs) · [共享运行器](../../../../../crates/vw-agent/tests/support/acp_bound.rs)

在两个原生 Windows 架构分别运行。驱动用例每架构预期命中 2 项。端到端入口每架构预期精确命中 1 项，包含独立的 API key 选模和 ChatGPT 连接拒绝。深度探针核对两个模型来源的拒绝，并按架构报告断点：x64 为 `qwen_windows_model_launch_unavailable`，ARM64 为 `qwen_windows_managed_node_entry_unavailable`。前序已有四个 `windows_qwen_` 历史目录/管理员路径用例，以及 Python 安装和探针用例，当前无需重复添加。 [驱动用例](../../../../../crates/libs/llm-runtime/tests/acp_qwen_windows.rs) · [深度探针](../../../../../scripts/acp_windows/qwen.py)

```powershell
rustc -vV
py -3 -m unittest discover -s scripts/tests -p "test_qwen_windows*.py"
py -3 scripts/verify_acp_windows.py --agent qwen --gateway "$env:SHIJU_ACP_WINDOWS_GATEWAY" --expect deep
py -3 scripts/cargo_slot.py cargo test -j 1 --locked -p llm-runtime --test acp_qwen_windows qwen_windows_
py -3 scripts/cargo_slot.py cargo test -j 1 --locked -p llm-runtime --lib windows_qwen_
py -3 scripts/cargo_slot.py cargo test -j 1 -p vw-agent --test model_connections_end_to_end --features model-connection-test-support acp_bound_windows_qwen -- --ignored --exact --nocapture
```

拒绝场景、x64 安装/发现和历史目录安全分支实施已齐，待统一回归；正向连接继续受上述共享接线和制品输入阻塞。原生受管启动接通后，从正式聊天入口复验原生 Chat 正向拨通、两轮回复、工具调用和结果的同一 ID 回放、主辅模型及中继绑定、取消回收，以及错误来源和撤权时的零新增推理请求。分别留存合同拒绝、运行条件缺失、回环成功和获授权账户成功的回执。每种架构记录实际 OS、Rust host、源码与 CLI 版本、制品摘要、命令退出码、命中数、实际分支、请求协议和脱敏认证布尔值。实测零请求时将请求协议与认证记为不适用。

本轮 Cargo 检查、编译、单元测试、红绿灯、原生回环和真实账户验收均未执行，实际命中 0 项。
