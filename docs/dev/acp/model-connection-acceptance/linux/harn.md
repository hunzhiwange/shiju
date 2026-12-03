# Harn Linux 模型连接静态记录

| 原生 Rust host | Harn 0.10.201 候选 | 正式制品与回执 |
| --- | --- | --- |
| `x86_64-unknown-linux-gnu` | 固定源码构建 GNU x64 引擎 | 缺同架构受审引擎摘要、固定入口发现及原生隔离回执 |
| `aarch64-unknown-linux-gnu` | 固定源码构建 GNU ARM64 引擎 | 缺同架构受审引擎摘要、固定入口发现及原生隔离回执 |

Linux 深度接入任务 25 固定源码 `4914194ae9f56b0046210ca90ef6f927988e727e`。候选目录为 `harn-0.10.201-model-source-v6-linux`，入口 `harn` 的契约 SHA-256 为 `c27063ec7feb7fd69811b5cdc99a0a819e265a7f63b8a9baaa14632a109b2258`。候选启动器无外层参数，内部调用 `harn-native serve acp --session-environment isolated`。引擎摘要由各架构构建收据提供，仍待受审。正式 Linux 安装 profile 为带空审查门控的 `Reviewed`（不可安装），驱动表未注册 Harn，两种模型来源均保持门控。 [制品合同](../../../../../patches/acp-model-source/harn/linux.json) · [Linux 安装 profile](../../../../../crates/libs/acp-agent-registry/src/managed_runtime/harn.rs) · [驱动分派](../../../../../crates/libs/llm-runtime/src/acp/model_source/drivers/mod.rs) · [前序静态记录](../../mcp-acceptance/linux/harn.md)

共享提交 `5fe52fb082` 将聊天入口的统一拦截改为按受审驱动和绑定协议准入。Harn 驱动固定为 Chat，候选探针通过私有 Provider 配置向回环发送流式 `/v1/chat/completions`。受管路径要求工具能力，启动前核对受审入口并拒绝自定义参数、环境及项目 Provider 覆盖。选中 Provider、pipeline、状态目录及会话中继令牌属于私有启动配置，供应商凭据留在网关。当前 Linux 启动在写入这些配置之前被拒绝。 [绑定准入](../../../../../crates/libs/llm-runtime/src/prompt.rs) · [Harn 驱动](../../../../../crates/libs/llm-runtime/src/acp/model_source/drivers/harn.rs) · [候选探针](../../../../../scripts/acp_skill_coexistence/harn_linux_acceptance.py)

- API key 的 Chat → Chat 协议匹配。夹具预期当前生产选模以 `UnsupportedCli` 拒绝，回环上游零推理请求。具备受审 Linux 安装和隔离后补正向回环，核对两轮回复、同一工具 ID 与结果回放、取消关闭上游流、撤权或错误来源后的零新增请求。
- ChatGPT GPT-6.1 Sol 的 Chat → Responses 在当前绑定合同下不适用。当前夹具断言更早的 Linux 选模门控及零推理请求。待具备受审驱动后另验实际协议拒绝。
- 现有 Linux 能力表对 `cli_local` 也返回 `UnsupportedCli`，没有正式原生配置对照可运行。

## 统一回归

双架构选模拒绝夹具已对应预登记的 `acp_bound_linux_harn`。2026-12-03 复核共享提交 `20f8c0ed88`：共有解析器已允许非数字员工的 Bound 场景省略 runtime，通过 `validate_prelaunch_rejections` 限定为连接或选模阶段拒绝；回复和聊天阶段拒绝仍须制品。Harn 两种架构的 API key、ChatGPT 用例均为选模拒绝，旧 `missing reviewed runtime metadata` 阻塞已消除。无 runtime 时入口不读取 `SHIJU_ACP_BOUND_RUNTIME_ROOT`，真实网关选择拒绝分支仍检查预期错误和零上游推理请求。该负向用例已实施、待统一回归，可独立于候选安装推进。五项 Linux 单测已由现有 Harn 驱动测试模块登记。 [夹具](../../../../../crates/vw-agent/tests/fixtures/acp-model-connections/linux/harn.json) · [共有解析器](../../../../../crates/vw-agent/tests/support/acp_bound.rs) · [Linux 单测](../../../../../crates/libs/llm-runtime/src/acp/model_source/drivers/harn_linux_tests.rs)

