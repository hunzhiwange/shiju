# VT Code Linux 模型连接静态记录

| 原生 Rust host | 原版安装合约 | 原生回执 |
| --- | --- | --- |
| `x86_64-unknown-linux-gnu` | VT Code `0.183.0`，可执行文件 SHA-256 `fa1b402186758531c9c6ed7bb1928b5a836d76d59a9ad0d6ab5329a4013a37e5` | 选模拒绝与 `cli_local` 回环待验，受管回环缺补丁制品和隔离验收 |
| `aarch64-unknown-linux-gnu` | VT Code `0.183.0`，可执行文件 SHA-256 `bb09d012e383f017e4615985e2ec47f11c6c504db2ac2c60dadf42042b4bae7f` | 选模拒绝与 `cli_local` 回环待验，受管回环缺补丁制品和隔离验收 |

两种架构均使用 `config/acp-runtime/vtcode-0.183.0-linux-cli-v1/vtcode`，参数为 `acp`。正式安装核对归档及可执行文件摘要，内置发现允许原版运行于 `cli_local`，受管制品发现返回空。Linux 深度接入任务 46 固定了候选补丁的源码提交 `4fd8e47a885c1224f122bde8b52f293071240525`，尚缺两种架构各自的补丁可执行文件摘要及 Bubblewrap、用户命名空间、seccomp 的原生回执。 [制品合同](../../../../../patches/acp-model-source/vtcode/linux.json) · [安装发现](../../../../../crates/libs/acp-agent-registry/src/managed_runtime.rs) · [Linux 深度验收记录](../../mcp-acceptance/linux/vtcode.md)

旧版聊天流入口统一拒绝绑定连接。共享提交 `5fe52fb082` 改为按适配器及连接协议准入。正式 Linux 驱动表现已登记 `vtcode` 条件工厂；双架构受审摘要尚为空，工厂返回 None，模型来源选择仍以 `UnsupportedCli` 拒绝 `session_model`。独立夹具复用已登记的 `acp_bound_linux_vtcode`。每种架构先核对已安装原版的摘要和生产发现路径，再从网关选择回环 API key 或 ChatGPT 连接，调用正式选模路由，断言阶段、平台错误及零推理请求。 [测试登记](../../../../../crates/vw-agent/tests/model_connections_end_to_end.rs) · [平台夹具](../../../../../crates/vw-agent/tests/fixtures/acp-model-connections/linux/vtcode.json) · [驱动分派](../../../../../crates/libs/llm-runtime/src/acp/model_source/drivers/mod.rs) · [选模校验](../../../../../crates/libs/llm-runtime/src/acp/source_selection.rs)

候选驱动使用 `openai-chat`，将唯一所选模型写入私有配置。Linux 分支要求固定 HTTP origin、会话私有 Unix socket 和只读请求配置。前序 `cli_local` 回环用例基于非流式 Chat Completions。若受管候选制品保持该 wire，ChatGPT 连接的流式 Responses 合同不适用。现有夹具先命中平台门控，协议层拒绝需在具备受管启动条件后另验。 [VT Code 驱动](../../../../../crates/libs/llm-runtime/src/acp/model_source/drivers/vtcode.rs) · [ChatGPT 传输合同](../../../../../crates/libs/model-transport/src/routing_selection.rs)

## 统一回归

分别在两种原生 GNU 主机用 `rustc -vV` 核对 host，记录 VT Code `--version`、可执行文件摘要和源码版本。将 `SHIJU_ACP_BOUND_RUNTIME_ROOT` 指向只含当前架构原版制品的无凭据目录，按夹具路径摆放后执行以下命令。每架构预期命中 1 项，内含 2 个独立选模场景。另按 Linux 深度验收记录执行现有 `cli_local` 脚本，覆盖原生配置、多轮会话、取消后续轮及撤回全访问。

```sh
python3 scripts/cargo_slot.py cargo test -j 1 -p vw-agent --test model_connections_end_to_end --features model-connection-test-support acp_bound_linux_vtcode -- --ignored --exact --nocapture
```

任务 46 补齐受审补丁制品及隔离后，按正式 Linux wire 接入 API key 正向场景，确认两轮回复、同一工具 ID 和结果回放、现有审批、取消及撤权后零新增推理。共有上游探针已支持 `/stream: false` 的非流式 JSON 响应，运行器也已有 VT Code 工具文件回放支持；这两项不再是实施阻塞。正向 Linux 场景仍须依据受审制品的实际 wire 填入请求与响应断言，保持当前所选模型和会话中继身份检查。真实账户另在获授权环境取证。 [非流式上游探针](../../../../../crates/vw-agent/src/provider/connections/acp_bound_tests.rs) · [工具回放运行器](../../../../../crates/vw-agent/tests/support/acp_bound.rs)

