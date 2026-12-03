# Harn 0.10.201 Linux GNU 验收

本轮完成固定源码候选构建、公共验收入口和门控单元测试的编写。Cargo、单元测试及实机验证留待统一回归。历史 macOS 结果见 [Harn 动态挂载验收](../harn.md)。

| 架构 | 生产安装与发现 | 模型、会话及挂载 |
| --- | --- | --- |
| `x86_64-unknown-linux-gnu` | 安装门控关闭。缺同架构源码构建摘要、固定入口发现及冷安装和失败重试记录 | 两个模型来源及显式挂载维持拒绝。缺正式网关的流式请求、续轮、恢复、取消、审批、撤权和清理记录 |
| `aarch64-unknown-linux-gnu` | 安装门控关闭。缺同架构源码构建摘要、固定入口发现及冷安装和失败重试记录 | 两个模型来源及显式挂载维持拒绝。缺正式网关的流式请求、续轮、恢复、取消、审批、撤权和清理记录 |

## 候选与证据

- 构建器校验固定源码归档和两个补丁的 SHA-256，使用契约指定的 Rust 工具链、锁文件和 GNU 目标。写入私有构建目录，核对 launcher、pipeline 与 stdio helper 摘要后发布候选目录。候选入口为 `harn`，固定参数为空。原生引擎由 launcher 以 `serve acp --session-environment isolated` 启动。构建收据中的引擎 SHA-256 是同架构构建记录，缺独立受审的引擎摘要与正式发布记录。[Linux 制品契约](../../../../../patches/acp-model-source/harn/linux.json)
- 公共验收检查网关安装指引及安装拒绝、默认入口和实际发现状态。创建会话后，核对两种来源的能力、选择拒绝和未持久化的选择。候选具备后，验收先复制到私有目录并核验收据、文件摘要和 ELF 架构，再运行原生版本探针。
- 候选直连回环 Chat 上游，覆盖固定模型选择、私有凭据绑定、流式续轮、引擎退出后加载与回放、取消后续轮。验证原生 Skill 与选中 Skill 的只读访问、未选及移除后不可见、非空 STDIO MCP 拒绝且服务未启动、原生文件写入的一次批准和一次拒绝。按原调用 ID 检查模型续轮收到结果，退出后检查 launcher 和引擎所属系统会话无进程残留。候选断言不构成正式网关支持。HTTP/SSE 与动态 STDIO 缺受审隔离实现，生产继续拒绝。
- 原生账号登录、付费模型、正式网关重启恢复与跨租户权限验证单列待补。当前两种架构均无实测收据、通过计数或登录结果。统一回归先分别验收候选，再依据同架构证据推进安装、模型与挂载门控。

## 复跑

在两种架构的非 root Linux GNU 主机上分别执行。构建工具链和 Rust 目标按制品契约准备，保留候选目录中的 `build-receipt.json`。公共驱动运行时应继续运行网关拒绝检查，即使对应架构的候选目录缺失。

```sh
python3 patches/acp-model-source/harn/build_linux.py "target/acp-linux-evidence/$(uname -m)/harn-runtime"
python3 -m unittest discover -s scripts/tests -p test_harn_linux_acceptance.py
python3 scripts/cargo_slot.py cargo test -j 1 -p llm-runtime --lib acp_linux_harn_
python3 scripts/cargo_slot.py sh -c 'cargo build -j 1 -p vw-cli -p vw-acp --bin shiju --bin acp --bin aionrs-acp && python3 scripts/verify_acp_linux_backend.py --agent harn --gateway-bin "$CARGO_TARGET_DIR/debug/shiju" --acp-bin "$CARGO_TARGET_DIR/debug/acp" --aionrs-bin "$CARGO_TARGET_DIR/debug/aionrs-acp" --output "target/acp-linux-evidence/$(uname -m)/harn.json"'
```

## 2026-12-03 前序接续

已补 Linux 构建输入准备、原生 Unix 模型客户端、原生启动 exec 锁，以及保持审查门控的安装/发现实现；ARM64 VM 已实际准备固定源码，未编译或运行引擎。候选只读 Worker 复用共享受限启动与私有 Unix relay，控制转换在宿主进行，写入、恢复及 MCP 明确拒绝。新 Worker 尚未接入正式客户端，也未经验收，所有生产能力门控继续关闭。细节、摘要、实际路径及后续门槛见 [模型连接记录](../../model-connection-acceptance/linux/harn.md#扩展前序实施2026-12-03)。