在两种原生 GNU 主机分别用 `rustc -vV` 核对宿主。单测过滤预期命中 5 项。定向集成命令预期命中 1 项，内含两种选模拒绝。分别保存仓库版本、原生 host、命令、退出码、实际命中数和脱敏请求结果。

```sh
python3 scripts/cargo_slot.py cargo test -j 1 -p llm-runtime --lib acp_linux_harn_
python3 scripts/cargo_slot.py cargo test -j 1 -p vw-agent --test model_connections_end_to_end --features model-connection-test-support acp_bound_linux_harn -- --ignored --exact --nocapture
```

本轮执行 0 项测试。红灯、绿灯、候选实机回环与真实账户均待验，目前无原生退出码、实际请求协议或认证布尔值。真实账户回执仅在获授权的私有环境采集。

## 本次接续结论（2026-12-03）

本次只静态核对现有实现、夹具、正式入口和前序交付，不新增重复代码或测试。任务 25 编号卡已清理，按当前生产 profile、候选契约和前序静态记录核对交付；卡片删除不等于取得原生验收回执。当前工作区没有 `target/acp-linux-evidence`，Linux 安装审查门控仍关闭，驱动表没有 Harn 注册，不能以候选 launcher 摘要代替原生引擎审查。

- 可独立推进：两种 GNU 原生架构各运行五项门控单测和一项集成用例（含 API key、ChatGPT 两个选模拒绝场景）。无需候选制品、真实账户或付费请求；本次未运行。
- 正向实施仍受阻：每种 GNU 架构分别缺固定源码的受审 `harn-native` 引擎摘要、同架构构建收据、正式入口发现及隔离回执。前序负责补齐冷安装、失败重试和流式会话隔离证据；随后由共有驱动所有者按同架构证据接入正式 profile 与 Linux driver，本卡再补正向夹具及工具回放、取消和撤权回归。现有候选直连探针提供协议对照，无法替代正式网关的受审入口。
- 真实账户分支继续等待私有环境的明确授权及脱敏回执；不阻断上述负向回归。未宣称正向连接、Chat → Responses 协议拒绝或真实账户已经通过。

## 扩展前序实施（2026-12-03）

本次已获授权扩到 Linux 前序任务 25。已完成下列实施，未运行 Cargo、单测或实机验收：

- `build_linux.py --prepare-only` 将下载、归档/补丁核验、零 fuzz 应用补丁与锁文件核验独立出来，支持 `--source-archive` 离线复用固定归档。准备失败不发布目录。正式构建仍需后续明确执行；没有生成或填写原生引擎摘要。
- `linux-unix-relay.patch` 把候选 Harn 的流式、非流式和 utility 模型客户端绑定到固定 `/run/shiju/relay.sock` 与 `http://127.0.0.1:1/v1`，无代理、无重定向、非法配置不回落 TCP。原生程序在线程创建前读取只读 `harn.json`，继承共享限制后再同步锁住 exec；私有 token 只用于中继。此版本的本地 ACP 控制本来就是 stdio，不需要另建 TCP 控制端口，也无需额外 C++ 启动器；直接在固定 Rust 原生入口加锁，避免多一次不受限 exec。
- `harn_linux.rs` 已补齐安装、发现及启动校验：嵌入固定构建输入，私有暂存，独立引擎 pin 与构建收据分开核验，检查文件、ELF 架构后原子发布。`reviewed_engine_sha256`、`reviewed_install_targets` 仍为空，`discover_host` 为 None；该接线未提升安装、模型或挂载支持。
- `acp_host_io::isolated_stdio::harn::Worker` 已补齐候选只读分支：原生 ELF 通过共享 Bubblewrap/threads-only supervisor 启动，模型走请求所有的 Unix relay；宿主控制桥留在沙箱外，保留读请求 ID，将沙箱 `/tmp/work` 路径映射回受管宿主工作区，并沿用 ACP 文件读取权限边界。取消后拒绝新回调，EOF、解析错误或丢弃 Worker 均撤销该原生进程组。桥明确拒绝写入、恢复和 MCP；正式 `AcpClient`/选模驱动尚未消费此独立 Worker API，不能据此声称正式聊天已走通。
- 已写准备事务、非法摘要、注册表门控、私有配置、只读回调、跨会话/路径逃逸、取消与分帧取消安全测试。测试均未执行。

