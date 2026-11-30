# mayon-ai

本机 llama.cpp 对话 TUI：连接用户自己启动的 OpenAI 兼容 `llama-server`，校验
`GET /v1/models`，流式显示 `/v1/chat/completions` 的中文回答。界面复用
`mayon-ui` 的 One Dark 无底色画布、小节标题 + 细线、蓝色焦点标记与底部键位栏；
程序只读配置、访问本机服务，不发送 API key、无遥测。

## 配置（用户所有，程序只读）

默认路径 `~/.config/mayon-ai/config.toml`（尊重 `$XDG_CONFIG_HOME`）。文件缺失、
不可读或格式错误时回退到内置默认值并显示中文提示，程序照常启动：

```toml
# 全部字段都可省略
endpoint = "http://127.0.0.1:8080"        # 默认值；结尾 / 会被规范化
model = "Qwen2.5-Coder-7B-Instruct-Q4_K_M.gguf"  # 省略则使用 /v1/models 的第一项
system_prompt = "你是运行在本机 llama.cpp 上的助手。回答准确、简洁，使用中文。"
context_files = ["notes/project.md"]      # 可选；启动时只读，注入 system 消息
```

- 支持的 TOML 子集：基本字符串、字面字符串、三引号多行字符串、字符串数组、
  `#` 注释；未知键忽略以便向前兼容。解析错误会报告具体行号，并回退默认配置。
- `endpoint` 必须是 `http(s)://` 地址；程序用 `Client::builder().no_proxy()` 直连，
  即使环境导出了代理变量也不会把本机请求发给代理。
- `context_files` 相对路径相对配置文件所在目录，`~/` 相对 HOME；每个文件最多读取
  256 KiB，文件缺失只产生警告，不阻止启动。文件内容以带路径标注的段落追加到
  system 消息。
- 本 crate 不写任何配置文件、缓存或历史记录；对话只存在于进程内存。

## 启动 llama-server

模型放在 `~/.local/share/llama-cpp/models/`（本机两个只读 GGUF 文件，本 crate 不移动、
不删除、不下载模型）：

```sh
llama-server \
  -m ~/.local/share/llama-cpp/models/Qwen2.5-Coder-7B-Instruct-Q4_K_M.gguf \
  --host 127.0.0.1 --port 8080 \
  -c 8192 -ngl 0 -n 256
```

`--host 127.0.0.1` 保持本机监听；`-ngl 0` 是冒烟验证使用的纯 CPU 配置，可按需去掉。
服务就绪后启动 `mayon-ai`；服务未启动时界面显示明确的中文错误、启动命令建议、
`endpoint` 与实际配置文件路径，并可用 `R` 重试。

## 键位

| 键 | 行为 |
|---|---|
| `Enter` | 发送输入；生成中不会重复发送 |
| `Esc` | 取消当前生成（保留已生成的部分），或关闭浮层 |
| `↑/↓`、`PgUp/PgDn`、滚轮 | 滚动对话；`Ctrl+Home` 顶部，`Ctrl+End` 回到底部并跟随 |
| `c` / `Ctrl+Y` | 通过 `wl-copy` 复制最后一条回答；输入框非空时 `c` 仍是普通字符 |
| `?` | 帮助（含配置路径、服务地址、完整模型列表与隐私说明） |
| `Ctrl+C` | 退出确认；生成中确认退出会中断请求 |
| `R` | 连接失败时重试 `/v1/models` |

输入框为空时 `c` 触发复制，因此以字母 c 开头的消息请先输入空格，或使用 `Ctrl+Y` 复制。
长消息由 Ratatui 按终端单元格宽度自动换行，CJK/emoji 不会被截断或拆裂。

## CLI 诊断

```sh
mayon-ai [--config PATH]                 # 打开 TUI
mayon-ai --check [--config PATH]         # GET /v1/models，列出模型，0/1 退出码
mayon-ai --ask "提示词" [--config PATH]  # 非交互式流式提问，打印回答、usage 与耗时
mayon-ai --help | --version
```

`--check` / `--ask` 打印到 stderr 的提示包含：实际读取的配置文件、endpoint、
选择的模型以及上下文文件告警；stdout 只保留诊断结果或模型输出。

## 实现结构

```
src/config.rs     TOML 子集解析、配置来源/缺省回退、上下文文件读取与截断
src/api.rs        reqwest 客户端、/v1/models、SSE 流式 chat completions、usage/timings
src/sse.rs        跨 chunk／跨 UTF-8 边界的增量 SSE 行解析
src/chat.rs       多轮消息状态机（Streaming→Complete/Cancelled/Failed）与请求历史
src/error.rs      连接/超时/HTTP/协议错误的中文映射与启动建议
src/app.rs        终端无关状态、键位、滚动、取消、后台事件（连接/流/剪贴板）
src/tui.rs        mayon-ui 绘制：欢迎页、消息流、输入行、状态页脚、帮助/退出浮层
src/clipboard.rs  wl-copy PATH 查找与复制，缺失/失败时中文提示
src/main.rs       TUI 事件循环（tokio select + crossterm EventStream）与 CLI
```

