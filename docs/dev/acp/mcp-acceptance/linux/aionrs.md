# aionrs Linux 验收记录

状态为已阻塞。Linux GNU `x86_64` 和 `aarch64` 均缺正式双制品与安全边界证据。

| 能力 | x86_64 | aarch64 | 缺口 |
| --- | --- | --- | --- |
| 官方安装和网关发现 | 待验 | 待验 | 需固定的桥接与引擎制品、各自 SHA-256、目标 ABI 和安装记录。现有网关一键安装没有 Linux aionrs 合同。 |
| `cli_local` | 待验 | 待验 | 需原生引擎通过 `ready` 握手，观察正式网关会话发出的模型请求、流式多轮和取消后续轮。 |
| `session_model`、只读技能、MCP 审批 | 门控 | 门控 | 托管引擎和 MCP 启动目前依赖 `/usr/bin/sandbox-exec`。Linux 需要等效的文件、进程、回环网络和授权隔离，以及匹配架构的制品。 |
| 恢复、分叉和清理 | 待验 | 待验 | 桥接声明原生 `session/load` 不可用。需分别验证网关回放、分叉拒绝、取消和退出时的引擎与 MCP 清理。 |
| 供应商登录或真实模型 | 待验 | 待验 | 需授权账号或模型凭据和原生请求记录。回环模型夹具单列。 |

仓库编译的 `aionrs-acp --version` 报告 ShiJu 包版本。原生引擎 `aionrs` 则使用固定上游版本 `0.2.11`，版本还须经 JSON Stream 的 `ready.version` 确认。固定源为 `8e61a90329fa9f67c4fdf7e97fe02c24dba33f75`，源码 SHA-256 为 `102f0682858a4f02b505b0413578a0de508a1837cd7b93e5626643d63dd06688`。

只读技能补丁 `read-only-skills.patch` 属于既有托管合同。Linux 候选探针新增对 `target` 和 `linux_mcp_patch_sha256` 的校验，同时保留现有源码、只读补丁和两个 ELF 制品的摘要检查。候选回执用于核对测试输入。正式安装仍需按架构固定可信制品和来源。Linux 隔离启动器接通后须在托管引擎启用 `SHIJU_AIONRS_MCP_CALL_ID=1`，再用现有 `aionrs.py` 断言取证只读挂载、同 ID 续轮、批准一次、拒绝零次和撤权。

Linux MCP broker 已接线，按工具名称、参数和 `_meta.shijuCallId` 消费一次性批准。单元测试覆盖缺失 ID、错误 ID、错误名称和参数以及重放。macOS 保持现有协议。

当前实施阻塞在进程沙箱。引擎和 MCP 服务的生产启动仍依赖 `sandbox-exec`。现有 Bubblewrap 私有中继只提供 Unix 套接字和空只读工作区，aionrs 引擎使用回环 HTTP，需要工作区、私有可写状态和只读技能视图，MCP 服务也需要独立的只读工作区及无网络约束。任务 2、3 已接入独立分发入口，目前安装仍标为不可用，Linux 模型与挂载入口继续拒绝。

正式入口驱动读取网关安装指令、检查安装拒绝，解析默认桥接命令并直接验证该桥接的 ACP `initialize`，同时对照网关模型来源门控。桥接握手阶段尚未启动原生引擎。驱动将完整会话及关联阶段记录为阻塞。DEB/RPM 实际分发由任务 47 取证。

本轮只实施代码并编写测试。Cargo、单元测试和 Linux 实机验证留待统一执行。两种架构的执行次数和通过断言数均为零。

```sh
python3 scripts/cargo_slot.py cargo test -j 1 -p vw-acp --test onboarding_aionrs acp_linux_aionrs_
python3 scripts/cargo_slot.py cargo test -j 1 -p llm-runtime --lib acp_linux_aionrs_
python3 scripts/cargo_slot.py cargo test -j 1 -p acp-server --lib acp_linux_aionrs_
python3 -m unittest discover -s scripts/tests -p test_aionrs_linux_candidate.py
python3 scripts/cargo_slot.py sh -c 'cargo build -j 1 -p vw-cli -p vw-acp --bin shiju --bin acp --bin aionrs-acp && python3 scripts/verify_acp_linux_backend.py --agent aionrs --gateway-bin "$CARGO_TARGET_DIR/debug/shiju" --acp-bin "$CARGO_TARGET_DIR/debug/acp" --aionrs-bin "$CARGO_TARGET_DIR/debug/aionrs-acp" --output "target/acp-linux-evidence/$(uname -m)/aionrs.json"'
```
