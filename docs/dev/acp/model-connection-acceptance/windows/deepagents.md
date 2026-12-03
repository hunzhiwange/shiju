# DeepAgents · Windows 模型连接静态记录

| 原生 Rust host | Node.js 22.22.3 候选 ZIP SHA-256 | 生产安装合同 | 原生回执 |
| --- | --- | --- | --- |
| `x86_64-pc-windows-msvc` | `6c8d54f635feff4df76c2ca80f45332eb2ff57d25226edce36592e51a177ee33` | `pending` | 待回归 |
| `aarch64-pc-windows-msvc` | `00be129a09e8872cd52d3bb8bba12412c5733d2224123a482a2dca4a6fbf2586` | `pending` | 待回归 |

两架构候选均通过固定的架构对应 `node.exe` 启动 `deepagents-acp@0.1.42` 的 `node_modules/deepagents-acp/dist/cli.js`，以 stdio 运行 ACP，锁定 `deepagents@1.16.5`。上游适配器 npm 归档的合同 SHA-256 为 `df98cb054af600568086fc91726501480443b3248e73f09cc1a754745a28617e`。前序任务 39 已记录候选和补丁。共享安装器已支持固定 ZIP 内随包 Node 与固定 JS 身份，但不执行 npm。当前候选尚未形成双架构完整受审 ZIP、逐文件摘要与原生辅助件证据，仍须在私有 DACL、重解析点检查和进程隔离下验明入口。正式启动的二次身份检查还需分别校验固定入口参数、宿主批准的动态模型及工作区参数。 [Windows 制品合同](../../../../../crates/libs/acp-agent-registry/src/managed_runtime/windows/deepagents.json) · [前序任务 39 记录](../../windows/deepagents.md)

共享提交 `5fe52fb082` 将旧 `stream_inner` 的统一拒绝改为按受审驱动和真实协议准入。现有 DeepAgents 驱动锁定 `openai:<id>` 与工作区，只向子进程提供私有回环中继令牌。受管补丁显式关闭 Responses API，实际客户端合同为流式 `POST /v1/chat/completions`。Windows 按受审制品判断模型来源能力，正式分派先验证启动资格，再选择路由和写入中继配置。 [绑定准入](../../../../../crates/libs/llm-runtime/src/prompt.rs) · [正式分派](../../../../../crates/libs/llm-runtime/src/acp/model_source/drivers/mod.rs) · [DeepAgents 驱动](../../../../../crates/libs/llm-runtime/src/acp/model_source/drivers/deepagents.rs) · [受管补丁](../../../../../patches/acp-model-source/deepagents/apply.py)

| 场景 | 两架构静态预期 | 回环推理请求预期 |
| --- | --- | --- |
| API key，Chat → Chat | 网关建立并选中供应商连接后，在 `session_model` 选模阶段以 `UnsupportedCli` 拒绝。协议匹配，正向会话待受审 Windows 制品与隔离接线。 | 0 |
| ChatGPT GPT-6.1 Sol，Chat → Responses | 当前 Windows 生产入口在建立连接时返回 `unsupported model connection method`，受任务 6 的本机授权门槛约束。 | 0 |
| 独立 `cli_local` | 当前生产合同在启动前拒绝。取得受审 Windows 制品后，用独立本地配置核对。 | 待回归 |

任务 6 的登录回执仅影响 ChatGPT 分支。平台和登录门槛就绪后，当前绑定合同仍只接受原生协议匹配，预期在选模协议检查拒绝 Chat → Responses。两种架构的实际拒绝阶段仍待原生复验。 [本机登录门槛](../../../../../crates/vw-agent/src/provider/connections/chatgpt.rs) · [原生协议校验](../../../../../crates/libs/llm-runtime/src/prompt.rs)

共享提交 `16d86e170a` 已将固定 ZIP 内的 Node PE、绝对脚本与固定 argv 绑定，并过滤加载器环境。此路径无 npm 安装步骤，不能直接消费当前 Node ZIP 加 npm tgz 候选。前序任务 39/53 仍需交付双架构完整受审固定 ZIP 及逐文件身份，并接入 DeepAgents 驱动追加的宿主批准模型/工作区参数；完整 argv 校验不能用放宽参数代替。正向会话和 `cli_local` 启动继续受这些实施输入与原生隔离接线阻塞。已有两项单测与双拒绝夹具覆盖当前边界，本轮不重复添加。 [固定 ZIP 接线](../../windows/packaging.md#固定-zip-的-nodejs-入口)

## 统一回归

预登记的 `acp_bound_windows_deepagents` 读取双架构夹具。当前缺受审可启动制品，夹具省略 `runtime`，只声明两个启动前结束的场景。`20f8c0ed88` 已通过 `validate_prelaunch_rejections` 接入无制品的连接及选模拒绝场景；仅连接/选模阶段的拒绝可省略制品，所有会触发启动的用例仍要求受审制品。子进程在无 `runtime` 时跳过制品复制和发现，继续执行正式网关断言。旧解析器阻塞已消除，这两个拒绝分支待统一回归。两项独立 Windows 单测已接入，覆盖 Chat 协议分派与两种模型来源的能力和启动门槛。 [夹具](../../../../../crates/vw-agent/tests/fixtures/acp-model-connections/windows/deepagents.json) · [测试入口](../../../../../crates/vw-agent/tests/model_connections_end_to_end.rs) · [共有解析器](../../../../../crates/vw-agent/tests/support/acp_bound.rs)

在两种架构各自运行以下命令。第二条预期命中 2 项单测，第三条预期精确命中 1 项集成测试，其中包含两个独立拒绝场景。

```powershell
rustc -vV
py -3 scripts/cargo_slot.py cargo test -j 1 -p llm-runtime --lib windows_deepagents_
py -3 scripts/cargo_slot.py cargo test -j 1 -p vw-agent --test model_connections_end_to_end --features model-connection-test-support acp_bound_windows_deepagents -- --ignored --exact --nocapture
```

受审制品就绪后，从正式聊天入口补验原生 Chat 两轮回复、同一工具 ID 与结果回放、取消关闭上游流、错误来源和撤权后零新增请求。分别记录 OS、Rust host、源码版本、制品版本和摘要、退出码、实际命中数、请求协议与认证布尔值。实测零请求时，协议与认证标为不适用。回环与获授权的真实账户回执分别留存。

本轮只完成静态核对和用例编写。Cargo 检查、编译、单元测试、红绿灯、Windows 原生回环和真实账户验收均未执行，实际运行用例数为 0，无实际退出码、请求或认证回执。
