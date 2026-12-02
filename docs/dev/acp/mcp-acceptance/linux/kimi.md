# Kimi Code CLI 2.5.0 Linux 验收

2026-12-02。已接入固定版安装和回归探针。两种 Linux 架构均待实机回归。

| Linux GNU 目标 | 正式安装制品 | 当前能力和证据 |
| --- | --- | --- |
| `x86_64` | `kimi-code-linux-x64.zst`，`kimi acp` | `cli_local` 以当前项目的完整访问授权启动。安装、模型、会话恢复、取消和清理待回归。 |
| `aarch64` | `kimi-code-linux-arm64.zst`，`kimi acp` | `cli_local` 以当前项目的完整访问授权启动。安装、模型、会话恢复、取消和清理待回归。 |

官方归档、解压后的 ELF 摘要及加载器路径见 [Linux 清单](../../../../../patches/acp-model-source/kimi/linux.json)。网关使用当前架构的清单输入，以 HTTPS 下载，在私有目录校验归档和解压后文件，再原子发布。正式安装需要网关宿主的 `/usr/bin/python3`、`/usr/bin/curl`、`/usr/bin/zstd`。发现和会话启动复查固定安装目录、可执行文件摘要和参数。安装失败可重试，已存在的损坏制品或带供应商自更新暂存目录的制品会被拒绝。网关在非交互环境中按固定绝对路径发现已安装制品。

## 正式网关回归

统一回归使用非 root 的 GNU Linux 同架构宿主。隔离网关通过正式安装、默认入口、已安装状态和会话路由核对以下行为。

- 干净安装、重复安装、摘要错误时拒绝发现和再安装、恢复原始文件后的重试。核对正式子进程的 `/proc/<pid>/exe` 和网关发现的固定 `acp` 参数。
- 原生配置使用环境中的单独 Key 接入回环 Chat Completions，核对真实流式请求的模型 ID，同会话续轮、其他会话隔离、活动请求停止及停止后续轮。重启网关后核对持久的来源选择，并由上游请求中的上一轮回复验证历史续接。
- 检查缺少或撤回完整访问时的拒绝、工作区不匹配拒绝、连接期间实际权限版本和范围，以及停止后的进程和权限队列清理。
- 两种架构均保留 Linux `session_model`、会话 Skill 和会话 MCP 的门控。能力查询和来源选择拒绝受管模型，运行入口拒绝所选挂载。批准与拒绝的闭环目前仅由隔离候选探针覆盖。正式的受限原生工具、带挂载恢复、分叉及 HTTP/SSE MCP 尚缺证据。

## Node 补丁候选

候选清单固定 npm tarball、原始 `dist/main.mjs`、补丁及补丁后模块摘要。[补丁清单](../../../../../patches/acp-model-source/kimi/linux-managed-process.json)

本轮静态回读了 npm 归档和原始模块摘要，补丁以零模糊匹配应用，补丁后模块摘要与清单一致。统一回归会在私有目录安装候选 npm 包，禁止安装脚本且省略可选依赖。Node 需为 22.19.0 或更新版本。探针核对实际 Node 进程、模块路径、ACP 握手版本、原生 Skill 与选中 Skill、未选项隔离、STDIO MCP 同调用 ID 续轮，以及允许一次和拒绝一次的实际执行计数。MCP 子进程检查两项受管环境变量均未继承。候选移除挂载后的干净进程再次核对目录和 MCP 可见性。Bash 的宿主终端转发、敏感变量过滤与拒绝后不回落本地由补丁单元测试覆盖，网关终端实测待补。npm 运行依赖的锁定及候选在正式网关上的整条隔离链仍待审计。

原生 Key 的真实厂商鉴权和付费模型请求未执行。回环覆盖使用独立私有 Key 布置的真实 CLI 请求。Kimi 订阅设备码流程已撤回。

## 复跑

分别在两种目标架构从仓库根目录执行。JSON 按架构记录阶段断言、网关请求、效果和拒绝计数。生产门控仍在时，共享探针会报告未完成验收。

```sh
python3 scripts/cargo_slot.py sh -c 'cargo build -j 1 -p vw-cli -p vw-acp --bin shiju --bin acp --bin aionrs-acp && mkdir -p "target/acp-linux-evidence/$(uname -m)" && python3 scripts/verify_acp_linux_backend.py --agent kimi --gateway-bin "$CARGO_TARGET_DIR/debug/shiju" --acp-bin "$CARGO_TARGET_DIR/debug/acp" --aionrs-bin "$CARGO_TARGET_DIR/debug/aionrs-acp" --output "target/acp-linux-evidence/$(uname -m)/kimi.json"'
python3 scripts/cargo_slot.py cargo test -j 1 -p acp-agent-registry --lib acp_linux_kimi_
python3 scripts/cargo_slot.py cargo test -j 1 -p llm-runtime --lib acp_linux_kimi_
SHIJU_KIMI_PATCHED_ENTRY=/absolute/path/to/dist/main.mjs node --test patches/acp-model-source/kimi/linux-managed-process.test.mjs
```

本轮未运行 Cargo、单元测试或 Linux 实机验收。
