# 模型供应商与订阅接入任务提示词

按批次顺序执行。同批次的任务可并行。复制对应提示到独立对话框。

## 批次 1

### 任务 1：建立网关连接管理与授权边界【批次 1】 依赖：无

```text
执行 `.plans/2026-12-01-模型供应商-订阅接入/1-网关连接管理.md`。
```

### 任务 2：接通 models.dev 与账号模型目录【批次 1】 依赖：无

```text
执行 `.plans/2026-12-01-模型供应商-订阅接入/2-模型目录与账号快照.md`。
```

## 批次 2

### 任务 3：按授权连接执行普通会话请求【批次 2】 依赖：任务 1、2

```text
执行 `.plans/2026-12-01-模型供应商-订阅接入/3-普通会话转发.md`。
```

### 任务 4：将桌面设置接到网关连接接口【批次 2】 依赖：任务 1

```text
执行 `.plans/2026-12-01-模型供应商-订阅接入/4-桌面多方式连接.md`。
```

## 批次 3

### 任务 5：适配手工 API Key【批次 3】 依赖：任务 1、2、3

```text
执行 `.plans/2026-12-01-模型供应商-订阅接入/5-手工-api-key.md`。
```

### 任务 6：适配网关环境变量 API Key【批次 3】 依赖：任务 1、2、3

```text
执行 `.plans/2026-12-01-模型供应商-订阅接入/6-网关环境变量-key.md`。
```

## 批次 4

### 任务 7：ChatGPT 订阅 OAuth【批次 4】 依赖：任务 1、2、3

```text
执行 `.plans/2026-12-01-模型供应商-订阅接入/7-chatgpt-订阅登录.md`。
```

### 任务 8：Codex 旧版浏览器订阅登录【批次 4】 依赖：任务 1、2、3

```text
执行 `.plans/2026-12-01-模型供应商-订阅接入/8-codex-浏览器登录.md`。
```

### 任务 9：Codex 旧版设备码订阅登录【批次 4】 依赖：任务 1、2、3

```text
执行 `.plans/2026-12-01-模型供应商-订阅接入/9-codex-设备码登录.md`。
```

### 任务 10：GitHub Copilot 设备码登录【批次 4】 依赖：任务 1、2、3

```text
执行 `.plans/2026-12-01-模型供应商-订阅接入/10-copilot-设备码登录.md`。
```

### 任务 11：SuperGrok 设备码订阅登录【批次 4】 依赖：任务 1、2、3

```text
执行 `.plans/2026-12-01-模型供应商-订阅接入/11-supergrok-设备码登录.md`。
```

### 任务 12：Google AI 套餐 OAuth【批次 4】 依赖：任务 1、2、3

```text
执行 `.plans/2026-12-01-模型供应商-订阅接入/12-google-ai-订阅登录.md`。
```

### 任务 13：Claude Code 本机登录与代理会话【批次 4】 依赖：任务 1、2、3

```text
执行 `.plans/2026-12-01-模型供应商-订阅接入/13-claude-本机代理登录.md`。
```

### 任务 14：GitLab Duo 浏览器 OAuth【批次 4】 依赖：任务 1、2、3

```text
执行 `.plans/2026-12-01-模型供应商-订阅接入/14-gitlab-duo-oauth.md`。
```

### 任务 15：GitLab Duo 个人访问令牌【批次 4】 依赖：任务 1、2、3、5

```text
执行 `.plans/2026-12-01-模型供应商-订阅接入/15-gitlab-duo-pat.md`。
```

### 任务 16：Poe 浏览器授权换 API Key【批次 4】 依赖：任务 1、2、3

```text
执行 `.plans/2026-12-01-模型供应商-订阅接入/16-poe-浏览器登录.md`。
```

### 任务 17：OpenCode Console 账号设备授权【批次 4】 依赖：任务 1、2、3

```text
执行 `.plans/2026-12-01-模型供应商-订阅接入/17-opencode-console-账号登录.md`。
```

### 任务 18：OpenCode Go 套餐 API Key【批次 4】 依赖：任务 1、2、3、5、6

```text
执行 `.plans/2026-12-01-模型供应商-订阅接入/18-opencode-go-key.md`。
```

### 任务 19：Kimi Code 套餐 API Key【批次 4】 依赖：任务 1、2、3、5、6

```text
执行 `.plans/2026-12-01-模型供应商-订阅接入/19-kimi-code-key.md`。
```

### 任务 20：MiniMax Token Plan API Key【批次 4】 依赖：任务 1、2、3、5、6

```text
执行 `.plans/2026-12-01-模型供应商-订阅接入/20-minimax-套餐-key.md`。
```

### 任务 21：Z.ai 与智谱 GLM Coding Plan API Key【批次 4】 依赖：任务 1、2、3、5、6

```text
执行 `.plans/2026-12-01-模型供应商-订阅接入/21-glm-套餐-key.md`。
```

### 任务 22：阿里云 Coding Plan API Key【批次 4】 依赖：任务 1、2、3、5、6

```text
执行 `.plans/2026-12-01-模型供应商-订阅接入/22-阿里云-coding-key.md`。
```

