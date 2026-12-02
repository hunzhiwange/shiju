# VT Code Linux 深度验收

固定版本为 VT Code `0.183.0`。正式网关安装与发现使用 `linux.json` 的原版制品、`acp` 参数和两个 ACP 环境开关。安装校验归档和可执行文件摘要。发现复核当前架构的可执行文件摘要。原生工具路径要求当前会话已授权全访问。

| Linux GNU 架构 | 固定入口 | 原版网关回环验证 | 托管制品和隔离 |
| --- | --- | --- | --- |
| `x86_64` | 上游归档与可执行文件摘要均已固定 | 待回归 | 缺补丁制品摘要、原生 Bubblewrap 与会话验收 |
| `aarch64` | 上游归档与可执行文件摘要均已固定 | 待回归 | 缺补丁制品摘要、原生 Bubblewrap 与会话验收 |

正式验收驱动通过网关检查安装两次后的发现结果、摘要损坏时的拒绝和还原后的发现。原版 `cli_local` 通过私有回环模型检查请求模型、已安装进程身份、网关 SSE 多轮、取消后续轮、网关重启后的历史以及进程清理。模型夹具复用 VT Code 的非流式 Chat Completions 合同。供应商账户登录、实际授权及付费模型请求尚无 Linux 验收证据。

`linux.json` 的 `managed_source_candidate` 固定了候选源码、锁文件和五个补丁。Unix relay 补丁将固定 HTTP origin 送到私有 Unix socket，bearer 补丁从只读挂载的请求级 TOML 取凭据。审批补丁限制为单次批准，并为投影 MCP 转发保留原调用 ID。源码合同核对不构成发行物或宿主沙箱证据。原版入口的 `session_model`、选中技能和会话 MCP 仍由生产入口拒绝。验收驱动记录这些拒绝，以及原生会话撤回全访问后的拒绝。

每种架构需在非 root 原生 Linux GNU 宿主分别确认 Bubblewrap、用户命名空间和 seccomp 可用，并以补丁制品验证只读配置、Unix socket、单请求身份、工具实际批准与拒绝、撤权以及 socket、进程与挂载清理。补齐制品摘要和对应架构的正式路径证据后再调整生产门控。原版回环模型与拒绝路径的验收命令如下。

```sh
python3 scripts/cargo_slot.py sh -c 'cargo build -j 1 -p vw-cli -p vw-acp --bin shiju --bin acp --bin aionrs-acp && mkdir -p "target/acp-linux-evidence/$(uname -m)" && python3 scripts/verify_acp_linux_backend.py --agent vtcode --gateway-bin "$CARGO_TARGET_DIR/debug/shiju" --acp-bin "$CARGO_TARGET_DIR/debug/acp" --aionrs-bin "$CARGO_TARGET_DIR/debug/aionrs-acp" --output "target/acp-linux-evidence/$(uname -m)/vtcode.json"'
```

本轮仅实施并编写测试。Cargo、单元测试、验收驱动及两架构实机验证留待统一回归。

[Linux 制品合同](../../../../../patches/acp-model-source/vtcode/linux.json) · [候选源码补丁](../../../../../patches/acp-model-source/vtcode/README.md) · [既有 VT Code 验收](../vtcode.md)
