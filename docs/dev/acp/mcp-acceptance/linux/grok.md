# Grok Build Linux 验收

固定入口为 Grok Build `1.0.77 (50ca579fa996)` 的 `bin/grok agent stdio`。网关以当前 GNU 架构从清单选择 npm 制品，校验原包 SHA-512、解压后的 ELF 架构及入口 SHA-256。安装需要 `/usr/bin/curl`、`/usr/bin/python3` 和支持 Brotli 的 Node。下载和解压在独立暂存目录完成，不运行 npm 生命周期脚本。入口通过校验后才原子发布。安装发现和 ACP 启动重新核对入口，损坏的托管缓存拒绝发现和覆盖。手工配置的本地命令仍走现有规则。[Linux 制品清单](../../../../../patches/acp-model-source/grok/linux-artifacts.json)

| Linux GNU 架构 | 固定入口 SHA-256 | 待补证据 |
| --- | --- | --- |
| `x86_64` | `b702950aa5827d855e493278ab6215a4e0f5bceb5bba6c6243a9f55cdd143b0a` | 正式安装、回环网关续轮与恢复、独立投影候选、供应商登录 |
| `aarch64` | `b30eee14a656124ef3c9da8577b5e783ef2cffabeb2b679c5c49633e77eed574` | 正式安装、回环网关续轮与恢复、独立投影候选、供应商登录 |

本轮仅写实现和测试。表内摘要为预期值。两种架构的 Cargo、单元测试和实机均留待统一回归。历史 `1.0.24` 和 Darwin 结果保留在原验收中。[Grok MCP 历史验收](../grok.md)

## 网关与投影候选

- 正式 Linux 网关走 `cli_local`，原生工具要求当前会话的全访问授权。回环场景检查安装和重复发现、损坏缓存拒绝、新会话与选模回读、流式续轮、不同会话历史隔离、取消后续轮、重启恢复和子进程退出。
- Linux 生产门控继续拒绝 `session_model`、额外技能目录及选中 MCP。单 key 验收检查拒绝，并保持相应阶段为缺证。候选通过独立目录启动真实原生进程，验证选中技能和本机技能读取、stdio 工具直接声明以及 Grok 原生审批。批准后检查相同调用 ID 的真实回环结果，拒绝后检查失败通知、取消终态和下游零执行。重新加载原会话并移除服务器后，检查模型目录和调用计数。
- 远程或混合挂载保留 Grok 原生发现与分派。混合候选检查 `search_tool` 和 `use_tool` 目录，并由 `use_tool` 执行本地只读夹具。带允许或拒绝名单的混合组合在转发会话请求前拒绝，远程服务的真实工具调用仍缺证。两条路径的本地 MCP 子进程均检查中继密钥未进入环境。
- 回环原生账户与投影候选使用独立的 `GROK_HOME`、模型密钥及监听端口。项目会话历史独立检查。供应商真实登录、付费模型和多租户权限隔离分别留待有授权的正式回归。候选还需补齐正式网关中的挂载撤权、恢复和分叉证据。

## 统一回归

在两种目标架构分别执行并保留 JSON。报告包含网关、二进制和驱动摘要，以及阶段断言、效果和拒绝计数。候选结果不解锁任何生产能力。

```sh
python3 scripts/cargo_slot.py cargo test -j 1 -p acp-agent-registry --lib acp_linux_grok_
python3 scripts/cargo_slot.py cargo test -j 1 -p llm-runtime --lib acp_linux_grok_
python3 scripts/cargo_slot.py cargo test -j 1 -p vw-acp --test onboarding_grok acp_onboarding_grok_
python3 -m unittest discover -s patches/acp-model-source/grok -p '*_test.py'
python3 scripts/cargo_slot.py sh -c '
  cargo build -j 1 -p vw-cli -p vw-acp --bin shiju --bin acp --bin aionrs-acp &&
  python3 scripts/verify_acp_linux_backend.py --agent grok \
    --gateway-bin "$CARGO_TARGET_DIR/debug/shiju" --acp-bin "$CARGO_TARGET_DIR/debug/acp" \
    --aionrs-bin "$CARGO_TARGET_DIR/debug/aionrs-acp" \
    --output "target/acp-linux-evidence/$(uname -m)/grok.json"'
```
