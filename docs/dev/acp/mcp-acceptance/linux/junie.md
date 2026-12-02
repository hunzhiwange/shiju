# Junie Linux 验收

网关沿用 Junie 26.11.2（4100.5）的 GNU Linux 托管入口 `junie-app/bin/junie --acp=true`。固定安装在私有目录下载和解包，校验归档 SHA-256、入口的 ELF 架构与执行权限，再核对应用及随包 Java 运行时的整树摘要后原子发布。重复安装和竞争发布复用通过相同校验的结果。发现与启动使用同一整树校验，托管目录中的其他命令会被拒绝。手工配置的独立命令沿用现有规则。 [JetBrains 4100.5](https://github.com/JetBrains/junie/releases/tag/4100.5) · [固定制品清单](../../../../../patches/acp-model-source/junie/linux-artifacts.json)

| GNU 架构 | 归档 SHA-256（清单预期） | 入口 SHA-256（清单预期） | 本轮实测 |
| --- | --- | --- | --- |
| `x86_64` | `a1843e6f744c21ba64dd04b75688359f20156bad9aa58ebb1b14b21c98773d11` | `66d310525485f7f662532b9f9ed16203559d01ee6b0aecfac6dc69025667eecd` | 待回归 |
| `aarch64` | `b35af126bc488f5830650e93a008d537fd6e4e1de372cd7b76e9fa86d8c85b04` | `1b224ff2980c7b0ac994950d26af15496cc5f7d9ccde90468b19a010793de0dd` | 待回归 |

两种架构均需验证 GNU 用户态、随包 JVM 实际加载、非交互 PATH、冷装、重复安装、下载失败后重试和篡改拒绝。安装依赖 `curl`、`python3` 和对固定发行归档的访问。本轮未运行 Cargo、单元测试或实机验收。表中摘要为制品清单值。

## 分阶段取证

- **原生模型与账号**。单 key 驱动在私有 HOME 里写入原生自定义模型配置。网关按原生 `cli_local` 启动固定入口并读取来源和会话绑定。回环必须收到指定模型的流式请求，网关答复必须带回本轮随机值。驱动还检查未获全访问时拒绝、同会话续轮、取消后继续、重启后恢复及子进程清理。两种架构的 Junie 自定义模型配置加载和完整协议流程待实测。JetBrains 登录、授权方式和实际付费模型请求需在两种架构上另以获授权账号验收。 [原生自定义模型](https://junie.jetbrains.com/docs/custom-llm-models.html)
- **受管模型绑定**。两种架构的 `session_model` 均保持关闭。探针检查能力和选模拒绝。缺少 Linux 私有启动器、固定模型回读与回环出站隔离的证据。现有 launcher 使用 Darwin 的签名验证和 Seatbelt。
- **技能、MCP 和权限**。两种架构的显式挂载保持关闭。探针核对技能目录、stdio MCP 和原生工具权限拒绝，并检查模型请求与 MCP 执行均为零。HTTP/SSE 传输能力、同端口转发、只读技能目录、工具批准和拒绝的实际执行计数、原调用 ID 续轮、撤权后恢复或分叉、隔离和清理均待双架构取证。共享报告将这些缺证阶段标为 `blocked`。 [Darwin 网关与桥接证据](../junie.md)

## 统一回归

在两个 GNU 原生架构上分别执行，按架构归档脱敏 JSON。单 key 报告记录网关和驱动摘要、阶段断言、效果和拒绝数量。安装探针核对固定入口、应用配置与 JAR 摘要。

```sh
python3 scripts/cargo_slot.py cargo test -j 1 -p acp-agent-registry --lib acp_linux_junie_
python3 scripts/cargo_slot.py cargo test -j 1 -p llm-runtime --lib acp_linux_junie_
python3 -m unittest discover -s patches/acp-model-source/junie -p '*_tests.py'
python3 scripts/cargo_slot.py sh -c '
  cargo build -j 1 -p vw-cli -p vw-acp --bin shiju --bin acp --bin aionrs-acp &&
  python3 scripts/verify_acp_linux_backend.py --agent junie \
    --gateway-bin "$CARGO_TARGET_DIR/debug/shiju" --acp-bin "$CARGO_TARGET_DIR/debug/acp" \
    --aionrs-bin "$CARGO_TARGET_DIR/debug/aionrs-acp" \
    --output "target/acp-linux-evidence/$(uname -m)/junie.json"'
```
