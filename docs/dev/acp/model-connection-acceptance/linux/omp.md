# Linux · OMP 绑定模型连接

本轮做了静态核对，未运行 Cargo、单元测试、网关回环或原生验收。两种架构的实际 host、制品版本与摘要、退出码、命中测试数、请求协议、认证布尔值和运行回执均待采集。真实账户授权与推理也待验。

| 原生 Rust host | 固定发行物 | 清单 SHA-256 |
| --- | --- | --- |
| `x86_64-unknown-linux-gnu` | OMP 18.22.0 `omp-linux-x64` | `f706b27ba845834d8f8360705a2e9ba1534f3593fa24411d41358272de33642b` |
| `aarch64-unknown-linux-gnu` | OMP 18.22.0 `omp-linux-arm64` | `7238dd213d5c61bc9bf51735d552bc71901fdd44329f862b0a971146b1cdac3e` |

两个目标均由正式注册表发现 `config/acp-runtime/omp-18.22.0-linux-cli-<arch>/omp`，固定参数为 `acp`。发现和启动按清单复核文件大小、ELF 架构及摘要。夹具的 `installed` 对应正式的本机发现分支。 [固定制品清单](../../../../../patches/acp-model-source/omp/linux.json) · [Linux 安装与发现](../../../../../crates/libs/acp-agent-registry/src/managed_runtime/linux_cli.rs)

## 静态核对

- OMP 使用 OpenAI Chat Completions，端点为 `POST /v1/chat/completions`。现有受管驱动在受支持的主机向隔离的 `PI_CODING_AGENT_DIR` 写入 `models.yml`，私有 provider 为 `shiju-session`。ACP 选项为 `shiju-session/<模型别名>`，模型请求携带别名，由绑定中继解析为所选连接的模型。Linux 驱动在写入私有配置前明确拒绝，Linux 分派也未登记 OMP 的受管启动。还需要等效的进程与 MCP 隔离、仅可访问私有中继的出站限制及双架构回执。 [OMP 驱动](../../../../../crates/libs/llm-runtime/src/acp/model_source/drivers/omp.rs) · [生产分派](../../../../../crates/libs/llm-runtime/src/acp/model_source/drivers/mod.rs)
- 旧流入口统一拒绝 ACP 绑定连接，提交 `5fe52fb082` 改为先核对受管来源，再判断协议。当前 Linux OMP 在选模阶段触发平台来源门控。因此两个目标的夹具各要求已保存并选中的 API Key 对照（Chat 上游）及合成 ChatGPT 授权的 `gpt-6.1-sol`（Responses 上游）均明确拒绝，且上游零推理请求。这里只断言门控，尚无 Linux OMP 到上游的受管请求，也没有 ChatGPT 账户或协议转换失败的实测结论。 [绑定连接校验](../../../../../crates/libs/llm-runtime/src/prompt.rs) · [双架构夹具](../../../../../crates/vw-agent/tests/fixtures/acp-model-connections/linux/omp.json)
- `cli_local` 按原生合同使用 OMP 自有的隔离配置和本地模型。现有 Linux 探针提供独立正向入口，覆盖 Chat 流、选模来源、同会话多轮、取消后续轮、网关重启后恢复和缺少全访问授权的拒绝。受管绑定的正向测试仍需先补齐 Linux 隔离，再实测所选连接、模型别名、重开、同一工具 ID 的结果回放、取消和撤权。真实账户另行留证。 [原生探针](../../../../../scripts/acp_skill_coexistence/omp_linux_acceptance.py) · [原生对照命令](../../mcp-acceptance/linux/omp.md#统一回归)

## 统一回归

每台对应 GNU 原生主机先执行 `rustc -vV`，核对真实 OMP 版本和 SHA-256。按夹具里的相对路径暂存可执行发行物，令 `SHIJU_ACP_BOUND_RUNTIME_ROOT` 指向无凭据的专用目录，再从仓库根目录运行下列命令。

```sh
python3 scripts/cargo_slot.py cargo test -j 1 -p vw-agent --test model_connections_end_to_end --features model-connection-test-support acp_bound_linux_omp -- --ignored --exact --nocapture
```

每台预期命中 1 项、执行 2 个独立拒绝场景。记录源码版本、实际 host、制品、命令、退出码、有效测试数及脱敏的 `acp-bound-result`、`acp-bound-runtime`。若停在选模阶段，实际推理协议与认证应记为不适用，推理请求计数应为 0。另用原生探针收集 `cli_local` 的正向结果。