## 2026-12-03 接续核对

当前 `linux.json` 仍只有原版双架构制品摘要和 `managed_source_candidate` 源码合同，没有受管可执行文件摘要。Linux 正式驱动表已登记 VT Code 条件工厂；原版 `cli_local` 发现仍不能替代受管身份校验，其他平台制品不能替代 GNU 原生制品。现有 Unix socket、只读 TOML 和沙箱启动代码均是候选接线，不构成已通过隔离验收的能力。

可独立推进的选模拒绝夹具与原版 `cli_local` 回环已写齐，状态为待回归。新增 Linux 专属单测通过正式能力表与来源校验，覆盖 `session_model` 的 `UnsupportedCli` 和 `cli_local` 的保留；已有单测覆盖未受审启动不写配置、不创建沙箱。两项均在双架构 GNU 条件下接线，统一回归命令预期命中 2 项：

```sh
python3 scripts/cargo_slot.py cargo test -j 1 -p llm-runtime --lib acp_linux_vtcode_
```

受管 API key 正向链路和后续协议层拒绝仍为已阻塞。所缺输入是两种 GNU 架构各自可获取的受审补丁可执行文件、SHA-256、与固定源码及五个补丁对应的身份记录，以及非 root 原生宿主的 Bubblewrap、用户命名空间、seccomp 和会话隔离回执。补齐后由前序平台任务登记正式安装发现与驱动，再沿本卡既有入口补正向断言；本轮不放宽门控。无账户授权材料不阻断回环分支，真实账户验收单独留待获授权环境。

本轮未执行 Cargo、测试或原生验收。红灯与绿灯均待回归，本轮实际测试数为 0。两种架构均无退出码、请求协议、认证布尔值或真实账户回执。

## 2026-12-03 前序制品与正式入口实施

前述“缺受管生成与安装路径”已由本次接续消除，非流式夹具也已具备。`prepare_linux.py prepare` 已实际生成固定归档与五个补丁对应的源码副本和收据，退出 0，源码树 SHA-256 为 `917a718317a8422bec2d8435105e0d19b89338fe2cb415914127a07929adcdf2`，并已固定到源码合同。此结果不等同于 GNU 构建或会话验收。

受管 build 子命令及正式安装、发现、身份复核和模型驱动已实施。候选目录包含二进制和构建收据；经过原生隔离取证与审查后，将三项摘要固定到 `linux.json`，安装才消费 ShiJu 旁 `vtcode-linux-managed/<GNU triple>/` 的制品及两类回执，发布到独立受管目录。来源能力以当前架构已装受审身份为条件，模型请求仍走既有只读 TOML、私有 Unix relay 与固定 Bubblewrap。原生技能/MCP 不随本次接线开放。

当前清单未固定任何受管二进制/构建/隔离摘要，生产仍拒绝 `session_model`，既有双架构拒绝夹具继续适用。任务 46 和 56 的共享入口已接通，保留待回归；需在各自原生 GNU 主机执行构建及隔离、模型会话验收，完成审查后再固定摘要和补实际正向回执。未运行的命令、证据合同见 [前序卡片](../../../../../.plans/2026-12-02-ACP-Linux深度接入/46-vtcode-linux.md) 与 [制品说明](../../../../../patches/acp-model-source/vtcode/README.md)。

固定上游源码显示 ACP 开关默认关闭，原候选配置依赖的 `VT_ACP_*` 不会穿过既有清空环境的 Bubblewrap。本次在 Linux 私有 TOML 显式开启 ACP/Zed stdio，并新增配置解析单测，避免在配置与启动边界继续误拒绝。统一回归 `--lib acp_linux_vtcode_` 当前预期 3 项；仍未执行。

2026-12-03 已完成共享驱动表登记：`drivers/mod.rs` 的 `linux_driver` match 调用 `"vtcode" => vtcode::linux_driver(),`，正式入口现已连接专属受审身份工厂。双架构三项受审摘要仍为空，未安装完整受审制品时工厂返回 None，当前 `session_model` 继续拒绝；原版 `cli_local` 保留。任务 46/56 转为待回归，不表示已通过构建或原生验收。本次未运行 Cargo、单测或实机，未更改权限、发布或线上配置。
