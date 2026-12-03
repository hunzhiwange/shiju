# aionrs Linux 验收记录

状态为已阻塞。Linux GNU `x86_64` 和 `aarch64` 的只读候选启动调用方已实现，正式双制品、安全边界和网关行为仍缺证据；生产安装、模型和挂载门控保持关闭。

| 能力 | x86_64 | aarch64 | 缺口 |
| --- | --- | --- | --- |
| 官方安装和网关发现 | 待验 | 待验 | 需固定的桥接与引擎制品、各自 SHA-256、目标 ABI 和安装记录。现有网关一键安装没有 Linux aionrs 合同。 |
| `cli_local` | 待验 | 待验 | 需原生引擎通过 `ready` 握手，观察正式网关会话发出的模型请求、流式多轮和取消后续轮。 |
| `session_model`、只读技能、MCP 审批 | 门控 | 门控 | Linux 候选已使用受限 Bubblewrap 与私有 Unix 转发；仍需匹配架构的受审制品、进程/exec 边界审查和各项行为证据。 |
| 恢复、分叉和清理 | 待验 | 待验 | 桥接声明原生 `session/load` 不可用。需分别验证网关回放、分叉拒绝、取消和退出时的引擎与 MCP 清理。 |
| 供应商登录或真实模型 | 待验 | 待验 | 需授权账号或模型凭据和原生请求记录。回环模型夹具单列。 |

仓库编译的 `aionrs-acp --version` 报告 ShiJu 包版本。原生引擎 `aionrs` 则使用固定上游版本 `0.2.11`，版本还须经 JSON Stream 的 `ready.version` 确认。固定源为 `8e61a90329fa9f67c4fdf7e97fe02c24dba33f75`，源码 SHA-256 为 `102f0682858a4f02b505b0413578a0de508a1837cd7b93e5626643d63dd06688`。

只读技能补丁 `read-only-skills.patch` 属于既有托管合同。Linux 候选探针校验 `target`、`linux_mcp_patch_sha256` 和 `linux_relay_patch_sha256`，同时保留现有源码、只读补丁和两个 ELF 制品的摘要检查。候选回执用于核对测试输入。正式安装仍需按架构固定可信制品和来源。私有配置补丁在运行时线程建立前启用 `SHIJU_AIONRS_MCP_CALL_ID=1` 和只读技能开关。仍须用现有 `aionrs.py` 断言取证只读挂载、同 ID 续轮、批准一次、拒绝零次和撤权。

Linux MCP broker 已接线，按工具名称、参数和 `_meta.shijuCallId` 消费一次性批准。单元测试覆盖缺失 ID、错误 ID、错误名称和参数以及重放。macOS 保持现有协议。

2026-12-03 已接通候选启动边界：`acp-server/src/aionrs/linux.rs` 复用 `prepare_restricted_stdio` 和 `PrivateStdioRelay`。引擎工作区为请求独占的只读副本，选中技能从已经绑定的工作区目录复制到独立只读视图。私有状态可写，模型/MCP 请求通过同一请求的 Unix 转发到原有、仍负责授权与撤权的网关回环监听。无监听或无效绑定均拒绝，不回退到宿主网络。独立 MCP 子进程使用另一份只读工作区与自己的 scratch，不接入模型或 MCP 套接字。取消时先结束并回收引擎，再关闭 broker 和转发；Drop 负责终止所属进程组。

`linux-unix-relay.patch` 为固定上游增加 OpenAI 与 Streamable HTTP 的 Unix 请求客户端，固定沙箱套接字 `/run/shiju/relay.sock` 和逻辑 origin `http://127.0.0.1:1`，禁用代理与重定向。只读 `/run/shiju/config/aionrs-env.json` 仅包含 schema、所选模型和请求中继令牌；补丁在创建 Tokio 线程前读取并校验，不通过 argv 或宿主环境传入真实供应商凭据。该补丁 SHA-256 为 `5742960572da1ce9a8c15f65efb198bcee5c1789a55f8aa088b67c9e66b46100`。候选回执必须绑定此摘要。

剩余实施缺口：尚无宿主写回合同，因此 Linux 候选明确拒绝 `Write`/`Edit`，不宣称可写工具支持。RustCodeGraph 的 macOS 软链接视图不可直接复用，Linux 明确拒绝该挂载，等待一致的私有 SQLite 快照和参数映射。工作区复制拒绝符号链接、硬链接、套接字和非普通文件，排除 `.git`、`.env`、`.aionrs.toml`，限制 64 MiB、4096 项和 64 层；不支持的工作区拒绝。引擎和 MCP 已启用共享 `threads_only` 选项，保留运行时线程并拒绝 fork/非线程 clone；此层仍不能区分首次 exec 和后续 exec，exec 边界尚待审查，不能据候选接线声称与 Seatbelt 完全等效的隔离。任务 2、3 的生产分发仍拒绝缺证能力。

正式入口驱动读取网关安装指令、检查安装拒绝，解析默认桥接命令并直接验证该桥接的 ACP `initialize`，同时对照网关模型来源门控。桥接握手阶段尚未启动原生引擎。驱动将完整会话及关联阶段记录为阻塞。DEB/RPM 实际分发由任务 47 取证。

本轮按快速实施仅编写代码与独立测试，未运行 Cargo、单元测试或实机探针。轻量检查：固定上游源码归档 SHA-256 已核对，三个补丁按顺序以 `patch --batch --fuzz=0 -p1` 应用退出 0；Python AST 语法检查及本次 diff 空白检查通过。这些不是行为验收；两种 Linux 架构的执行次数和通过断言数仍为零。

```sh
python3 scripts/cargo_slot.py cargo test -j 1 -p vw-acp --test onboarding_aionrs acp_linux_aionrs_
python3 scripts/cargo_slot.py cargo test -j 1 -p llm-runtime --lib acp_linux_aionrs_
python3 scripts/cargo_slot.py cargo test -j 1 -p acp-server --lib acp_linux_aionrs_
python3 -m unittest discover -s scripts/tests -p test_aionrs_linux_candidate.py
python3 scripts/cargo_slot.py sh -c 'cargo build -j 1 -p vw-cli -p vw-acp --bin shiju --bin acp --bin aionrs-acp && python3 scripts/verify_acp_linux_backend.py --agent aionrs --gateway-bin "$CARGO_TARGET_DIR/debug/shiju" --acp-bin "$CARGO_TARGET_DIR/debug/acp" --aionrs-bin "$CARGO_TARGET_DIR/debug/aionrs-acp" --output "target/acp-linux-evidence/$(uname -m)/aionrs.json"'
```
