# Gemini CLI · Windows 模型连接

## 当前交付（2026-12-03）

复用前序提交 `9010064a0a` 的官方组件安装与逐文件校验，不再要求自托管 ZIP。固定输入仍为 Gemini CLI 0.66.0、Node 22.22.3、ConPTY 1.1.0 和 Node 许可证。生产网关 `/desktop/acp-install/gemini` 消费编译内置的组件配方；发现返回绝对 `node.exe`、绝对 JS 入口及固定 `--experimental-acp`。

本次将组件配方升级为 `0.66.0-windows-model-source-v1`，安装器先验证完整官方输入树，再应用固定历史补丁并验证完整最终树。两架构共享同一受审补丁文件，因此均登记六项原始/最终 JS 摘要；不改变 Node、ConPTY、许可证和其他官方成员，不调用 npm、生命周期脚本或外部 patch。版本目录与前序原版分离，原版不会被覆盖。

| Rust host | 受管安装入口（相对独立夹具 HOME） | 模型绑定状态 |
| --- | --- | --- |
| `x86_64-pc-windows-msvc` | `config/acp-runtime/windows/gemini-0.66.0-windows-model-source-v1-x86_64/node.exe` | 驱动与正向场景已写齐，待原生回归 |
| `aarch64-pc-windows-msvc` | `config/acp-runtime/windows/gemini-0.66.0-windows-model-source-v1-aarch64/node.exe` | 保留生产门槛，Windows 绑定明确拒绝 ARM64 |

两种架构的 `cli_local`、`session_model` 均仍为 `false`。安装可用不代表模型能力已发布。取得符合合同的原生回执前不提升生产支持。

## x64 绑定实现

- 绑定前验证完整已安装 Node/JS 身份，仅接受绝对脚本和 `--experimental-acp`；绑定后只追加一个 `--shiju-model-source`，生产启动验证只剥离这个精确后缀再核对完整基线。额外参数、YOLO 和跳过信任均不在允许范围内。
- 私有历史位于网关持久 state root 的 `shiju-acp-gemini-history/<launch-reference>`。引用包含租户、用户、项目、会话、供应商、模型及分代；命中相同引用复用，其他引用隔离。复用现有当前用户 DACL、普通祖先/重解析点验证和目录句柄，整个请求期间固定历史目录；请求结束撤销令牌、删除临时配置，保留历史。
- 核对固定原版源码后，读取 `C:\ProgramData\gemini-cli\system-defaults.json` 和 `settings.json`，按默认层、系统层顺序递归合并。拒绝管理员模型、modelConfigs、认证冲突和非对象安全段；保留工具限制与目录信任等兄弟配置。读取拒绝重解析文件，固定目录身份；将已核对的管理员快照和空默认层写入请求私有目录，避免子进程继承环境路径覆盖或重新读取变更后的默认层。
- 子进程使用现有连接环境隔离，仅接收会话中继令牌；供应商密钥不下发。模型别名锁定主请求、辅助及压缩请求；原生 Gemini 路由要求文本、流式与工具能力，Responses 继续按合同拒绝。ChatGPT 本机入口仍由任务 6 门槛控制，未扩大登录授权。

[Windows 驱动](../../../../../crates/libs/llm-runtime/src/acp/model_source/drivers/gemini_windows.rs) · [制品合约](../../../../../crates/libs/acp-agent-registry/src/managed_runtime/windows/gemini.json)

## 待统一回归

原有 `acp_bound_windows_gemini` 保留两个启动前拒绝场景，两架构均可独立执行，无制品解析器阻塞早已消除。新独立入口 `acp_bound_windows_gemini_x64_positive` 使用真实网关、正式发现与正式聊天路径，仅替换远端推理；读取 `gemini-positive.json`，覆盖两轮、并行工具调用 ID、文本/图片结果、thoughtSignature、取消及撤权，不包含 ChatGPT。

正向入口没有绕过生产能力门槛：当前直接运行会在选模门槛处红灯，不能称为成功。先在原生 x64 验证已安装绑定用例和制品/权限条件，再由统一回归按实际证据决定是否开放 x64 合约的模型来源并重跑真实网关入口。ARM64 与 ChatGPT 不随 x64 放行。

```powershell
rustc -vV
py -3 -m unittest discover -s scripts/tests -p test_windows_acp_components.py
py -3 scripts/cargo_slot.py cargo test -j 1 -p acp-agent-registry --lib windows_acp_components_
py -3 scripts/cargo_slot.py cargo test -j 1 -p llm-runtime --lib windows_gemini_
py -3 scripts/cargo_slot.py cargo test -j 1 -p llm-runtime --lib windows_gemini_installed_binding_uses_native_protocol_and_exact_managed_suffix -- --ignored
py -3 scripts/cargo_slot.py cargo test -j 1 -p vw-agent --test model_connections_end_to_end --features model-connection-test-support acp_bound_windows_gemini -- --ignored --exact --nocapture
py -3 scripts/cargo_slot.py cargo test -j 1 -p vw-agent --test model_connections_end_to_end --features model-connection-test-support acp_bound_windows_gemini_x64_positive -- --ignored --exact --nocapture
```

库测试的 ignored 入口使用唯一函数名过滤，确保实际命中 1 项。普通 llm-runtime 过滤预期运行 7 项、忽略 1 项；真实网关两个独立入口各预期运行 1 项。执行者记录实际命中数、退出码、源码/运行时摘要、脱敏认证布尔值和原生 host。

本轮实际仅做实现、测试编写、文本/语法检查与非 Cargo 制品准备：下载并核验固定官方 npm 归档，调用生产精确补丁函数生成六项管理态 JS，逐项与登记输出摘要比对。临时产物在 `/tmp/shiju-gemini-125-managed-input/runtime`，不构成 Windows 安装包或实机验收；未执行供应商代码。Cargo、单元测试、集成测试和 Windows 实机均未运行，有效测试数为 0，无原生成功回执。真正付费模型与浏览器授权继续只在已有授权的私有环境验收。
