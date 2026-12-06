# OpenAI 订阅 ACP 编辑器复验计划

使用已登录的 OpenAI 订阅和 `gpt-6.2-sol`，在 ShiJu macOS ARM 开发环境逐项重跑上一组 Rue.js 纯文本编辑器任务。范围为 [ACP 验收](../../docs/dev/acp/ACP验收.md) 中的 40 个编辑器任务，以及旧计划中同样跑过 DeepSeek Flash 的 Claude Code。每张卡保留原用户提示、适配器和相对产物目录。

## 公共执行约定

- 从 [任务入口](prompt.md) 按顺序执行。每项使用一个独立执行会话和一个新的 ShiJu ACP 聊天会话。前项先完成验收，或记录明确阻塞并恢复环境，再进入下一项。断流从原请求续传，修复后优先使用本项原会话。原会话无法恢复且须重跑时，先记录并关闭前次，再开替代会话。
- 每项负责自己的排障、必要修复和复验。先定位认证、连接选取、模型目录、ACP 协议、工具审批、SSE 或产物的首个失败边界，复用受管驱动和原有权限。状态、证据、环境恢复和重跑条件记入对应编号卡。通过后将脱敏回执归入 [ACP 验收](../../docs/dev/acp/ACP验收.md) 的订阅组。
- 用原 Rue.js 工作区。目标目录已有文件时，使用私有 Rue.js 副本并从空目标目录开始，保持 `acpdemo/<ACP>/` 相对路径，记录副本来源。每轮保存初始和结束状态以及工作区普通文件摘要，排除 `.git`、`node_modules`、`target`，检查目录外变化。
- 复用开发实例已有授权，沿用本项原请求的 `full_access: true` 和运行时权限边界。预设如需临时启用，只调整当前适配器，读回确认并在本项结束时恢复。原始证据存入权限为 `0700` 的本机私有目录，回执只记录脱敏摘要。

## 开发网关与订阅连接

1. 在 ShiJu 仓库根目录用 `shiju-dev-cargo`。先核对开发网关监听、当前检出的二进制、桌面登录所属的网关及请求范围。需要构建或修复时运行 `python3 scripts/cargo_slot.py cargo build -p vw-cli --bin shiju`，按技能复用槽位启动，记录 PID、日志和二进制摘要。修复时先定向复现本项失败，再检查受影响包和目标，测试用有效过滤条件，Rust 重型编译串行。网关可独立验收本组的 ACP 请求。
2. 按登录所在开发实例和项目设置 `ACP_GATEWAY`、`ACP_WORKSPACE` 与 `ACP_HEADERS`。沿用客户端的有效授权、`X-Platform-ID`、`X-Company-ID`、`X-Directory`，最后一项使用本次实际 Rue.js 路径。历史租户为 `10001 / 100010005`。`ACP_HEADERS` 设为 `0600`，避免在终端和回执输出账号或授权值。
3. 查询 `GET /v1/provider/connections`（带当前 `directory`）、`GET /v1/provider` 和 `GET /v1/models`。核实已有连接的 `provider_id=openai`、`method_id=chatgpt-token-sharing`、`inference_available`、选用状态和授权模型 `gpt-6.2-sol`。若账号已登录但当前范围查不到连接，先核对桌面对应的网关、租户、用户和目录。确认的订阅连接尚未选用时，用项目连接选择入口并记录原选项，任务结束恢复临时选择。模型固定 `openai/gpt-6.2-sol`，来源固定 `session_model`。连接或选模失败时保留原拒绝。
4. 查 `GET /v1/global/config/acp/installed`、`GET /v1/agent?include_disabled=true` 和本项 `GET /v1/acp-model-source/<ACP>`。需要安装时用 `POST /v1/desktop/acp-install/<ACP>`，按受管合同核对版本和入口，按需跑独立连接诊断。用 [macOS 模型连接矩阵](../../docs/dev/acp/model-connection-acceptance/README.md#macos) 排查既有协议准入条件，以本项实测为准。

## 通用聊天和验证

从本项复制 `ACP_AGENT` 及原用户提示。将原提示存为 `ACP_PROMPT` 指向的私有 UTF-8 文件，设置私有 `ACP_RUN`、网关、项目目录和头文件变量。创建请求时省略 `session_id`。如需先持久化模型绑定，在同一个项目范围先用 `POST /v1/session` 新建一次，再用 `PUT /v1/session/{id}/acp-model-source` 提交 `agent` 为后端 key、`selection` 为 `{"source":"session_model","model":"openai/gpt-6.2-sol"}`，给聊天请求补上这个会话 ID。

```bash
umask 077
python3 - "$ACP_AGENT" "$ACP_WORKSPACE" "$ACP_PROMPT" > "$ACP_RUN/request.json" <<'PYCODE'
import json
from pathlib import Path
import sys

agent, cwd, prompt = sys.argv[1:]
request = {
    "agent": agent,
    "model": "openai/gpt-6.2-sol",
    "acp_model_source": "session_model",
    "options": {"cwd": cwd, "full_access": True},
    "messages": [{"role": "user", "content": Path(prompt).read_text().rstrip("\n")}],
}
print(json.dumps(request, ensure_ascii=False))
PYCODE
curl -sS -N --max-time 300 -H @"$ACP_HEADERS" \
  -H 'Content-Type: application/json' \
  --data-binary @"$ACP_RUN/request.json" -D "$ACP_RUN/response.headers" \
  -o "$ACP_RUN/response.sse" -w '%{http_code} %{time_total}\n' \
  "$ACP_GATEWAY/v1/chat/stream"
```

- 记录 curl 退出码、HTTP、耗时和 SSE。断流先核对原会话，按 `x-vw-stream-request-id` 与 `Last-Event-ID` 续传同一请求。正向验收要求一个正常 `chat.done`、零 `chat.error` 和真实工具写入。
- 通过 `GET /v1/session/{id}/ui/summary`、`GET /v1/session/{id}/acp-options` 核对实际 ACP 后端、权限与 `selected_model`，以连接和推理证据核对实际使用订阅。
- 核对页面入口与运行说明、实际本仓库 `@rue-js/rue` 引用、纯文本输入、实时字数和 `localStorage` 保存与恢复。根据编号卡要求执行浏览器行为检查或静态产物核对，同时比较目标目录外文件摘要。
- 状态使用 `未开始`、`已阻塞`、`待回归` 或 `已完成`。修复或回执按仓库约定收尾。提交先核对授权和范围，证据和编号卡保留供查证与重跑。
