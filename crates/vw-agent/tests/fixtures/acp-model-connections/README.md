# ACP 绑定连接原生验收夹具

每个编号任务维护自己平台的 `<platform>/<key>.json`。平台为 `macos`、`linux` 或 `windows`，key 使用正式注册名。入口名为 `acp_bound_<platform>_<key>`，其中 key 的连字符改为下划线。缺少夹具或当前目标的记录会使显式运行的用例失败。

## 原生运行时

顶层字段为 `platform`、`key` 和 `hosts`。`hosts` 按发版 target triple 索引，每项包含 `runtime` 和 `scenario`。例如数字员工夹具的结构如下，摘要和版本须替换为实际制品值。

```json
{
  "platform": "macos",
  "key": "employee-acp",
  "hosts": {
    "aarch64-apple-darwin": {
      "runtime": {
        "discovery": "employee",
        "entry": "bin/shiju",
        "version": "1.0.0",
        "sha256": "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa"
      },
      "scenario": {"kind": "employee"}
    }
  }
}
```

将 `SHIJU_ACP_BOUND_RUNTIME_ROOT` 指向专用、无凭据的运行时目录。验收会将其中的 `bin/` 和 `config/acp-runtime/` 复制到隔离环境。运行时入口以该目录为基准，并验证 SHA-256。记录审查时识别的版本。 `reviewed` 走受审制品发现，`installed` 走正式注册表的本机发现，两者都要求发现到同一个绝对入口。数字员工使用 `employee` 并提供启用了 `employee-acp-test-support` 的 debug ShiJu 二进制。

## 连接场景

普通 ACP 的 `scenario` 为 `{"kind":"bound","cases":[...]}`。每个 case 在独立网关和隔离目录执行，包含下列字段。

| 字段 | 取值 |
| --- | --- |
| `connection` | `api_key` 或 `chat_gpt` |
| `model` | 上游应收到的精确模型 ID |
| `client_protocol`、`upstream_protocol` | `chat`、`responses`、`messages` 或 `gemini`。ChatGPT 上游使用 `responses`。 |
| `expected` | 接受或拒绝条件 |

- 成功场景使用 `{"outcome":"reply","turns":[...],"revoked_error":"固定错误片段"}`。至少两次请求须在同一会话内返回完整回复。每个 turn 提供本轮 `prompt`、按顺序排列的 `requests` 和预期 `reply` 文本片段。要覆盖取消时可追加包含 `"cancel":true` 的单请求 turn，`reply` 此时可为空。夹具在撤销后重试原会话，并要求没有额外推理请求。
- 每个预期 request 提供 `fields` 和 `frames`。`fields` 将 JSON Pointer 映射到要精确断言的合成值。用它检查工具名、调用 ID 和下一次请求中的同一 ID 及工具结果。`frames` 是合法的上游流式响应对象，Chat SSE 可用 `"[DONE]"` 终止。
- 拒绝场景使用 `{"outcome":"reject","phase":"chat","error":"固定错误片段"}`。阶段可取 `connection`、`selection` 或 `chat`，每种拒绝均要求上游零推理请求。

当前 Windows 生产网关限制 ChatGPT 本机授权时，使用 `connection` 阶段的拒绝场景记录该边界。支持的原生协议仍从已保存并选中的 API key 连接验收。

运行时安装、握手与模型请求是独立的断言。提交夹具时使用合成请求断言和响应帧。收集回执时仅保留 `acp-bound-result` 和 `acp-bound-runtime`，以及实际主机、源码版本、命令、退出码和有效测试数。所选原生用例须通过 `-- --ignored --exact --nocapture` 才会显示成功回执。