ARM64 制品准备的实际命令退出 0；只应用补丁与核对摘要，未执行 Harn：

```sh
python3 /tmp/shiju-harn-task60-prepared/assets/build_linux.py /tmp/shiju-harn-task60-prepared/source-v6 --prepare-only --source-archive /tmp/shiju-harn-task60-prepared/source.tar.gz
```

环境为已有 `acp-arm64-jammy` Linux aarch64 VM、非 root UID 502。源码位于 `/tmp/shiju-harn-task60-prepared/source-v6/harn-4914194ae9f56b0046210ca90ef6f927988e727e`，旁有 `prepare-receipt.json`；`compiled=false`、`production_supported=false`。该 VM 的源码准备不等于发行目标原生验收，未记录 Rust host 或可执行引擎 SHA。

Unix 补丁 SHA-256：`7e04db724f020860c8938b053a2b6e0e18f966d32241423b27d6006da5a4f9c2`；锁文件 SHA-256：`847fdd1d35c684aa8d7e29cc7165cffe3fc61f578e3aa25710a7a965159a170e`。后续先统一编译和执行定向测试，再用已编译原生引擎通过 Worker API 取只读链路回执；正式客户端接线、状态恢复及需批准的写入仍须实施和隔离回归，不能只填摘要开放 profile/driver。两种 GNU 架构均取得独立受审制品和实际回执后，再由相应所有者推进能力门控。旧候选 Python 探针仍只是候选对照，不是上述新受限 Worker 的验收入口。

## 条件式正式入口接续（2026-12-03）

本段取代上节“正式客户端尚未消费 Worker”的余项。只读最小切片现已写齐实际调用链，未执行 Cargo、单测或原生验收：

`reviewed_agent_command("harn")` → Harn Linux driver → `configure_profile` → `AcpLaunchProfile.harn_linux_session` → 正常聊天请求绑定 → `AcpClient` actor → `HarnLinuxSession` 租约 → 已有 `Worker`。

- 引擎 SHA-256、原生安装审查和只读模型隔离审查三项均须通过。`reviewed_engine_sha256`、`reviewed_install_targets`、新增 `reviewed_model_targets` 仍为空；未审制品、可编辑收据和同名命令均不能启用 driver 或启动 Worker。当前默认行为仍是 UnsupportedCli/启动前拒绝，双架构负向夹具不变。
- 模型驱动只接受已有连接绑定、工具能力及原生 Chat 上游，明确拒绝 Chat → Responses 转换。本轮未增加协议转换能力。会话 reference 必须匹配当前绑定，配置环境只保留 reference，供应商凭据继续只在网关；原生进程仅取得私有配置中的会话中继 token。
- actor runner 在启动前复核受审入口，创建 0700 私有目录和 0600 固定配置；使用空的只读沙箱工作区，文件读取通过现有宿主 ACP 文件权限边界。模型使用已有 `PrivateStdioRelay` 将一个私有 Unix socket 转发到本请求的网关回环中继。
- 客户端再次检查来源、reference、无自定义参数、无 ACP 认证载荷、非 full_access、空 Skill/MCP 选择。宿主读必须属于仍活动的 prompt，写入在控制桥及宿主事件层分别拒绝。初始化响应不再广告 load/resume/fork/MCP；这些分支继续关闭。
- 普通进程 spawn 拒绝带绑定 reference 的 Harn；原生 CLI 路径仍要求原有 full access，不会因登记 driver 取得额外权限。actor 初始化失败、请求取消、撤权、连接关闭及正常退出均由传输租约触发 Worker 回收，等待 supervisor 清理后关闭 Unix 转发，再撤销绑定。

本次已写缺审查不启动、租约回收、活动会话读/撤权/写拒绝、协议拒绝及能力裁剪单测；未执行。此前五项 llm-runtime 门控单测加本次两项，过滤 `acp_linux_harn_` 预期为 7 项，尚待统一回归确认实际数量。新增 actor/注册表/控制桥用例也须一起回归。下一步只按两个 GNU 目标的实际引擎、安装及隔离回执填入审查数据；不能仅凭本次接线或源码准备开放门控。
