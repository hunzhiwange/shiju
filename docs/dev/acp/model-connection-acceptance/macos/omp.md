# macOS · OMP 绑定模型连接

本次为静态核对。两种架构均未执行 Cargo、原生 ACP、网关回环或真实账号请求。退出码、实际测试数、认证布尔值与当前运行回执均待补。生产驱动和能力门控沿用现有实现。

## 制品与门控

| 原生 Rust host | OMP 18.22.0 发行物 | 生产入口与夹具预期 |
| --- | --- | --- |
| `aarch64-apple-darwin` | `omp-darwin-arm64`，SHA-256 `d185113d63eba23925e5d70ab661a424b827c06c98f8e766c3bf4ad62ddaff9a` | 受审安装发现 `omp acp` 后允许受管来源参与选模。夹具先验 API Key 的 Chat 回环，再验 ChatGPT 的 Chat 转 Responses 候选。 |
| `x86_64-apple-darwin` | `omp-darwin-x64`，SHA-256 `a1933196fe54bac3d518ccf7e5cc11849dd207b710cda431c465a12d173ff035` | 正式注册表可发现本地 `bin/omp`。受管绑定门控仅包含 Apple 芯片，夹具要求两个连接在选模阶段明确拒绝且上游推理零请求。`cli_local` 待原生对照。 |

[上游发行元数据](https://api.github.com/repos/can1357/oh-my-pi/releases/tags/v18.22.0) · [仓库受审清单](../../../../../crates/libs/acp-agent-registry/src/managed_runtime/contracts.json) · [生产门控与协议](../../../../../crates/libs/llm-runtime/src/acp/model_source/drivers/mod.rs)

## 静态核对

- 受管启动只接受固定的 `omp acp`。驱动验证制品和回环地址，在隔离的 `PI_CODING_AGENT_DIR` 写入 `models.yml`。私有 provider 为 `shiju-session`，客户端选项为 `shiju-session/<模型别名>`，下游 Chat 请求携带别名，绑定中继再解析为选定连接的实际模型 ID。子进程仅接收私有中继令牌。 [OMP 驱动](../../../../../crates/libs/llm-runtime/src/acp/model_source/drivers/omp.rs) · [OMP 固定版模型配置](https://github.com/can1357/oh-my-pi/blob/v18.22.0/docs/models.md)
- Apple 芯片上，API Key 用例预期到达 `/v1/chat/completions`。ChatGPT 用例用合成授权选取 `gpt-6.1-sol`，预期网关将客户端 Chat 转为流式 `/v1/responses`。转换合同覆盖文本与普通函数工具，显式输出上限、采样、推理或不受支持载荷仍可能被拒绝。首个原生请求须核对 OMP 默认发出的字段及其拒绝阶段。 [ChatGPT 请求合同](../../../../../crates/libs/model-transport/src/provider_transport.rs) · [OMP 固定版 Chat 客户端](https://github.com/can1357/oh-my-pi/blob/v18.22.0/packages/ai/src/providers/openai-completions.ts)
- 两个 Apple 芯片候选各预期四个请求，包括首轮 `read` 和同 ID 工具结果回放、读取首轮记录的第二轮，以及暂停流后取消。夹具同时检查精确上游模型、认证布尔值和撤权后的零新增请求。工具回放当前按固定版消息位置定义断言，需用首次回执核对这些位置。网关重启后的重开、独立的错误来源及 `cli_local` 走查需单列原生验证。上游固定版声明了 `loadSession` 和 `resumeSession`。 [连接夹具](../../../../../crates/vw-agent/tests/fixtures/acp-model-connections/macos/omp.json) · [OMP 固定版 ACP 源码](https://github.com/can1357/oh-my-pi/blob/v18.22.0/packages/coding-agent/src/modes/acp/acp-agent.ts)
- 旧版在流入口对 ACP 的绑定连接直接返回 `Use the official client's local model source for this connection`。提交 `5fe52fb082` 删除了统一拦截，改为按受审来源和模型协议判断。此前 Apple 芯片已有 OMP 18.22.0 原生 Chat 回环和指定模型的历史记录，本轮绑定连接与 ChatGPT 的正负结果待验。 [历史 OMP 原生验收](../../ACP验收.md#omp-官方发行与原生-acp-重试2026-11-18) · [历史指定模型回执](../../mcp-acceptance/omp.md)

## 统一回归入口

现有共用入口的网关将子进程当前目录用作 workspace，该目录又包含受审二进制并通过 `TMPDIR` 承载私有 launch profile。OMP 明确要求 workspace 与制品和 profile 分离，因此 Apple 芯片正向场景在现接线下会先触发目录门槛。由任务 136 收口共用夹具时，将网关 workspace 设为测试根下的独立子目录，与运行时目录及 profile 同级隔离，并放入内容为 `OMP_FIXTURE_CONTENT`、无尾随换行的 `omp-fixture.txt`。保留生产的目录和沙箱检查。 [共用子进程入口](../../../../../crates/vw-agent/tests/support/acp_bound.rs) · [网关测试工作区](../../../../../crates/vw-agent/src/provider/connections/end_to_end_tests.rs)

从仓库根目录，在两台对应原生主机先执行 `rustc -vV`，核对制品版本和 SHA-256。按夹具各自的相对入口暂存固定发行物，设 `SHIJU_ACP_BOUND_RUNTIME_ROOT` 为无凭据的专用目录，再运行：

```sh
python3 scripts/cargo_slot.py cargo test -j 1 -p vw-agent --test model_connections_end_to_end --features model-connection-test-support acp_bound_macos_omp -- --ignored --exact --nocapture
```

每台主机预期命中 1 个入口、2 个隔离场景。保留实际源码版本、host、OMP 版本与摘要、退出码、有效测试数及脱敏的 `acp-bound-result` / `acp-bound-runtime`。真实授权回执单独留存。
