# GLM ACP Agent Linux 验收

状态为待统一回归。历史 macOS arm64 实测和 Linux 托管设计见 [GLM 1.17.1 验收记录](../glm-acp-agent.md)。本轮编写正式网关验收驱动和单元测试，未执行 Cargo、单元测试或 Linux 实机验证。

| Linux 目标 | 固定制品 | `cli_local` | `session_model` | 挂载及撤权 |
| --- | --- | --- | --- | --- |
| GNU x86_64 | v5 待实测 | 待回环闭环 | 待回环闭环 | 待回归 |
| GNU aarch64 | v5 待实测 | 待回环闭环 | 待回环闭环 | 待回归 |
| 其他架构或 libc | 托管安装与发现拒绝 | 显式本机命令沿用原有配置 | 拒绝 | 托管投影与 Skill 视图拒绝 |

正式安装来自网关 `/desktop/acp-install/glm-acp-agent`。两种 GNU 架构共同使用 npm `glm-acp-agent@1.17.1` 完整性约束、固定 JS 入口和空参数。验收重读 `/global/config/acp/defaults` 与模型来源能力。安装前及 v5 文件被篡改时应隐藏会话模型能力。安装使用 [v5 宿主 MCP 清单](../../../../../patches/acp-model-source/glm-acp-agent/linux-host-mcp.json)。[v4 会话模型清单](../../../../../patches/acp-model-source/glm-acp-agent/linux-session-model.json)留作旧版摘要对照。

正式入口验收用两个独立回环上游区分模型来源，覆盖流式首轮与续轮、跨会话隔离、取消后续轮、网关重启后语境与模型来源恢复、错误供应商标识、已启动会话拒绝换源。挂载验收核对原生只读技能、选中技能及附件回读、同会话撤除后的目录与回读、受审 MCP 的一次批准及一次拒绝，以及权限队列和子进程清理。撤除后的原始工作区文件仍受 GLM 原生读取权限约束。

独立专项覆盖会话 MCP 挂载及撤除、项目与会话 MCP 共存、运行中撤权与旧批准重放，以及独立的只读 Skill 同会话撤除。真实 Z.AI 登录、套餐额度与授权、付费模型请求、分叉及档位、缺凭据拒绝和 DEB/RPM 均缺本轮 Linux 证据。两种架构均待记录实际 Node 版本与摘要、网关及制品摘要、阶段断言数、权限与子进程清理结果。

## 统一回归

在 GNU x86_64 和 aarch64 的非 root 环境各运行一遍。每项专项输出单独归档。

```sh
python3 scripts/cargo_slot.py cargo test -j 1 -p acp-agent-registry --lib acp_linux_glm_acp_agent_
python3 -m unittest discover -s scripts/tests -p 'test_glm_acp_agent_linux_acceptance.py'

python3 scripts/cargo_slot.py sh -c '
  cargo build -j 1 -p vw-cli -p vw-acp --bin shiju --bin acp --bin aionrs-acp || exit
  out="target/acp-linux-evidence/$(uname -m)/glm-acp-agent"
  mkdir -p "$out" || exit
  python3 scripts/verify_acp_linux_backend.py --agent glm-acp-agent \
    --gateway-bin "$CARGO_TARGET_DIR/debug/shiju" --acp-bin "$CARGO_TARGET_DIR/debug/acp" \
    --aionrs-bin "$CARGO_TARGET_DIR/debug/aionrs-acp" --output "$out/backend.json"
  for mode in session-mount both-sources in-flight-revocation; do
    python3 scripts/verify_acp_linux_model_mounts.py --agent glm-acp-agent \
      --gateway-bin "$CARGO_TARGET_DIR/debug/shiju" --output "$out/$mode.json" "--$mode"
  done
  python3 scripts/verify_acp_skill_coexistence.py --agent glm-acp-agent \
    --gateway-bin "$CARGO_TARGET_DIR/debug/shiju" --output "$out/skill-removal.json" --glm-skill-removal
'
```
