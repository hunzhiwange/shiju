# Claude ACP Linux 验收

本轮实现验收驱动并补写 Linux 门控和模型候选隔离单元测试。Linux GNU `x86_64` 与 `aarch64` 均待回归，目前没有实测结果、实际断言计数或安装后摘要。Darwin 的历史证据见 [Claude 动态挂载](../claude.md) 和 [原生工具与 MCP 共存](../../mcp-policy-audit/coexistence/claude.md)。

| 对象 | x86_64 GNU | aarch64 GNU |
| --- | --- | --- |
| ACP 0.26.0 / SDK 0.2.96 / Code 2.1.96 | 私有 npm 安装和正式网关发现待执行。核验 SDK 内置 `cli.js`，排除平台包抢占 | 同左，独立执行 |
| ACP 0.31.0 / SDK 0.2.119 / Code 2.1.119 | 待核验 `@anthropic-ai/claude-agent-sdk-linux-x64`、ELF 架构和实报版本 | 待核验 `@anthropic-ai/claude-agent-sdk-linux-arm64`、ELF 架构和实报版本 |
| `cli_local` | 待验证 0.26.0 的真实回环 Messages、原生 Skill/Read、流式续轮、取消和网关重启后的恢复 | 同左，独立执行 |
| `session_model` | 保持生产拒绝。需补原生 Messages 网关证据，转换路径另需 0.26.0 的兼容验证 | 同左，独立执行 |
| 会话挂载和审批 | 保持所选 Skill 和 MCP 的生产门控。待核验 STDIO 拒绝，以及后续的 HTTP/SSE、独立计划确认、当前授权撤除与恢复 | 同左，独立执行 |

驱动使用公共单 key 验收入口。npm 只在私有目录内安装固定版本，禁用安装脚本，并在运行引擎版本探针前核验 adapter、SDK 和引擎文件。网关从测试进程的 PATH 发现 0.26.0，并以正式选源接口和会话接口调用该入口。一键安装的版本范围、归档摘要、失败重试和异常缓存恢复仍待验证。0.31.0 本轮仅安排制品身份核验，其正式网关会话和档位回归仍缺。

原生 Skill 展开和 Read 复用 Messages 调用 ID 关联探针。两个回环端口使用不同的临时凭据，检查原生 CLI 流量与受管候选流量各自只到达对应端口。网关退出后才把私有 0.26.0 副本改成 model-only 候选，核对补丁摘要并直连两轮。该候选复用 [现有 GNU 补丁](../../../../../patches/acp-model-source/claude/README.md)，其 SDK 路径禁用工具与挂载。候选结果只计为诊断断言。

新增断言覆盖 Linux 的所选 Skill/MCP 和受管来源拒绝，以及候选凭据白名单、恢复和分叉拒绝。MCP 成功与拒绝计数、独立计划确认、授权撤除与恢复、拒绝时同 ID 结果回填仍需逐架构证据。现有候选缺少 MCP 最终派发所需的调用 ID，见上方补丁说明。供应商账号与付费模型未验收，统一回归可使用回环夹具补离线证据。

## 复跑

```sh
python3 scripts/cargo_slot.py cargo test -j 1 -p llm-runtime --lib acp_linux_claude_
(cd patches/acp-model-source/claude && node model-only.test.mjs)
python3 scripts/cargo_slot.py sh -c 'cargo build -j 1 -p vw-cli -p vw-acp --bin shiju --bin acp --bin aionrs-acp && python3 scripts/verify_acp_linux_backend.py --agent claude --gateway-bin "$CARGO_TARGET_DIR/debug/shiju" --acp-bin "$CARGO_TARGET_DIR/debug/acp" --aionrs-bin "$CARGO_TARGET_DIR/debug/aionrs-acp" --output "target/acp-linux-evidence/$(uname -m)/claude.json"'
```

两个目标均使用非 root 的 Linux GNU 环境。公共报告记录源码、网关摘要和分阶段断言计数。受管来源及所选挂载保持阻塞时，报告应保留这些阶段的缺口。
