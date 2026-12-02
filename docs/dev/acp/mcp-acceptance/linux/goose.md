# Goose Linux GNU 验收

正式 `cli_local` 安装锁定 Goose 1.57.0。网关按自身架构下载上游 CLI 归档，在私有目录校验归档、解包并核对可执行文件摘要。安装成功后原子发布，发现和启动使用同一二进制及固定参数 `acp`。受管条目失效时撤回发现。其它 Linux 架构或 libc 拒绝正式托管安装。已静态读取两种官方归档并核对其中的 ELF 架构和摘要。 [Goose 1.57.0 发行页](https://github.com/aaif-goose/goose/releases/tag/v1.57.0) · [固定制品清单](../../../../../patches/acp-model-source/goose/linux-artifacts.json) · [历史 macOS 验收](../goose.md)

| Linux GNU 架构 | 安装、发现与 `cli_local` | `session_model` | 会话 Skill、MCP 与审批 |
| --- | --- | --- | --- |
| `x86_64` | 已接入固定制品，待回归冷安装、重复安装、流式续轮、取消与进程重启后的恢复 | 生产拒绝，缺同架构补丁制品和正式网关私有中继证据 | 生产拒绝会话 Skill 与 MCP，缺同架构宿主权限回调、拒绝和撤权的正式网关证据 |
| `aarch64` | 已接入固定制品，待回归冷安装、重复安装、流式续轮、取消与进程重启后的恢复 | 生产拒绝，缺同架构补丁制品和正式网关私有中继证据 | 生产拒绝会话 Skill 与 MCP，缺同架构宿主权限回调、拒绝和撤权的正式网关证据 |

正式验收驱动检查安装路径、启动参数、版本和摘要。它临时改变私有副本权限，要求网关撤回发现，然后恢复权限并重新发现。模型夹具要求真实 Goose CLI 使用指定模型发送流式请求并携带前轮历史。驱动另行检查 `session_model` 能力查询及选择拒绝、选中 Skill 和 STDIO MCP 请求在模型和工具启动前被拒绝，以及取消后续轮、网关重启和子进程清理。

补丁候选用固定源码、基础补丁和 Linux 补丁构建。候选经真实 ACP 进程检查原生树读取、选中 Skill 和附件、未选 Skill 不可见、工具批准与模型调用 ID 关联，以及状态目录权限。重启后尝试更换工作目录必须失败，随后从原目录恢复并拒绝同一 MCP 工具的新调用。第三次启动撤除投影，检查原生技能仍可用，记录中只有初次批准的一次工具执行。候选使用回环上游及 ACP 测试宿主回调。正式网关的 `session_model`、挂载权限、HTTP MCP、分叉、跨租户和实机账号授权仍待取证。没有运行供应商登录或付费模型请求。 [Linux 会话补丁](../../../../../patches/acp-model-source/goose/linux-session.patch)

## 统一回归

分别在非 root GNU `x86_64` 和 `aarch64` 主机执行。正式安装需要 Python 3、curl 和 GitHub 发行下载访问。可选候选需要 Rust 工具链、目标架构的原生依赖和 `patch`。候选目录须为空或尚未创建。回环模型和工具夹具产生的结果按架构归档。正式能力仍关闭的阶段会记为 `blocked`，公共验收脚本预期退出码为 1。源码、补丁和运行时摘要可从固定清单及候选构建回执回读。

```sh
python3 scripts/cargo_slot.py sh -c 'python3 patches/acp-model-source/goose/install_linux.py "target/acp-linux-evidence/$(uname -m)/goose-candidate"'
python3 scripts/cargo_slot.py sh -c 'cargo build -j 1 -p vw-cli -p vw-acp --bin shiju --bin acp --bin aionrs-acp && python3 scripts/verify_acp_linux_backend.py --agent goose --gateway-bin "$CARGO_TARGET_DIR/debug/shiju" --acp-bin "$CARGO_TARGET_DIR/debug/acp" --aionrs-bin "$CARGO_TARGET_DIR/debug/aionrs-acp" --output "target/acp-linux-evidence/$(uname -m)/goose.json"'
python3 scripts/cargo_slot.py cargo test -j 1 -p acp-agent-registry --lib acp_linux_goose_
python3 scripts/cargo_slot.py cargo test -j 1 -p llm-runtime --lib acp_linux_goose_
```

本轮未运行 Cargo、单元测试或实机验收。
