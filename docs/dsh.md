---
summary: DeepSeek Harness 的命令、Web UI 和模型配置
read_when: 使用或配置 dsh，让 dsh 当执行代理
code: [aspects/dev/ai-agents/ai-agents.nix]
checks: []
---

# DeepSeek Harness 命令与 Web UI

`aspects/dev/ai-agents/ai-agents.nix` 安装 `dsh` 命令（含 `dsh web`），调用由 llm-agents 锁定的 DSH（版本见 `flake.lock`）。专用桌面启动器和它的 Chromium profile 已于 2026-12-02 移除：`dsh web` 提供同一套官方 Web UI 并打开默认浏览器，不再需要单独的窗口包装。Node 兼容修正已由上游 llm-agents 配方提供，本地不再重复替换。更新与构建记录见[优化记录](history/README.md)（原文 `optimization-2026-10-24.md`）。不依赖其他 AI CLI，也不通过 npm 临时下载另一份运行时。

## 使用

```sh
dsh --version
dsh --help
dsh web                    # 启动 Web UI，并打开默认浏览器（Firefox）
dsh web --no-open          # 只启动服务端，打印带 token 的 URL 自行打开
dsh headless --help
cd /path/to/project
dsh headless "分析当前项目并给出方案"
dsh headless --json "检查测试失败原因"
printf '%s\n' '总结当前目录的结构' | dsh headless
```

headless 每次处理一个任务，普通模式把最终答案写到 stdout、诊断与推理写到 stderr；`--json` 输出逐行 JSON 事件。工作目录是执行命令时的目录。任务可能调用工具修改文件，具体由任务和 Harness 权限策略决定。`--session-id` 继续已存在的会话，并非任意指定新会话 ID。

## 状态与模型

命令未收到有效 `DSH_HOME`（未设置、空串或纯空白）时，默认沿用原桌面启动器创建的 `${XDG_DATA_HOME:-$HOME/.local/share}/dsh-desktop/harness`（启动器移除后路径保留，避免迁移会话和插件数据），不重新加载旧 `~/.dsh` 插件。显式设置有效 `DSH_HOME` 可隔离脚本或 CI：

```sh
DSH_HOME=/absolute/path/to/isolated-harness dsh headless --help
```

隔离目录需要自己的模型和凭据配置。不要把密钥写到 Nix 字符串、命令参数或项目仓库。

同一个 Harness home 共用凭据和会话目录，模型选择则由 profile 管理：Web UI 使用 `profiles/web/cordis.patch.yml`，一次性命令使用 `profiles/headless/cordis.patch.yml`，home 层 `cordis.patch.yml` 才跨 profile 生效。更改 Web UI 默认模型不会自动同步到 headless。

两个 profile 都已存在，都声明 `opencode-go` / `deepseek-v4.1-flash`（web profile 另设 `reasoningEffort`），provider 的凭据引用一致。未手工改写模型 patch 或复制密钥；已安装命令的 `headless --dump-config` 也确认最终组合选择为该 Go 模型。这些属于配置核验，不等同于真实模型请求成功；Go 订阅能否完成当前任务仍取决于额度、端点及服务可用性。

源码与用法依据是已安装包的 `--help`、headless `startup.js`、`profile-boot` 与 credentials/default-model 文档；上游参考：[CLI](https://github.com/deepseek-ai/deepseek-harness/blob/master/apps/cli/README.md)、[官方使用指南](https://github.com/deepseek-ai/deepseek-harness/blob/master/docs/user/guide/index.md)。历史核验记录见[仓库审核](history/README.md)（原文 `repository-audit-2026-10-20.md`）。

## 作为执行代理（官方 key）

默认 profile 走 `opencode-go`（`deepseek-v4.1-flash`），凭据为 `OPENCODE_GO_API_KEY`，由 sops secret `opencode-go-api-key` 经 zsh 的 `secretExports` 注入（新开的 shell 才有）；未设置时报 `MISSING_CREDENTIAL`。写入或更换 key 用 `read -rs k && sops set secrets/secrets.yaml '["opencode-go-api-key"]' "\"$k\"" && unset k`，再重建。改用官方 API 时写一个补丁文件，用 `--patch` 传入，不改 profile（`DEEPSEEK_API_KEY` 由 shell 从 sops 注入；可用模型以 `GET https://api.deepseek.com/models` 为准）：

```yaml
- id: agent-default-model
  config: { provider: deepseek, model: deepseek-v4-pro }
- id: llm-pi-ai
  config:
    providers:
      deepseek: { apiKeyEnv: DEEPSEEK_API_KEY }
```

```sh
dsh --profile headless --patch patch.yml - < brief.md > final.md 2> dsh.log
```

headless 默认是 `workspace-write` 沙箱：只能写工作目录，私有 `/tmp` 不跨会话，所以 brief 和产物要放在工作树内被 Git 忽略的 `.work/`，且它不输出进度日志。
