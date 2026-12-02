# OMP Linux 验收

GNU Linux 托管安装沿用 OMP 18.22.0 的固定发行物和 `omp acp` 入口。下载先进入私有暂存目录，校验摘要后发布。发现与启动复核文件大小、ELF 架构和 SHA-256。托管入口只接受固定的 `acp` 参数。已有手工 CLI 配置继续使用原有原生权限语义。 [固定制品清单](../../../../../patches/acp-model-source/omp/linux.json) · [OMP 18.22.0 发行](https://github.com/can1357/oh-my-pi/releases/tag/v18.22.0)

| GNU 架构 | 清单字节数 | 清单 SHA-256 | 实机证据 |
| --- | ---: | --- | --- |
| `x86_64` | 292006064 | `f706b27ba845834d8f8360705a2e9ba1534f3593fa24411d41358272de33642b` | 待回归 |
| `aarch64` | 247385080 | `7238dd213d5c61bc9bf51735d552bc71901fdd44329f862b0a971146b1cdac3e` | 待回归 |

## 探针覆盖和证据缺口

- **安装和 npm 备用路径**。探针核对网关冷装、重复安装、篡改后的拒绝与还原后的发现。缺少托管和系统 OMP 时，探针核对注册表返回的 `npx -y @oh-my-pi/pi-coding-agent@18.22.0 acp` 参数，并在私有 npm 缓存中验证 ACP 初始化和新建会话。该包入口通过 Bun 启动，备用路径还需要 Node.js、npx 和 Bun 1.4.4 或更高版本。npm 依赖树的制品摘要、Linux 下载中断后的重试和两种架构的运行结果待补。 [npm 包声明](https://github.com/can1357/oh-my-pi/blob/v18.22.0/packages/coding-agent/package.json) · [npm 启动入口](https://github.com/can1357/oh-my-pi/blob/v18.22.0/packages/coding-agent/src/cli.ts)
- **原生模型和会话**。探针用专用 HOME 配置回环模型，通过正式网关运行 `cli_local`。它检查来源和会话绑定、流式模型与响应回读、同会话多轮、取消后的续轮、网关重启恢复和子进程清理。两个目标上的模型请求和生命周期均待实测。供应商登录及账号授权单列待验，ACP 自报的本地凭据方法只用于核对协议。 [固定版 ACP 源码](https://github.com/can1357/oh-my-pi/blob/v18.22.0/packages/coding-agent/src/modes/acp/acp-agent.ts)
- **受管选模、技能和 MCP**。两个目标上的 `session_model`、显式 Skill 和 MCP 挂载仍受生产门控。探针检查能力查询、选模和挂载拒绝，以及无当前全访问授权时的原生工具拒绝。现有 OMP 启动器依赖 macOS Seatbelt。Linux 缺少等效的原生进程和 MCP 工具隔离、私有中继的出站限制，以及双架构上按当前会话批准、拒绝、撤权和同一调用 ID 续轮的证据。探针检查拒绝路径下零次模型请求、零次 MCP 调用及零项待处理审批，相关缺证阶段在报告中保留为 `blocked`。 [Darwin 生产链路和审批证据](../omp.md)

## 统一回归

本轮未运行 Cargo、单元测试或实机验收。以下命令在两个 GNU 原生架构的非 root 环境各运行一次。归档 JSON 包含网关、驱动摘要及各阶段的断言、效果和拒绝计数，并按上表核对适配器制品。

```sh
python3 scripts/cargo_slot.py cargo test -j 1 -p acp-agent-registry --lib acp_linux_omp_
python3 scripts/cargo_slot.py cargo test -j 1 -p llm-runtime --lib acp_linux_omp_
python3 scripts/cargo_slot.py sh -c '
  cargo build -j 1 -p vw-cli -p vw-acp --bin shiju --bin acp --bin aionrs-acp &&
  python3 scripts/verify_acp_linux_backend.py --agent omp \
    --gateway-bin "$CARGO_TARGET_DIR/debug/shiju" --acp-bin "$CARGO_TARGET_DIR/debug/acp" \
    --aionrs-bin "$CARGO_TARGET_DIR/debug/aionrs-acp" \
    --output "target/acp-linux-evidence/$(uname -m)/omp.json"'
```
