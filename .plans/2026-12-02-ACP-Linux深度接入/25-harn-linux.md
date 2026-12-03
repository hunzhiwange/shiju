# 任务 25 · Harn Linux 前序接续

状态：待回归（固定源码准备、受限只读 Worker、门控安装/发现及条件式正式客户端接线已写齐）；缺受审制品与实际原生回执时继续拒绝。

用户已允许从模型连接任务 60 扩到本前序。遵守现有公共计划和本轮 do-task-plans-speed：不执行 Cargo、单测或实机验收，不发布、不改线上配置。

## 本次交付

- 固定 `4914194ae9f56b0046210ca90ef6f927988e727e` 源码归档、锁文件与 Unix 转发补丁。`build_linux.py --prepare-only` 可独立准备源码，无 Cargo 或原生程序调用，失败不发布目录。
- 在已有 ARM64 Linux VM 上实际完成准备，退出 0。路径 `/tmp/shiju-harn-task60-prepared/source-v6`，包含源码与 `prepare-receipt.json`，明确 compiled=false。没有可执行引擎摘要或 Rust host 验收。
- 原生 HTTP 模型客户端限定私有 Unix socket、固定 origin，无代理/重定向/非法配置回退；原生启动在运行时前读取私有配置并同步锁住 exec。
- 安装/发现实现已落地，但引擎审查与原生安装审查列表保持空，正式 host discovery 不开放。不得从可编辑收据自授权。
- 独立只读 Worker API 复用现有 Bubblewrap/threads-only supervisor；宿主控制桥保留读请求 ID，限制会话、路径和取消，明确拒绝写入、恢复及 MCP。新 Worker 尚未接入 AcpClient 正式选模路径。
- 已写相关 Rust/Python 单测，未执行。新入口与固定摘要见 [详细证据](../../docs/dev/acp/model-connection-acceptance/linux/harn.md)。

## 后续实施与统一回归

1. 对受影响 `acp-agent-registry`、`acp-host-io`、`llm-runtime` 与网关验收目标执行槽位定向回归；Harn 源码的新增测试在固定源码工作目录另行串行执行。Python 准备事务与既有候选探针测试留到同一轮执行。
2. Cargo 获准后按固定配方生成两种 GNU 原生引擎，记录独立摘要、Rust host、退出码和实际断言数。通过 Worker 验收只读两轮、原工具 ID、取消、撤权与进程回收；完成冷安装和失败重试。
3. 将只读 Worker 接到正式 AcpClient/受管 profile 生命周期，禁止通用 spawn 绕行；按实际回执由共有所有者接入正式 Linux driver。恢复与批准写入分别实施后再回归；MCP 挂载继续独立审查。
4. 不以本次源码准备或编写的单测冒充原生回执，不填假引擎摘要，不提前提升生产支持。此卡与任务 60 保留到对应范围完成。

## 条件式正常入口接续

正式模型驱动与 ACP actor 已消费只读 Worker，先前第 3 项中的只读客户端接线现已实施。独立引擎摘要、安装审查、只读模型隔离审查必须同时满足，三张审查表仍为空，不提升生产能力。请求关闭及撤权由 actor runner 等待 Worker 清理后关闭私有转发并撤销绑定。只接受已绑定 Chat；写入、MCP、恢复继续拒绝。本轮只写实现与单测，不运行 Cargo、测试或实机验收；不重复前序制品准备。详见模型连接证据最新章节。

## 2026-12-03 排队接续

仍为待回归。已重读任务 60 的 ARM64 真实准备收据，并核对固定归档、锁文件和 3 个补丁摘要。轻量定向 Python 6 项通过，实际准备树的 4 个 Rust 文件只读语法检查通过。未运行 Cargo、原生引擎、QEMU 或实机网关。现有 ShiJu 三件套可用于闭门的负向诊断，两架构 v6 引擎仍需独立新编和审查。预计 ARM64 热 slot 1，AMD64 独立构建资源和 QEMU 按安排申请。具体宿主、依赖、命令及未验的批准写入、MCP 和恢复门槛见 [双架构回归准备](../../docs/dev/acp/mcp-acceptance/linux/harn.md#2026-12-03-双架构回归准备)。

## 2026-12-03 ARM64 重型时段

修复前 v6 固定源编译退出 0，原生版本、ELF、动态库闭包、权限及摘要实测通过。Worker 目标编译退出 0，20:50:25 独立核对 ARM64 槽 1 释放。独立 Worker 启动、隔离与拒绝边界已观察，首模型请求前 reqwest 初始化 panic，4 次各命中 1 项均退出 101。固定 Unix HTTP 客户端已修为显式空 TLS 信任根，补丁重计 SHA；ARM64 修复配方实际准备退出 0，Python 6 项通过。修复后引擎未编译，等待新时段复跑。AMD64、正式网关与账号均未运行。保留任务卡和生产门控。[ARM64 证据及命令](../../docs/dev/acp/mcp-acceptance/linux/harn.md#2026-12-03-arm64-原生构建与-worker-首错)
