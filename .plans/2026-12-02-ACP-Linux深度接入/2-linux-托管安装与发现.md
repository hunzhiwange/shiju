# 任务 2｜统一 Linux 托管安装与发现

先阅读并遵守 [公共执行规则](plan.md)，再执行本任务。

批次：【批次 1】　依赖：无

状态：未开始

目的：让供应商独立补齐 Linux 制品，安装、发现、启动共用受审核验。

来源：acp-agent-registry 的 install、reviewed_agent_command、linux_cli_command

会话范围：宿主安装和运行入口接线，不承接逐供应商下载与补丁实现。

## 文件

- 独占 `crates/libs/acp-agent-registry/src/{agent_registry.rs,install.rs,managed_runtime.rs,lib.rs}`、`crates/libs/acp-agent-registry/src/managed_runtime/{contracts.json,install.py,linux_cli.rs}` 及相邻测试。
- 网关接线视实际缺口修改 `crates/libs/config-acp-install/src/{lib.rs,acp_install_tests.rs}`、`crates/libs/gateway-desktop/src/desktop_acp_install{,_tests}.rs` 与 `crates/libs/gateway-global/src/lib.rs`。审查 `GET/POST /v1/desktop/acp-install/{agent}` 和 `/v1/global/config/acp/installed` 的结果一致性。

## 步骤

1. 沿 `install_builtin_agent_with_log`、`built_in_agent_command`、`reviewed_agent_command` 和 `verify_fixed_linux_cli_launch` 审查固定/受管候选。发现有损坏的受管候选时，受管能力先拒绝并保留诊断。显式普通本地模式继续按已有规则审查，禁止因此把不受审的入口用于宿主投影。
2. 复用 `managed_runtime/linux_cli.rs` 的 arch、包/可执行摘要、固定 argv、隔离暂存、校验后 rename 与幂等路径。把确有逐适配器修改需求的 Linux 条目一开始分给 `crates/libs/acp-agent-registry/src/managed_runtime/linux_profiles/<key 的下划线形式>.rs` 或已存在同名子模块。集中登记入口，默认缺证拒绝或沿用原分支。现有 `patches/acp-model-source/<key>/` 保持补丁和摘要主来源。与任务 3 约定继续通过现有受审命令/校验 API 读同一候选，不复制摘要名单。
3. 对当前架构实测有差异时给出明确安装和探测结果。覆盖损坏缓存、下载或解包失败、并行安装与取消重试、符号链接/路径逃逸，以及非交互网关中重发现已装入口。保持现有可信来源、老配置显式覆盖以及正常原生启动语义。数字员工与打包内置入口由任务 5、6 单独验收。

## 测试计划

- 用 `python3 scripts/cargo_slot.py cargo test -j 1 -p acp-agent-registry --lib acp_linux_install_contract_` 跑新增的独立用例。先断言「已登记制品被替换时，受管路径拒绝且不降级」「冷装或中断不会留下可见半成品」并复跑。
- 变更网关接线时用 `python3 scripts/cargo_slot.py cargo test -j 1 -p gateway-desktop --lib acp_linux_install_http_` 跑同文件相邻的具名新测试。真实文件系统，下载使用固定本地测试归档。
- 完成证据含正向安装、重发现、负向篡改或重试和实际测试数。检查两种 GNU 架构条件与当前已用的 macOS 分支。
