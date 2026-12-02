# siGit Code 1.7.10 Linux GNU 验收

| 架构 | 正式安装与发现 | 网关模型来源 | 会话、Skill 与 MCP |
| --- | --- | --- | --- |
| `x86_64` | 拒绝安装。缺本架构受审入口、制品摘要和安装回读。 | `cli_local` 和 `session_model` 均拒绝。缺网关启动和模型请求证据。 | Skill 与 MCP 门控关闭。缺同架构的恢复、审批及子进程清理证据。 |
| `aarch64` | 拒绝安装。缺本架构受审入口、制品摘要和安装回读。 | `cli_local` 和 `session_model` 均拒绝。缺网关启动和模型请求证据。 | Skill 与 MCP 门控关闭。缺同架构的恢复、审批及子进程清理证据。 |

内置 key 为 `sigit`。Linux 选择受管注册表的不可安装分支，默认命令为空。现有的宿主执行校验也会拒绝未经审查的手工入口。上游原包存在本地文件与终端回退路径，不能用来替代依赖宿主回调的构建。两种架构均未取得供应商账号登录、设备授权或真实付费模型证据。[历史宿主边界](../sigit.md) · [上游 ACP 会话实现](https://github.com/getsigit/sigit/blob/v1.7.10/crates/cli/src/main.rs)

## 私有候选

候选为 `sigit-1.7.10-model-source-v6/sigit --acp`。固定源码顺序应用 `host-boundary.patch`、`linux-skills.patch` 和 `linux-mcp.patch`。在相应 GNU 主机私下准备从固定源码按目标构建的 ELF。构建前核对归档和三个补丁的 SHA-256，保持上游 Cargo 锁文件并使用任务指定的槽位。将 ELF 和 `build-receipt.json` 放在仓库的 `target/acp-linux-evidence/<arch>/sigit-1.7.10-model-source-v6/`。收据须记录 `version`、`target`、`source_sha256`、`patch_sha256`（基础补丁）、`linux_patch_sha256`、`linux_mcp_patch_sha256` 和 ELF 的 `sha256`。在归档验收结果时保留这份脱敏收据。探针核对本机架构、版本、补丁摘要、ELF 摘要和固定参数，在独立临时目录启动候选。[固定源码及补丁清单](../../../../../patches/acp-model-source/sigit/linux.json)

公共验收驱动先向正式网关核对安装和模型来源拒绝。若准备了候选，驱动对同一个 ACP 会话执行流式多轮、取消后续轮和进程重启后的加载，并核对加载与分叉各自使用当前选集。回环模型验证原生 Skill 与显式 Skill 共存、未选条目及重定向文件不进入目录、选中附件经宿主读取，以及写入请求被宿主拒绝。MCP 夹具使用独立于模型的凭据，检查 SDK 发出的投影调用携带原调用 ID，批准一次执行一次，拒绝执行零次。关闭候选后核对各进程组已退出。候选阶段使用 ACP 测试宿主及回环 MCP 投影，正式网关的挂载、隔离、持续撤权和授权审批仍待取证。

## 统一回归

在两种非 root Linux GNU 主机分别执行。公共报告记录网关和 ACP 摘要，以及阶段请求、断言和拒绝计数。生产阶段仍标为阻塞，候选断言不能代替正式网关证据。本轮没有执行 Cargo、单元测试或实机验收。

```sh
python3 scripts/cargo_slot.py cargo test -j 1 -p llm-runtime --lib acp_linux_sigit_
python3 scripts/cargo_slot.py sh -c 'cargo build -j 1 -p vw-cli -p vw-acp --bin shiju --bin acp --bin aionrs-acp && mkdir -p "target/acp-linux-evidence/$(uname -m)" && python3 scripts/verify_acp_linux_backend.py --agent sigit --gateway-bin "$CARGO_TARGET_DIR/debug/shiju" --acp-bin "$CARGO_TARGET_DIR/debug/acp" --aionrs-bin "$CARGO_TARGET_DIR/debug/aionrs-acp" --output "target/acp-linux-evidence/$(uname -m)/sigit.json"'
```
