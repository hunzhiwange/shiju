# Auggie 0.37.1 Linux 验收

Linux x86_64 GNU 和 aarch64 GNU 均待实机验收。本轮未执行 Cargo、单元测试或实机探针，两种架构均没有新增制品摘要、会话计数或登录结果。[macOS 既有证据](../../skill-coexistence/auggie.md)

| 路径 | x86_64 GNU | aarch64 GNU | 当前入口与证据缺口 |
| --- | --- | --- | --- |
| 原生 ACP 安装与发现 | 安装门控、发现待验证 | 安装门控、发现待验证 | 正式安装接口拒绝未审查的发行物。探针用仓库已固定的 npm 归档暂存原生入口，经正式网关回读 `auggie --acp`，再执行独立 `initialize`。此路径只提供发现与握手诊断。 |
| `cli_local` | 缺账号及会话证据 | 缺账号及会话证据 | 网关允许保存原生模型来源。私有验收环境无供应商登录状态，原生握手不能证明正式网关执行过模型请求。登录、授权以及实际请求单独验收。 |
| `session_model` | 生产门控拒绝 | 生产门控拒绝 | 探针要求正式能力查询返回 `unsupported_cli`，并要求新会话提交选择时返回对应的 HTTP 400。两种架构均缺经正式安装、发现、选模和启动的受审中继入口。 |
| 技能、MCP 与审批 | 生产门控拒绝 | 生产门控拒绝 | 原生本地技能由供应商控制。选中技能追加和受限 MCP 需要 Linux 宿主隔离、宿主批准与 MCP 请求 ID 关联。现有候选补丁仅为受限调用附带原始工具调用 ID。 |
| 多轮、恢复、取消与清理 | 待验证 | 待验证 | 需记录真实模型续轮、进程重启后的续接、取消后续轮、工作区及根外文件权限和 ACP、中继及 MCP 子进程清理。当前探针仅检查其启动的私有网关及原生握手进程的清理。 |

原生探针只暂存经 `contracts.json` 中的 npm SHA-512 和原始入口 SHA-256 核验的 Node.js 入口和包清单。供应商清单要求 Node.js 20 或更高版本，并声明可选原生依赖 `node-pty@1.2.0-beta.14`。正式安装仍缺双架构的完整包布局审查，包括 `node-pty` 制品或经审查的无 PTY 合同，探针跳过该可选依赖。

2026-12-03 快速实施补充（未运行验证）：原生诊断先检查 PATH 中 Node.js 的成功版本输出，要求稳定版本 20 及以上；缺失、旧版、预发行版本、非零退出和超时统一记为 `runtime_unavailable`。归档先完整校验，再在同目录私有暂存区写入并原子发布。写入失败清理暂存目录，重试只复用与已核验归档逐字节一致且入口可执行的完整缓存；残缺、改写、额外文件或符号链接缓存明确拒绝且不覆盖。新增独立 Python 用例覆盖上述边界，未运行单元测试、Cargo 或实机探针。

### 共享启动边界交接

任务 4 已提出固定 Unix socket 加独立网络命名空间的公共方案。已为 Auggie 补写候选 `linux-http.mjs`，并由 `apply-linux.py` 在 v2 摘要与唯一锚点通过后注入候选模型桥。它保留逻辑回环 URL，只通过 `SHIJU_AUGGIE_RELAY_SOCKET` 指向的同 UID、无组/其他权限的真实 socket 请求固定模型路由；禁止 TCP/DNS 回退及重定向，传递取消信号和流式响应。生产桥及生产合同未修改。Node Unix HTTP 独立用例已编写，未执行；原生供应商的认证 RPC 和 MCP HTTP 仍不能据此视为兼容，需由共享中继和隔离命名空间内代理完成各自正式接线。共享层还需提供固定 socket 挂载、环境白名单和撤销/退出清理，接口未落地前不注册 Linux 驱动。

