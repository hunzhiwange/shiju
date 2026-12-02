# siGit Code · macOS 绑定模型连接

2026-12-02 静态核对。红灯、绿灯、单元测试和原生验收均留待统一回归，本轮执行 0 项。实际 Rust host、制品复核、进程退出码、有效断言数、推理请求协议和认证布尔值待采集。真实账户单独验收。

| 原生目标 | 固定制品与当前门控 | 待取得的回执 |
| --- | --- | --- |
| `aarch64-apple-darwin` | 上游 1.7.10，受审 v4 入口为 `config/acp-runtime/sigit-1.7.10-model-source-v4/sigit`，启动参数仅 `--acp`。生产仅在发现受审入口时公布 `session_model`。 | 受审入口和构建收据、API key 的 Chat 回环，以及 ChatGPT 的选模拒绝。 |
| `x86_64-apple-darwin` | 当前托管安装和客户端模型能力门控为 Darwin arm64。缺少 Intel 受审 v4 制品及原生构建回执。 | 用无制品夹具验证两种绑定连接均在选模阶段被平台拒绝且推理上游零请求。启动和本地来源回执仍待受审制品。 |

夹具固定历史 arm64 v4 回执中的入口 SHA-256 `d637fbe162d3b27a6a4c10906b92252f791111aedc4d0a0293209a51c99e486d`。受管合同固定 1.7.10 源码和宿主边界补丁摘要，安装器用构建收据记录二进制摘要。复跑须提供同摘要入口和完整收据。历史共存回执提供 Chat 工具回放的依据，本轮绑定连接仍待验。两架构的能力表均列出 `cli_local`，进程启动仍校验受审可执行文件及精确参数。原生配置对照应使用独立 HOME、经授权的 siGit 配置和受审入口。 [制品合同](../../../../../crates/libs/acp-agent-registry/src/managed_runtime/contracts.json) · [历史 v4 回执](../../skill-coexistence/sigit.md) · [进程门控](../../../../../crates/libs/acp-client/src/client/process.rs)

旧 `stream_inner` 统一拒绝 ACP 使用绑定连接。共享提交 `5fe52fb082` 将准入改为按受审驱动、模型工具能力及绑定端点协议判断。siGit 的客户端协议是 Chat Completions。驱动要求回环根地址，并通过 `OPENAI_BASE_URL` 指向回环中继的 `/v1`，仅将会话中继令牌作为子进程的 `OPENAI_API_KEY`。受审进程使用 `SIGIT_CONFIG_DIR` 指向私有状态目录，Unix 检查所属用户、`0700` 权限和符号链接。驱动拒绝自定义启动参数、非私有回环地址及无工具能力的模型。 [旧准入修复](../../../../../crates/libs/llm-runtime/src/stream.rs) · [当前准入](../../../../../crates/libs/llm-runtime/src/prompt.rs) · [siGit 驱动](../../../../../crates/libs/llm-runtime/src/acp/model_source/drivers/sigit.rs)

- **Chat API key**。正式网关选择合成连接并发出预期的四次流式推理请求。首轮检查 `read_file` 的同一工具调用 ID 出现在工具结果中，第二轮检查上一轮回复和工具关联被保留。第三个提示用于取消，应关闭回环上游流。撤权后重发应被拒绝，推理请求数保持不变。消息位置、撤权提示和文件审批路径待首次原生运行复核。
- **ChatGPT**。GPT-6.1 Sol 对照使用 Responses 上游。当前绑定连接准入要求原生协议匹配，预期在选模阶段返回协议不匹配且推理上游零请求。通用传输支持的部分 Chat 转换仍需由共享准入接线显式启用后才能成套验证。真实账户待有授权的环境另行取证。

Intel 的真实网关夹具分别建立和选择合成 API key、ChatGPT 连接，再向 `PUT /session/{id}/acp-model-source` 提交 `session_model`。网关在解析所选模型前检查驱动公布的来源能力，预期两种连接均返回 `UnsupportedCli` 对应的拒绝文本。测试断言拒绝状态和零上游推理请求，成功读取拒绝结果后结束场景，无需暂存或启动适配器。Intel 单测覆盖同一能力校验和 `cli_local` 的能力声明。 [来源校验](../../../../../crates/libs/llm-runtime/src/acp/source_selection.rs) · [双架构绑定夹具](../../../../../crates/vw-agent/tests/fixtures/acp-model-connections/macos/sigit.json) · [macOS 单测](../../../../../crates/libs/llm-runtime/src/acp/model_source/drivers/sigit_macos_tests.rs)

## 统一回归

在两种原生目标上先用 `rustc -vV` 核对宿主。单测预期 ARM64 命中 2 项，Intel 命中 3 项。绑定用例在每种架构各命中 1 项，内部各执行两个隔离场景。Apple 芯片将 `SHIJU_ACP_BOUND_RUNTIME_ROOT` 指向专用无凭据的受审安装树。Intel 可直接运行选模拒绝夹具。

```sh
python3 scripts/cargo_slot.py cargo test -j 1 -p llm-runtime --lib acp_macos_sigit_
python3 scripts/cargo_slot.py cargo test -j 1 -p vw-agent --test model_connections_end_to_end --features model-connection-test-support acp_bound_macos_sigit -- --ignored --exact --nocapture
```

保留实际宿主、源码版本、退出码、命中数和脱敏后的 `acp-bound-result`、`acp-bound-runtime`。Apple 芯片另核对制品版本和摘要。Intel 每个场景预期记录 `phase=selection rejected=true inference_requests=0` 和 `artifact=unavailable`。真实账户及本地来源对照使用独立授权记录。
