# Mistral Vibe Linux 模型连接静态记录

| 原生 Rust host | 受管制品（静态清单） | 绑定连接预期 |
| --- | --- | --- |
| `x86_64-unknown-linux-gnu` | Vibe 3.0.4，GNU x64 wheel，SHA-256 `fa201f53a8f7574435c1b911218a4a537e3678831f9cbd7791e5fb32658de956` | 三个场景均在选模阶段返回平台限制，上游推理请求为零 |
| `aarch64-unknown-linux-gnu` | Vibe 3.0.4，GNU ARM64 wheel，SHA-256 `bdd52e926ebdb56caabab226987873574ec481bc1564b7fd911222cacb7b3d9d` | 三个场景均在选模阶段返回平台限制，上游推理请求为零 |

两个架构共用版本化目录 `config/acp-runtime/vibe-3.0.4-model-source-v4` 下的 `bin/vibe-acp`，原生启动参数为空。启动器 SHA-256 为 `5d2e399da9fe61807f73927d23ad43dc38937fc8421415964bf0fb2844dbe909`。夹具的 `installed` 通过正式注册表核对入口，由 Linux 安装 profile 校验当前架构的扩展、原生进程、启动器和补丁文件。供 `session_model` 使用的审核发现仍返回空值。 [制品清单](../../../../../patches/acp-model-source/vibe/linux.json) · [注册表安装与审核发现](../../../../../crates/libs/acp-agent-registry/src/managed_runtime.rs) · [Linux Vibe 安装 profile](../../../../../crates/libs/acp-agent-registry/src/managed_runtime/vibe.rs)

共享提交 `5fe52fb082` 将旧聊天入口的统一拒绝改为按平台和连接协议准入。Linux Vibe 没有已验证的 `session_model` 驱动，正式选模先返回 `UnsupportedCli`。`acp_bound_linux_vibe` 分别建立并选择合成 Chat API key、Gemini API key 与 ChatGPT GPT-6.1 Sol 连接，再走正式选模路由，预期各场景拒绝且上游零推理请求。 [Linux 夹具](../../../../../crates/vw-agent/tests/fixtures/acp-model-connections/linux/vibe.json) · [选模路由](../../../../../crates/libs/llm-runtime/src/acp/source_selection.rs) · [生产平台驱动](../../../../../crates/libs/llm-runtime/src/acp/model_source/drivers/mod.rs)

共享提交 `0533fba1da` 已统一 Vibe 的选模与启动协议判断。静态分派支持按所选模型使用 Chat、Responses 或 Messages。Gemini 上游在 Vibe 侧映射为 Chat，当前绑定连接要求两端使用相同协议。ChatGPT 的 Responses 分派可匹配，但使用不具备温度能力的合成 GPT-6.1 Sol 型录时，后续启动预期触发 Vibe 的温度要求。Linux 夹具只断言先命中的平台门控。这两项后续拒绝与 ChatGPT 真实账户型录均待验。主模型、压缩、标题和智能审批在候选配置中共用所选模型及私有中继，实际辅助请求仍需分别留证。 [Vibe 模型驱动](../../../../../crates/libs/llm-runtime/src/acp/model_source/drivers/vibe.rs) · [连接协议准入](../../../../../crates/libs/llm-runtime/src/prompt.rs) · [Linux 协议用例](../../../../../crates/libs/llm-runtime/src/acp/model_source/drivers/vibe_linux_tests.rs)

## 统一回归

两个 GNU 架构均待补原生安装、隔离和运行回执。本轮未运行红灯、绿灯、Cargo、单测或实机验收。实际运行用例数为 0，退出码、有效请求协议、认证布尔值、回环及真实账户结果待采集。

分别在原生宿主用 `rustc -vV` 核对目标并记录源码版本。在专用无凭据目录中布置对应架构的固定版安装树，将 `SHIJU_ACP_BOUND_RUNTIME_ROOT` 指向该目录。核对入口版本、摘要和退出码。使用 `umask 077` 运行夹具，使复制后的运行时目录满足安装校验的私有权限。暂存树中的符号链接须为相对链接并解析到被复制的子树内。若 uv 生成的解释器链接指向树外，先在专用树中布置可重定位的本架构 Python 3.12，再核对启动器版本。

```sh
python3 scripts/cargo_slot.py cargo test -j 1 -p llm-runtime --lib acp_linux_vibe_
(umask 077 && python3 scripts/cargo_slot.py cargo test -j 1 -p vw-agent --test model_connections_end_to_end --features model-connection-test-support acp_bound_linux_vibe -- --ignored --exact --nocapture)
```

绑定入口每架构预期命中 1 项测试，保留 `acp-bound-runtime`、`acp-bound-result` 和实际退出码。沿用 Linux 深度接入的隔离 `cli_local` 回环和候选探针，验证原生 Chat 与会话生命周期。正式绑定正向回归待原生证据满足平台放行条件后从生产聊天入口补验，参照 Darwin Chat 夹具断言两轮回复、同一工具调用 ID 与结果回放、取消、撤权及辅助请求锁定。真实账户回执在已授权的私有环境另行采集。 [Linux 原生验收入口](../../mcp-acceptance/linux/vibe.md) · [Darwin Chat 正向用例](../../../../../crates/vw-agent/tests/fixtures/acp-model-connections/macos/vibe.json)