已按公共接口补写 `linux-launch.mjs`：`prepare_restricted_stdio(已审 Node, ["/app/package/linux-launch.mjs", "--acp"], paths)` 的供应商侧入口固定模型文件 `/run/shiju/config/model.json`、供应商会话文件 `/run/shiju/config/session.json`、中继 `/run/shiju/relay.sock`、工作区 `/tmp/work`、技能 `/run/shiju/skills` 和私有历史 `/tmp/home/history`。skills 即使空选集也须提供空 staged 目录；HOME/history 同挂 state，不能再将宿主 history 路径传给供应商。launcher 从文件读模型并拒绝额外参数、非空 MCP 选择，令牌保留在文件。调用方仍需完成受审 Node/依赖封装与 staged 树（不能直接传现有含 symlink 的 SkillLease）、进程持有者和中继持有者接线；现有 `AuggieSandbox` 和正式 driver 尚未满足这些条件，继续拒绝。与当前共享消费者对齐的 call-ID 字段只是候选合同，不视为 MCP 已支持。

`crates/libs/acp-client/src/client/auggie_sandbox.rs` 当前只实现 Darwin `sandbox-exec`。Linux 启动接口至少接收现有 `AuggieSandbox` 的 `workspace`、私有 `home`、`launch`、会话 `history`、`skill_roots` 和唯一 `relay_port`，以及经注册表校验的入口与可信 Node 可执行文件。工作区和选中技能只读，私有 HOME 与 history 可写，launch 仅允许读取本次 `model.json`、`session.json`；Node、入口、桥及系统动态链接依赖需要最小只读可见性。禁止额外 fork/exec，网络只允许指定回环中继，取消时清理整组进程。仅提供文件绑定或通用回环网络访问不足以启用本驱动。

任务 8 的 Linux MCP 候选补丁已将原来的专属字段改为 `_meta["shijuCallId"]`，对齐 `crates/vw-agent/src/session/llm/acp/model_source/mimo_mcp.rs` 的共享审批消费者；原生和 Darwin 调用保持原路径。该文件的 `prepare` 仍只接受 Darwin arm64，并对 Auggie 使用 `VtcodeApproval::new(false)`，因此仅字段对齐仍不构成可用的 Linux 审批接线。Linux 分支必须启用 `require_call_id=true` 的严格台账，绑定当前租户/项目/会话与挂载版本、原 call ID、工具及完整参数；缺失、重放、拒绝、取消和撤权都不能执行供应商工具。该共享路径和共享启动实现均超出本任务文件职责，不能用候选补丁的存在代替接线。正式安装仍须获得双架构完整制品审查（或明确无 PTY 合同），供应商登录与付费模型请求另需授权；即使共享接口落地，缺证能力仍保留拒绝。

探针另在私有目录复制原包，依次执行 v2 补丁与 Linux MCP 补丁。后者先核验 v2 入口、模型桥摘要和唯一 MCP 锚点。候选文件留在私有目录，正式发现只接受本探针的原始入口。正式受限启动仍缺 Linux 宿主隔离和网关审批消费接线，需要约束文件与进程并将一次授权绑定到本次调用 ID、工具及参数。远程索引隔离、技能共存、符号链接拒绝以及批准一次和拒绝零次的 MCP 计数须在正式受限会话中取证。[Linux 候选补丁](../../../../../patches/acp-model-source/auggie/apply-linux.py) · [现有技能与续轮探针](../../../../../scripts/acp_skill_coexistence/auggie.py)

## 回归入口

在两种 GNU 目标上分别使用无 root 干净用户执行。

```sh
python3 scripts/cargo_slot.py sh -c 'cargo build -j 1 -p vw-cli -p vw-acp --bin shiju --bin acp --bin aionrs-acp && python3 scripts/verify_acp_linux_backend.py --agent auggie --gateway-bin "$CARGO_TARGET_DIR/debug/shiju" --acp-bin "$CARGO_TARGET_DIR/debug/acp" --aionrs-bin "$CARGO_TARGET_DIR/debug/aionrs-acp" --output "target/acp-linux-evidence/$(uname -m)/auggie.json"'
python3 scripts/cargo_slot.py cargo test -j 1 -p llm-runtime --lib acp_linux_auggie_
python3 -m unittest discover -s scripts/tests -p test_auggie_linux_acceptance.py
node --test patches/acp-model-source/auggie/linux-http.test.mjs patches/acp-model-source/auggie/linux-launch.test.mjs
```

当前正式探针检查原生安装发现、来源门控和自身进程清理。只要缺真实模型请求或其他阶段的证据，报告整体仍为未通过。
