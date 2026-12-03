# Kilocode 7.8.18 Linux 验收

2026-12-02。安装与验收代码已落地，双架构运行证据待统一回归。

2026-12-03：模型连接任务 85 已制备 v4 双架构固定制品并接入模型专用 Linux 监督器，详见 [实施记录](../../model-connection-acceptance/linux/kilocode.md)。v4 的 Chat 正向链路待回归；Skill/MCP 保持关闭。下文的 v3 摘要及选中 Skill/MCP 探针是前序候选合同，不能作为 v4 成功证据或当前安装预期。

## 固定制品

GNU Linux 的一键安装使用 Python 3、系统 curl 与固定 npm 制品。安装器在私有暂存目录核验 npm SRI、原始 ELF 和嵌入入口摘要，按现有补丁重建并核验最终 ELF，然后原子发布。默认入口为 `acp-runtime/kilocode-7.8.18-model-source-linux-v3/reviewed/kilocode`，参数为 `acp --pure`。网关发现和启动校验同一固定制品，已有官方启动配置可按原规则重新发现。保留显式自定义命令语义。固定安装校验失败时拒绝发现与启动，安装端保留损坏现场，移除损坏的版本目录后可重新安装。

| 架构 | 固定 npm 包 | 预期补丁 ELF SHA-256 | glibc 符号基线 |
| --- | --- | --- | --- |
| x86_64 | `@kilocode/cli-linux-x64-baseline@7.8.18` | `3c37b0e6a23c9ae24d8d78a6a7b25f62fce2a4c9a688e0391b8cdf69a451ad67` | 2.30 |
| aarch64 | `@kilocode/cli-linux-arm64@7.8.18` | `b511073bf0706e06ed93c50e02d9cd13bf0c46743f13e47d79a20bee70800da3` | 2.30 |

包完整性、原始 ELF 和嵌入入口的固定摘要见 [linux.json](../../../../../patches/acp-model-source/kilocode/linux.json)。

## 证据缺口

| 能力 | x86_64 | aarch64 |
| --- | --- | --- |
| 安装与发现 | 待测干净用户环境的安装、重复安装、损坏拒绝及恢复发现 | 同项待测，使用独立 ARM64 制品 |
| `cli_local` | 待测当前完全访问授权下的真实 Chat Completions 请求、流式续轮、取消及网关重启恢复 | 同项待测 |
| `session_model` | 网关保持关闭。缺少 Linux 启动隔离、正式网关模型绑定与真实请求证据 | 同项缺证 |
| 原生模式与 effort | 独立候选探针检查版本公开的工作模式。若明确公布 high effort，则设置并检查实际模型请求的档位 | 同项待测 |
| 选中 Skill 与 MCP | 网关保持关闭。独立候选探针覆盖选中与未选 Skill、stdio MCP 批准和拒绝及调用 ID 关联。缺少正式网关的挂载与审批证据，以及 HTTP、恢复、分叉和运行中撤权验证 | 同项缺证 |
| 登录与真实供应商授权 | 未执行。回归驱动配置私有回环模型 | 未执行 |
| 清理 | 待确认网关、Kilocode、MCP 进程退出与审批队列清空 | 同项待测 |

原生 Plan/Build 模式与网关完全访问授权各自检查。已有受限启动器依赖 macOS Seatbelt。Linux 补丁中的桥接端口检查仍需 Linux 宿主隔离及下游 MCP 授权边界才能启用。

## 统一回归

本轮未调用 Cargo、未执行单元测试、未运行实机验收。分别在非 root 的 GNU Linux x86_64 与 aarch64 运行。报告按架构保存，并记录阶段计数和首个失败阶段。表中 SHA-256 是固定预期值，当前验证执行数为零。

```bash
python3 scripts/cargo_slot.py cargo test -j 1 -p acp-agent-registry --lib acp_linux_kilocode_
python3 scripts/cargo_slot.py cargo test -j 1 -p llm-runtime --lib acp_linux_kilocode_
python3 scripts/cargo_slot.py sh -c 'cargo build -j 1 -p vw-cli -p vw-acp --bin shiju --bin acp --bin aionrs-acp && python3 scripts/verify_acp_linux_backend.py --agent kilocode --gateway-bin "$CARGO_TARGET_DIR/debug/shiju" --acp-bin "$CARGO_TARGET_DIR/debug/acp" --aionrs-bin "$CARGO_TARGET_DIR/debug/aionrs-acp" --output "target/acp-linux-evidence/$(uname -m)/kilocode.json"'
```
