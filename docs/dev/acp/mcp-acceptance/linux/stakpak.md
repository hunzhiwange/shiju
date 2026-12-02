# Stakpak 0.3.88 Linux 验收

2026-12-02 补齐网关探针和受管 overlay 拒绝路径。Cargo、单元测试和实机验收留待统一回归。本轮执行的运行断言数为零。

## 固定入口

网关安装在暂存目录校验归档及可执行文件，校验后发布至 `acp-runtime/stakpak-0.3.88-linux-cli-local/stakpak`。默认发现和启动复核使用当前架构的同一摘要及固定参数 `acp`。探针覆盖冷装、重复安装、ELF 架构、摘要篡改拒绝和还原后发现。下载中断重试与实际 glibc 基线待验证。 [固定制品清单](../../../../../patches/acp-model-source/stakpak/linux-cli.json) · [上游发行](https://github.com/stakpak/agent/releases/tag/v0.3.88)

| Linux GNU 架构 | 固定归档 SHA-256 | 固定原版入口 SHA-256 |
| --- | --- | --- |
| `x86_64` | `1e923d6b632e6bda743b3f48c40914f657853478647c26d0a47729a7728490c6` | `5329d4d44afbc9df57d4c99fd9f066750bce81c73d0e459171e6610640321663` |
| `aarch64` | `8312b611b5a635ea7411555f082b0fb3b6d644f99007d2c6a1f30fc6c13e725d` | `0e549ba092f298ba7bebc57da1da8a8cb47ab9a71acbaca5d896a233d0c7c3c1` |

两种架构的 `cli_local` 均使用原版模型配置，桌面网关要求当前会话拥有全访问授权。探针通过私有回环核对模型 ID、流式 Chat Completions、原生只读工具结果的原模型调用 ID、同一网关会话续轮、取消后续轮，以及下一轮使用已撤销授权时零上游请求。重启后按同一会话检查实际请求中的历史。固定版的 `session/load` 设置原生会话 UUID 并回报模型，源码未恢复消息。仅能重新发消息时，报告仍将恢复标为缺证。正常及取消后的原生进程和网关清理待实测。真实供应商登录、账号授权及付费模型未验证。 [上游 ACP 实现](https://github.com/stakpak/agent/blob/v0.3.88/cli/src/commands/acp/server.rs)

## 受管 overlay

仓库通过固定源码归档及补丁记录供应商版本。`linux-managed-overlay.json` 固定 Linux 审批源码补丁和桥的输入、补丁及输出摘要。Linux 候选要求 ACP 文件回调，桥核对原生会话、工具调用 ID、精确参数、单次消费及撤权。网关拒绝将受管运行目录下的 overlay 或解析到该目录的绝对路径别名作为原版 CLI 启动。探针提交篡改入口和别名，通过安装状态、真实聊天拒绝与零执行标记共同取证。 [候选补丁清单](../../../../../patches/acp-model-source/stakpak/linux-managed-overlay.json) · [历史 macOS 验收](../stakpak.md)

| 能力 | `x86_64` | `aarch64` |
| --- | --- | --- |
| `session_model` | 网关关闭。缺少可信候选 ELF 摘要、Linux 文件和网络隔离、正式模型绑定与请求证据 | 同项缺证，需独立 ARM64 制品 |
| 显式 Skill / MCP | 网关拒绝。原版 `session/new` 未消费 MCP 定义。候选缺正式网关挂载、实际批准与拒绝、运行中撤权和 MCP 进程隔离证据 | 同项缺证 |
| 恢复、分叉和档位 | 探针检查原版重启后历史。分叉和档位待取得协议及实际请求证据 | 同项缺证 |

## 统一回归

在两种架构的原生 GNU Linux 非 root 环境各执行一次。报告保存阶段断言、效果、拒绝次数及网关和脚本摘要。Linux bridge 单元测试使用应用后的私有副本。

```sh
python3 scripts/cargo_slot.py cargo test -j 1 -p acp-agent-registry --lib acp_linux_stakpak_
python3 scripts/cargo_slot.py cargo test -j 1 -p llm-runtime --lib acp_linux_stakpak_

stage="$(mktemp -d)"
cp patches/acp-model-source/stakpak/{mcp.py,mcp_linux_test.py} "$stage"
cp patches/acp-model-source/poolside/mcp_bridge.py "$stage"
patch -d "$stage" -p1 < patches/acp-model-source/stakpak/linux-bridge.patch &&
  python3 "$stage/mcp_linux_test.py"
rm -rf "$stage"

python3 scripts/cargo_slot.py sh -c 'cargo build -j 1 -p vw-cli -p vw-acp --bin shiju --bin acp --bin aionrs-acp && mkdir -p "target/acp-linux-evidence/$(uname -m)" && python3 scripts/verify_acp_linux_backend.py --agent stakpak --gateway-bin "$CARGO_TARGET_DIR/debug/shiju" --acp-bin "$CARGO_TARGET_DIR/debug/acp" --aionrs-bin "$CARGO_TARGET_DIR/debug/aionrs-acp" --output "target/acp-linux-evidence/$(uname -m)/stakpak.json"'
```
