# 任务 3｜接通 Linux 模型与挂载能力门控

先阅读并遵守 [公共执行规则](plan.md)，再执行本任务。

批次：【批次 1】　依赖：无

状态：未开始

目的：让 Linux 能力查询与正式会话按照同一套受审能力执行。

来源：drivers::capabilities、launch_route、validate_linux_session_mcp、skill_mounts::validate

会话范围：只做现有集中分发的逐 key 接线与共同负向验证。每个供应商的实际能力在批次 2 证明。

## 文件

- 独占 `crates/libs/llm-runtime/src/acp/{request.rs,model_source/mod.rs,model_source/drivers/mod.rs,skill_mounts/mod.rs}` 与 `acceptance_support/{platform_dispatch_tests,linux_platform_tests}.rs`。
- 需要时读写 `crates/vw-agent/src/gateway/api/handlers/session/acp_options.rs`，维持现有数据契约。不写供应商 driver、专属挂载模块或安装器。

## 步骤

1. 核对 `capabilities` 广告、`launch_route` 选模及 `do_stream_request_acp` 的启动检查。保留现有 Linux GLM、iFlow、VT Code 等生产分支的逐项边界，追踪仅供验证的候选。把批次 2 所需逐 key Linux 判断接入既有 driver/挂载模块。每个供应商已有 driver 文件，Linux 实现由该文件和已有适配器挂载模块拥有。只需固定目标与受审启动条件，禁止添加用户开关、通用路径白名单或把整个架构设为可用。
2. 将能力与请求检查对齐：源模式、架构、制品、协议、受管启动身份任何一项缺失即维持对应不支持；选择源、挂载和重连仍重验。连接既有握手、配置和流程恢复。保留模型选择的会话绑定、租户隔离、Provider 凭据边界及会话首次发送前的切换。
3. 先将可独立的每个 key 接到自己的 driver/挂载文件，沿用已实现能力或默认拒绝。为通过验收的键明确注册各自组合。挂载仍执行审批、call ID、授权撤销和技能只读检查。不得用显式绕过分支跑通过明面验收。

## 测试计划

- 先加 `acp_linux_dispatch_contract_` 用例断言同一目标命令从缺失到可用的能力变化、篡改失败、两种来源与挂载独立、恢复重验。失败和通过用 `python3 scripts/cargo_slot.py cargo test -j 1 -p llm-runtime --lib acp_linux_dispatch_contract_`。
- Linux 复验现有合同 `python3 scripts/cargo_slot.py cargo test -j 1 -p llm-runtime --lib acp_platform_dispatch_contract`。需要更新既有明确限制时先用实际组合证据定位，保留其他 key 的旧判定。
- 完成证据包括拒绝前无启动、正常调用走生产 dispatch，以及 macOS 行为回归。真实供应商能力仍由编号任务验证。
