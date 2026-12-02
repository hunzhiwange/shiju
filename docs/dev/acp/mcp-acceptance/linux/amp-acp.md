# Amp ACP Linux GNU 验收

本次完成验收接线与 Linux 私有状态目录加固。统一回归尚未执行 Cargo、单元测试或实机验证。历史 macOS 记录见 [Amp ACP 验收](../amp-acp.md)。

## 固定制品

现有网关安装接口使用 `amp-acp@0.12.0` 与 `@sourcegraph/amp@0.0.1778732631-gc5875c`。Linux 版本目录为 `amp-acp-0.12.0-model-source-linux-v6`，入口为 `node_modules/.bin/amp-acp`，固定参数为空。安装器验证两个 npm 归档的 SHA-512，并在发布前校验适配器入口、控制桥、启动器和 ThreadWorker 的 SHA-256。实际摘要与 Node 版本计划在私有验收进程内核对，预期值见 [制品契约](../../../../../patches/acp-model-source/amp-acp/linux-runtime.json)。

| Linux GNU 架构 | 安装与发现 | `cli_local` | `session_model`、续轮、恢复、取消 | Skill、MCP、审批 |
| --- | --- | --- | --- | --- |
| `x86_64` | 固定安装路径已接入，缺同架构 HTTP 安装与摘要回读 | 受管版本拒绝源选择，待回读网关与 ACP 拒绝 | 正式入口关闭，缺同架构网关至真实 Worker 的流式与生命周期证据 | 正式入口关闭，缺同架构 Skill 挂载与完整审批证据，STDIO 缺隔离传输 |
| `aarch64` | 固定安装路径已接入，缺同架构 HTTP 安装与摘要回读 | 受管版本拒绝源选择，待回读网关与 ACP 拒绝 | 正式入口关闭，缺同架构网关至真实 Worker 的流式与生命周期证据 | 正式入口关闭，缺同架构 Skill 挂载与完整审批证据，STDIO 缺隔离传输 |

## 分阶段探针

- 经生产网关冷安装、重复安装和发现。校验固定入口与摘要，修改私有安装的桥文件后确认发现撤回，恢复原文件后重新发现。
- 经正式网关创建会话后读取模型能力，对两个来源提交显式选择，核对拒绝、连接状态和未写入的模型选择。候选运行时还检查 ACP 初始化无登录方式、无 HTTP/SSE MCP，且原生模型配置和非空 STDIO 选择被拒绝。
- 从正式安装产物直接启动候选 ACP。只替代模型上游和宿主 ACP 回调，核对绑定模型、长线程持久化、退出重启后的回放与续轮、取消后续轮，以及一批准一拒绝的工具结果与原调用 ID。核对进程环境中的凭据隔离、线程文件权限、以及适配器与 Worker 退出。报告中候选断言所在阶段仍为 `blocked`，直到取得正式网关证据。
- 供应商账号登录、真实付费模型、网关重启后的会话恢复、异架构或中断归档、获批 Skill 的可见性和撤除、MCP 挂载隔离及撤权，均待单独验收。NPM 下载需要联网，候选模型使用本地 Messages 回环。

## 重跑

在两种架构的非 root Linux GNU 主机分别从仓库根目录运行。

```sh
python3 scripts/cargo_slot.py sh -c 'cargo build -j 1 -p vw-cli -p vw-acp --bin shiju --bin acp --bin aionrs-acp && python3 scripts/verify_acp_linux_backend.py --agent amp-acp --gateway-bin "$CARGO_TARGET_DIR/debug/shiju" --acp-bin "$CARGO_TARGET_DIR/debug/acp" --aionrs-bin "$CARGO_TARGET_DIR/debug/aionrs-acp" --output "target/acp-linux-evidence/$(uname -m)/amp-acp.json"'
python3 scripts/cargo_slot.py cargo test -j 1 -p llm-runtime --lib acp_linux_amp_acp_
```
