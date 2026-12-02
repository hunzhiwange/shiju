# Qoder Linux 验收

正式网关安装使用固定的 `@qoder-ai/qodercli@1.1.88` 和当前架构的同版 ripgrep。npm 归档完整性、补丁后的 bundle、绑定模块及 helper 摘要均由契约固定。安装在私有目录应用基础补丁和 Linux overlay，校验后原子发布。发现、已安装状态和启动复核同一入口及 `--acp` 参数。受管目录损坏时拒绝自动回退，显式配置的外部 CLI 继续按原生权限语义运行。 [Linux 制品清单](../../../../../patches/acp-model-source/qoder/linux.json) · [Linux overlay](../../../../../patches/acp-model-source/qoder/apply-linux.py)

| GNU 架构 | 已固定的 npm helper | 安装、网关与候选实测 |
| --- | --- | --- |
| `x86_64` | `@qoder-ai/qodercli-ripgrep-linux-x64@1.1.88` | 待回归 |
| `aarch64` | `@qoder-ai/qodercli-ripgrep-linux-arm64@1.1.88` | 待回归 |

## 正式网关

- 探针检查冷装、重复安装、摘要与 ELF 架构、篡改后的拒绝以及还原后的发现。下载中断后的重试与两架构上的 Node.js、npm 和 glibc 实际运行版本待记录。
- `cli_local` 使用 Qoder 的原生认证和模型权益，桌面网关原生工具要求当前全访问授权。探针检查授权撤销在网关重启后仍生效。真实登录、账号模型权益、网关首轮和续轮、取消、重启恢复及断连后的生产子进程清理待在获授权的账号与双架构宿主上验证。
- 两个架构均拒绝 `session_model` 和显式 Skill/MCP 挂载。启用前需验证执行端逐次消费当前会话审批、撤权和恢复后的策略重查、原生工具副作用隔离，以及 MCP 的进程、网络与凭据隔离。Qoder 的 ACP 模式与 overlay 的单次批准、调用 ID 传递只是这条链路的一部分。HTTP/SSE、分叉和计划模式的 Linux 行为也待取证。 [Darwin 历史记录](../qoder.md)

## 私有候选

探针使用网关安装的同一固定制品，直接启动 Qoder ACP 私有候选。回环模型核对绑定模型、流式续轮、取消后续轮、重启回放、恢复后的模式降级与模型保持。只读夹具核对原生与选中 Skill、未选 Skill 隔离、MCP 单次批准、拒绝零次执行、模型与 MCP 调用 ID 对齐、绑定环境遮蔽和进程收尾。该候选使用同一私有配置目录复验恢复。生产请求还需验证按会话授权重建和回收绑定。两架构的相关生产阶段在报告中保留为 `blocked`。

本轮未运行 Cargo、单元测试或实机验收。统一回归在两个非 root GNU Linux 原生环境各执行一次并归档报告。报告保存制品及驱动版本对应的断言、效果和拒绝计数，安装断言以清单摘要为准。

```sh
python3 scripts/cargo_slot.py cargo test -j 1 -p acp-agent-registry --lib acp_linux_qoder_
python3 scripts/cargo_slot.py cargo test -j 1 -p llm-runtime --lib acp_linux_qoder_
python3 scripts/cargo_slot.py sh -c '
  cargo build -j 1 -p vw-cli -p vw-acp --bin shiju --bin acp --bin aionrs-acp &&
  python3 scripts/verify_acp_linux_backend.py --agent qoder \
    --gateway-bin "$CARGO_TARGET_DIR/debug/shiju" --acp-bin "$CARGO_TARGET_DIR/debug/acp" \
    --aionrs-bin "$CARGO_TARGET_DIR/debug/aionrs-acp" \
    --output "target/acp-linux-evidence/$(uname -m)/qoder.json"'
```
