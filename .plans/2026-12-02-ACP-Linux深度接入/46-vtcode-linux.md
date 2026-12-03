# 任务 46 · VT Code Linux 深度接入（接续）

先遵守 [公共执行规则](plan.md)。批次 2，依赖批次 1。

状态：已阻塞

2026-12-03 用户授权从模型连接任务 56 扩展前序实施。本轮按 do-task-plans-speed 补齐源码准备、受管构建收据生成、安装消费和正式来源驱动接线，未运行 Cargo、单元测试或实机验收。

## 已实施

- 从实际准备的固定源码确认 ACP 开关默认关闭。Linux Bubblewrap 会清空环境，旧配置依赖 VT_ACP_* 将不能启动；已在 Linux 私有 TOML 显式开启 ACP/Zed stdio，补写配置解析单测，不传入宿主环境。

- `patches/acp-model-source/vtcode/prepare_linux.py`：准备固定 0.183.0 归档，核对锁文件与五个补丁，固定补丁后源码树；显式 build 子命令留待统一回归，核对 GNU 原生 host，通过现有 Cargo 槽位构建及在租约内复制，生成二进制和构建收据/摘要。
- `linux.json`：增加固定源码树摘要和双架构受管目录/三项审查摘要槽。摘要均为空，不凭本地收据放开生产能力。
- `managed_runtime/vtcode_managed.rs` 与 VT Code profile：原版仍走固定下载安装；只有仓库已固定受管二进制、构建和原生隔离回执摘要后，安装才消费可执行文件旁 `vtcode-linux-managed/<GNU triple>/` 的三个普通文件，私有暂存核验并原子发布。已装发现重新校验，破损目录拒绝。
- VT Code 专属模型驱动以已装受审入口为条件，通过固定 `acp` 参数和正式 executable 校验，继续使用现有只读虚拟配置、Unix relay 和 Bubblewrap 启动。原生技能/MCP 门槛保持不变。
- 编写 Python 准备脚本单测和 Rust 双架构身份/隔离/篡改/链接拒绝单测。未执行这些测试。

## 已执行的非 Cargo 制品准备

命令 `python3 patches/acp-model-source/vtcode/prepare_linux.py prepare target/acp-vtcode-linux-prepared-v1` 退出 0。固定归档和五个补丁已应用成功，锁文件摘要未变。实际输出为该目录下 `source/` 与 `source-receipt.json`，源码树 SHA-256 为 `917a718317a8422bec2d8435105e0d19b89338fe2cb415914127a07929adcdf2`。这是源码制品准备，不是 Linux 构建、ACP 会话或隔离验收。

## 统一回归与余下门槛

- 在非 root 原生 x86_64/aarch64 GNU 主机执行 README 的 prepare/build 子命令，生成各自 `vtcode` 和 `build-receipt.json`。本轮无二进制构建摘要，不伪造目标产物。
- 用现有 VT Code Linux 沙箱和真实网关验证原生隔离及会话，保留与目标、可执行文件和构建收据绑定的 `isolation-receipt.json`。仅依据实际证据固定 `managed_runtime.targets` 三项摘要，再经正式安装/发现和模型来源入口复验。构建收据不能替代原生隔离证据。
- `python3 -m unittest discover -s scripts/tests -p test_vtcode_linux_prepare.py`。
- `python3 scripts/cargo_slot.py cargo test -j 1 -p acp-agent-registry --lib acp_linux_vtcode_`，当前预期 6 项。
- `python3 scripts/cargo_slot.py cargo test -j 1 -p llm-runtime --lib acp_linux_vtcode_`，当前预期 3 项。
- 模型连接回环命令、原生 `cli_local` 深度验收及生产支持边界见任务 56 和 `docs/dev/acp/mcp-acceptance/linux/vtcode.md`。受管 API key 正向与协议边界的实际验收须绑定审核后的制品，真实账户另行获授权取证。

本轮仅做 AST/格式读取和定向 diff 轻量检查；实际单元测试数 0，无 Cargo/实机退出码。待统一回归后收尾，不修改公共 plan.md/prompt.md。

## 本回合共享入口交接

共享所有者仍在收尾，按调度指令不修改重叠文件。唯一待整合入口为 `crates/libs/llm-runtime/src/acp/model_source/drivers/mod.rs` 的 `linux_driver(agent)` 分派，在既有 match 中登记：

```rust
"vtcode" => vtcode::linux_driver(),
```

函数本体已位于 VT Code 自有 `drivers/vtcode.rs`，返回值以当前架构已安装且完整受审的制品为条件。该行未写入本回合提交；入表后才形成完整正式驱动路径。Linux 安装 profile 已在前序共享安装所有者提交后接入 `linux_profiles.rs`，该文件本轮仅含 VT Code 独立 hunk。原有双架构制品/构建/原生隔离摘要仍为空；共享入口整合后仍不得跳过实际回归与审查固定摘要。