流式请求在 `tokio` 任务中执行，增量经 channel 回到 UI 线程；`Esc` 通过 abort 任务取消，
迟到的旧请求事件由 `(连接 generation, 请求 id)` 丢弃。页脚显示最近一次请求的耗时
（生成中实时刷新）以及服务返回的 token usage（`usage` 缺失时回退 llama.cpp
`timings`，两者都没有时如实隐藏）。

## 验证

```sh
cd packages/mayon-tui
nix develop --command bash -c 'cargo test -p mayon-ai && cargo clippy -p mayon-ai --all-targets -- -D warnings && cargo fmt -p mayon-ai -- --check'
```

单元测试 73 个（lib）+ 3 个（bin），覆盖：配置解析与行号错误、多行字符串/数组/转义/
注释、配置路径与缺失回退、上下文文件读取与 UTF-8 边界截断；SSE 逐字节切分、CRLF、
注释行、多行 data、`[DONE]`、非法 UTF-8；流式 JSON（内容/结束/usage/timings/错误对象）；
模型列表解析；请求体字段白名单（无凭证/遥测）；消息状态机与历史过滤；错误映射与建议；
滚动/follow/取消/退出确认/断线时忽略输入；页脚耗时与 usage 文本；TUI 用 `TestBackend`
验证欢迎页、长 CJK 消息换行与滚动、页脚 token、退出浮层、过小终端提示；`wl-copy`
PATH 查找。

### 真实 llama-server 冒烟（已运行）

环境：`llama-server` version 9190 (b64739e)，模型
`~/.local/share/llama-cpp/models/Qwen2.5-Coder-7B-Instruct-Q4_K_M.gguf`
（4.68 GB，只读取）。启动命令（临时端口，验证后停止）：

```sh
llama-server \
  -m ~/.local/share/llama-cpp/models/Qwen2.5-Coder-7B-Instruct-Q4_K_M.gguf \
  --host 127.0.0.1 --port 18080 -c 2048 -t 8 -ngl 0 -n 128 -np 1 --no-ui
```

临时配置 `/tmp/mayon-ai-smoke/config.toml`：`endpoint = "http://127.0.0.1:18080"`、
`model = "Qwen2.5-Coder-7B-Instruct-Q4_K_M.gguf"`、中文 system prompt、以及一个
`context.md`（内容声明内部项目代号为“蓝鲸七号”）。

请求与结果：

```console
$ ./target/debug/mayon-ai --check --config /tmp/mayon-ai-smoke/config.toml
配置文件：/tmp/mayon-ai-smoke/config.toml（只读）
endpoint：http://127.0.0.1:18080
连接成功：GET http://127.0.0.1:18080/v1/models
模型：Qwen2.5-Coder-7B-Instruct-Q4_K_M.gguf
exit=0

$ ./target/debug/mayon-ai --ask "根据参考资料，内部项目代号是什么？请只回答代号。" --config /tmp/mayon-ai-smoke/config.toml
配置文件：/tmp/mayon-ai-smoke/config.toml（只读）
endpoint：http://127.0.0.1:18080 · 模型：Qwen2.5-Coder-7B-Instruct-Q4_K_M.gguf
蓝鲸七号
[86+5 tok（共 91） · 4.7s]
exit=0
```

回答命中 `context_files` 注入的代号，说明流式解析、usage 统计与上下文读取在真实服务上工作。
另在隔离 tmux 会话（100×30，`TERM=xterm-256color`）中运行真实 TUI 验证：

- 欢迎页显示 `● 已连接`、endpoint、配置文件、模型与“上下文文件 1 个”；
- 输入问题后先看到 `› 生成中 · 820ms`，完成后页脚为 `✓ 完成 · 4.8s` +
  `85+5 tok（共 90）`，回答“蓝鲸七号”正常显示；
- 第二次请求生成中按 `Esc`，消息标为 `助手 已取消`，页脚 `! 已取消 · 1.9s`，
  已完成的多轮历史保留；
- 输入框为空按 `c` 后右下角出现 `✓ 已复制最后一条回答`，且 `wl-paste` 返回“蓝鲸七号”
  （Wayland 会话内真实 `wl-copy`，PATH 中存在该程序）；
- `Ctrl+C` 打开居中“退出 mayon-ai？”确认浮层，`y` 退出；
- 指向未监听端口时 TUI 显示“无法连接 llama-server”、`llama-server -m ...` 建议、
  `R 重试  ? 帮助  Ctrl+C 退出`，进程不崩溃；`--check` 同样返回中文错误与退出码 1。

### 未运行/未验证

- 没有在真实 Kitty 窗口中做像素级视觉核对，只做了 `TestBackend` 与 tmux 文本捕获；
  未验证笔记本 GPU offload（冒烟用 `-ngl 0`）与多 slot 服务的模型路由。
- 未测试没有 `wl-copy` 的桌面；该分支由 `clipboard` 单元测试覆盖 PATH 查找与中文
  错误文本，真实剪贴板仅在当前 Wayland 会话验证成功路径。
- 未对公网 endpoint、鉴权、代理、遥测做运行时验证：代码不读取也不发送 API key，
  `no_proxy()` 直连配置地址，请求体仅含 model/messages/stream/stream_options；
  这是实现约束，不是外部服务测试。
