# Kiro Linux 模型连接静态记录

Linux 深度接入任务 31 的固定制品为 Kiro CLI 3.0.0。正式注册表从私有运行时目录发现入口，以 `kiro-cli acp --agent-engine v3 --auth-method cli` 启动原生 ACP。发现时校验启动器、原生 Kiro CLI、Node 和补丁后的 ACP server 摘要，并分别校验 CLI 和 Node 的 ELF 架构。下表为清单预期，两个宿主的实际版本和摘要均待回读。 [前序 Linux 验收](../../mcp-acceptance/linux/kiro.md) · [制品清单](../../../../../patches/acp-model-source/kiro/linux.json)

| 原生 Rust host | 夹具入口 | 启动器 SHA-256（清单预期） |
| --- | --- | --- |
| `x86_64-unknown-linux-gnu` | `config/acp-runtime/kiro-3.0.0-model-source-v3/kiro-cli` | `6379b7e5bf46ebfe518f8856be8ea6859c425da6b7d980c209e5366ba68d7e9c` |
| `aarch64-unknown-linux-gnu` | `config/acp-runtime/kiro-3.0.0-model-source-v3/kiro-cli` | `6379b7e5bf46ebfe518f8856be8ea6859c425da6b7d980c209e5366ba68d7e9c` |

## 绑定连接

共享提交 `5fe52fb082` 替换了旧 `stream_inner` 对绑定连接的统一拒绝。Kiro V3 的客户端线协议为 Responses。Linux 固定版提供 `cli_local` 入口，注册表未登记受审的宿主选模入口，Linux 驱动也没有 Kiro 的 `session_model` 分派。正式选模先检查来源能力，因此安装固定版后仍在选模阶段返回 `UnsupportedCli`，协议检查及进程启动均在其后。绑定路径继续保持关闭，等待逐架构隔离与协议验收。 [Linux 注册](../../../../../crates/libs/acp-agent-registry/src/managed_runtime/linux_profiles/kiro.rs) · [驱动分派](../../../../../crates/libs/llm-runtime/src/acp/model_source/drivers/mod.rs) · [选模入口](../../../../../crates/libs/llm-runtime/src/acp/source_selection.rs)

| 夹具场景 | 当前预期 |
| --- | --- |
| 原生 Responses API key | 选模阶段按平台门控拒绝，零上游推理请求。Responses 协议形状匹配，绑定中继和多轮工具回放待验。 |
| ChatGPT GPT-6.1 Sol | 选模阶段按平台门控拒绝，零上游推理请求。Responses 协议形状匹配，回环授权与真实账户结果均待验。 |
| Messages API key | 当前仍先按平台门控拒绝，零上游推理请求。若平台准入后复验，绑定连接合同要求直接匹配驱动协议，Responses 到 Messages 应按协议不兼容拒绝。 |

这三个分支挂在现有 `acp_bound_linux_kiro` 入口下。Linux 定向单测补充 `cli_local` 能力、`session_model` 拒绝原因和 Kiro V3 的 Responses 协议选择断言。 [双架构夹具](../../../../../crates/vw-agent/tests/fixtures/acp-model-connections/linux/kiro.json) · [绑定协议合同](../../../../../crates/libs/llm-runtime/src/prompt.rs)

## 统一回归

本轮未执行 Cargo 检查、编译、单元测试、红绿灯、原生回环或真实账户验收，实际执行用例数为 0。两个 GNU 宿主分别先用 `rustc -vV` 确认架构，再按前序验收部署对应固定制品。将 `SHIJU_ACP_BOUND_RUNTIME_ROOT` 指向包含完整 `config/acp-runtime/kiro-3.0.0-model-source-v3/` 的无凭据暂存目录。在每个宿主分别运行以下定向命令，预期各命中 2 项单测与 1 项端到端用例。

```sh
python3 scripts/cargo_slot.py cargo test -j 1 -p llm-runtime --lib acp_linux_kiro_
python3 scripts/cargo_slot.py cargo test -j 1 -p vw-agent --test model_connections_end_to_end --features model-connection-test-support acp_bound_linux_kiro -- --ignored --exact --nocapture
```

正向对照沿用前序 Linux 探针，以独立 Kiro 配置和当前全访问授予从正式网关跑 `cli_local`，核对 Responses SSE、选定模型、续轮、取消、网关重启和撤权后零请求。独立 ACP 探针检查工具结果和原调用 ID 回放。受管 API key 和 ChatGPT 的两轮回复、模型锁、工具 ID、取消和连接撤权，待 Kiro Linux 的受管入口完成隔离验收后补验。 [原生回归入口](../../mcp-acceptance/linux/kiro.md#统一回归) · [原生隔离探针](../../../../../scripts/acp_skill_coexistence/kiro_linux_acceptance.py)

分别归档实际 OS、Rust host、适配器版本与摘要、源码版本、命令、退出码、有效用例数及脱敏的 `acp-bound-runtime` 和 `acp-bound-result`。选模拒绝记录实际推理请求数，请求协议和认证布尔值不适用。原生回环和真实账户分别记录实际执行的分支、请求协议与认证布尔值。
