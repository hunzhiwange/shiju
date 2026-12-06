# macOS · OMP 绑定模型连接

原生夹具包含受管会话重开和两架构的本地来源对照。真实订阅的开发网关结果见 [OMP 订阅任务卡](../../../../../.plans/2026-12-06-ACP-OpenAI订阅验收/archive/40-omp.md)。

## 制品与门控

| 原生 Rust host | OMP 18.22.0 发行物 | 生产入口与夹具预期 |
| --- | --- | --- |
| `aarch64-apple-darwin` | `omp-darwin-arm64`，SHA-256 `d185113d63eba23925e5d70ab661a424b827c06c98f8e766c3bf4ad62ddaff9a` | 受审安装发现 `omp acp` 后允许受管来源参与选模。夹具覆盖 API Key 的 Chat 回环、绑定 ChatGPT 订阅的选模以及无工具能力模型的拒绝。 |
| `x86_64-apple-darwin` | `omp-darwin-x64`，SHA-256 `a1933196fe54bac3d518ccf7e5cc11849dd207b710cda431c465a12d173ff035` | 正式注册表可发现本地 `bin/omp`。受管绑定门控仅包含 Apple 芯片，夹具要求两个连接在选模阶段明确拒绝且上游推理零请求。`cli_local` 待原生对照。 |

[上游发行元数据](https://api.github.com/repos/can1357/oh-my-pi/releases/tags/v18.22.0) · [仓库受审清单](../../../../../crates/libs/acp-agent-registry/src/managed_runtime/contracts.json) · [生产门控与协议](../../../../../crates/libs/llm-runtime/src/acp/model_source/drivers/mod.rs)

## 静态核对

- 受管启动只接受固定的 `omp acp`。驱动验证制品和回环地址，在隔离的 `PI_CODING_AGENT_DIR` 写入 `models.yml`。私有 provider 为 `shiju-session`，客户端选项为 `shiju-session/<模型别名>`，下游 Chat 请求携带别名，绑定中继再解析为选定连接的实际模型 ID。子进程仅接收私有中继令牌。 [OMP 驱动](../../../../../crates/libs/llm-runtime/src/acp/model_source/drivers/omp.rs) · [OMP 固定版模型配置](https://github.com/can1357/oh-my-pi/blob/v18.22.0/docs/models.md)
- Apple 芯片的 API Key 正例预期到达 `/v1/chat/completions`。Apple 芯片的 OMP 可通过 Chat → Responses 中继选用已绑定的官方 OpenAI Token Sharing。夹具使用只有 Responses 端点的 `gpt-6.1-sol` 验证订阅选模。不具备工具调用能力的模型在选模时拒绝，要求上游零请求。 [绑定准入](../../../../../crates/libs/llm-runtime/src/prompt.rs) · [连接夹具](../../../../../crates/vw-agent/tests/fixtures/acp-model-connections/macos/omp.json)
- 受管进程每轮关闭。OMP 的 `session/resume` 和 `session/load` 在新进程从原生 `sessions` 目录查找记录。驱动将该目录链接到按租户、项目、会话、模型和代次验证的私有状态目录。沙箱只额外允许读写该目录。Provider 配置及中继令牌随当轮 profile 清理。驱动单测覆盖同一代次重开、不同代次隔离及工作区重叠拒绝。 [OMP 驱动](../../../../../crates/libs/llm-runtime/src/acp/model_source/drivers/omp.rs) · [OMP 固定版 ACP 源码](https://github.com/can1357/oh-my-pi/blob/v18.22.0/packages/coding-agent/src/modes/acp/acp-agent.ts)
- 正例预期四个推理请求，依次为首轮工具调用、同 ID 工具结果回放、重开后的第二轮和挂起后取消。第二轮也要求上游收到首轮同 ID 的 `read` 结果。夹具检查精确模型、认证布尔值和撤权后的零新增请求。旧版统一拒绝由提交 `5fe52fb082` 移除。此前 Apple 芯片已有 OMP 18.22.0 原生 Chat 回环和指定模型的历史记录。 [连接夹具](../../../../../crates/vw-agent/tests/fixtures/acp-model-connections/macos/omp.json) · [历史指定模型回执](../../mcp-acceptance/omp.md)

## 统一回归入口

任务 136 已将共用入口的工作区、制品及私有临时目录分离，并写入固定内容的 `omp-fixture.txt`。卡片复用共用工具回放断言，按调用 ID、函数名和读取标记匹配。 [共用子进程入口](../../../../../crates/vw-agent/tests/support/acp_bound.rs) · [回放断言](../../../../../crates/vw-agent/src/provider/connections/acp_bound_tests.rs)

从仓库根目录，在两台对应原生主机先执行 `rustc -vV`，核对制品版本和 SHA-256。按夹具各自的相对入口暂存固定发行物，设 `SHIJU_ACP_BOUND_RUNTIME_ROOT` 为无凭据的专用目录，再运行：

```sh
python3 scripts/cargo_slot.py cargo test -j 1 -p vw-agent --test model_connections_end_to_end --features model-connection-test-support acp_bound_macos_omp -- --ignored --exact --nocapture
python3 scripts/cargo_slot.py cargo test -j 1 -p llm-runtime --lib omp_session_history_
```

绑定命令每台主机预期命中 1 项，Apple 芯片含 3 个场景，Intel 含 2 个场景。驱动单测在 Apple 芯片预期命中 2 项，Intel 另检查平台门控，共 3 项。另用同架构的现有网关二进制执行 `cli_local` 对照。探针在私有 HOME 生成 OMP 自有 Chat 配置，用同一会话重启网关后检查历史和选模来源，并仅输出版本、摘要、协议、认证布尔值及请求数。

```sh
python3 scripts/acp_omp_macos_cli_local.py --gateway-bin "$SHIJU_GATEWAY_BIN" --omp-bin "$OMP_BIN"
```

保留实际源码版本、host、OMP 版本与摘要、退出码、有效测试数及脱敏的 `acp-bound-result` / `acp-bound-runtime`。真实授权回执单独留存。