### 任务 23：阿里云 Token Plan API Key【批次 4】 依赖：任务 1、2、3、5、6

```text
执行 `.plans/2026-12-01-模型供应商-订阅接入/23-阿里云-token-key.md`。
```

### 任务 24：火山方舟 Coding Plan API Key【批次 4】 依赖：任务 1、2、3、5、6

```text
执行 `.plans/2026-12-01-模型供应商-订阅接入/24-火山方舟-套餐-key.md`。
```

### 任务 25：腾讯云 Coding Plan API Key【批次 4】 依赖：任务 1、2、3、5、6

```text
执行 `.plans/2026-12-01-模型供应商-订阅接入/25-腾讯云-coding-key.md`。
```

### 任务 26：腾讯云 Token Plan API Key【批次 4】 依赖：任务 1、2、3、5、6

```text
执行 `.plans/2026-12-01-模型供应商-订阅接入/26-腾讯云-token-key.md`。
```

### 任务 27：小米 MiMo Token Plan API Key【批次 4】 依赖：任务 1、2、3、5、6

```text
执行 `.plans/2026-12-01-模型供应商-订阅接入/27-小米-mimo-套餐-key.md`。
```

### 任务 28：SCNet Token Plan API Key【批次 4】 依赖：任务 1、2、3、5、6

```text
执行 `.plans/2026-12-01-模型供应商-订阅接入/28-scnet-套餐-key.md`。
```

### 任务 29：KUAE Cloud Coding Plan API Key【批次 4】 依赖：任务 1、2、3、5、6

```text
执行 `.plans/2026-12-01-模型供应商-订阅接入/29-kuae-套餐-key.md`。
```

### 任务 30：Umans AI Coding Plan API Key【批次 4】 依赖：任务 1、2、3、5、6

```text
执行 `.plans/2026-12-01-模型供应商-订阅接入/30-umans-套餐-key.md`。
```

### 任务 31：OpenCode Console 服务账号 API Key【批次 4】 依赖：任务 1、2、3、5

```text
执行 `.plans/2026-12-01-模型供应商-订阅接入/31-opencode-console-服务账号-key.md`。
```

### 任务 32：Kimi 原生设备码与代理会话【批次 4】 依赖：任务 1、2、3

```text
执行 `.plans/2026-12-01-模型供应商-订阅接入/32-kimi-原生设备码.md`。
```

### 任务 33：OpenRouter API Key 与账号模型发现【批次 4】 依赖：任务 1、2、3、5

```text
执行 `.plans/2026-12-01-模型供应商-订阅接入/33-openrouter-key.md`。
```

### 任务 34：AWS Bedrock Profile / SSO【批次 4】 依赖：任务 1、2、3

```text
执行 `.plans/2026-12-01-模型供应商-订阅接入/34-bedrock-aws-profile.md`。
```

### 任务 35：AWS Bedrock API Key【批次 4】 依赖：任务 1、2、3、5、6

```text
执行 `.plans/2026-12-01-模型供应商-订阅接入/35-bedrock-bearer-key.md`。
```

### 任务 36：Azure OpenAI / Foundry Entra ID【批次 4】 依赖：任务 1、2、3

```text
执行 `.plans/2026-12-01-模型供应商-订阅接入/36-azure-entra-cli.md`。
```

### 任务 37：Azure OpenAI / Foundry API Key【批次 4】 依赖：任务 1、2、3、5、6

```text
执行 `.plans/2026-12-01-模型供应商-订阅接入/37-azure-api-key.md`。
```

### 任务 38：Google Vertex AI ADC / 项目凭据【批次 4】 依赖：任务 1、2、3

```text
执行 `.plans/2026-12-01-模型供应商-订阅接入/38-vertex-adc.md`。
```

### 任务 39：Google Vertex AI Express Mode API Key【批次 4】 依赖：任务 1、2、3、5、6

```text
执行 `.plans/2026-12-01-模型供应商-订阅接入/39-vertex-express-key.md`。
```

### 任务 40：DigitalOcean Gradient 浏览器 OAuth【批次 4】 依赖：任务 1、2、3

```text
执行 `.plans/2026-12-01-模型供应商-订阅接入/40-digitalocean-浏览器登录.md`。
```

### 任务 41：Snowflake Cortex 浏览器 OAuth【批次 4】 依赖：任务 1、2、3

```text
执行 `.plans/2026-12-01-模型供应商-订阅接入/41-snowflake-浏览器登录.md`。
```

### 任务 42：Snowflake Cortex PAT / Bearer【批次 4】 依赖：任务 1、2、3、5

```text
执行 `.plans/2026-12-01-模型供应商-订阅接入/42-snowflake-访问令牌.md`。
```

### 任务 43：阶跃星辰 Step Plan API Key【批次 4】 依赖：任务 1、2、3、5、6

```text
执行 `.plans/2026-12-01-模型供应商-订阅接入/43-阶跃星辰-套餐-key.md`。
```

## 批次 5

### 任务 44：统一回归所有连接方式与普通会话【批次 5】 依赖：任务 1–43

```text
执行 `.plans/2026-12-01-模型供应商-订阅接入/44-多方式统一回归.md`。
```
