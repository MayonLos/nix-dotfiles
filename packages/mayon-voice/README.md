# mayon-voice

本地中文语音输入。Rust 管理 socket activation、PipeWire 录音、状态通知、焦点保护、
上屏及空闲退出；Python 只承载 sherpa-onnx 官方绑定；可选的本地 LLM 后处理由 Rust 直连用户自己的 llama.cpp（旧 DeepSeek 润色 helper 保留为兼容路径）。
这避开自建 ONNX/CUDA FFI；默认使用 nixpkgs CPU 构建，不加载 CUDA、不探测 NVIDIA。
公开包工厂：`default.nix { pkgs }`；公开输出 `pkgs.mayonVoice` 和
`pkgs.mayonVoice.fcitxAddon`。公开 Rust 库 `mayon_voice` 导出 `Config`、XDG 路径、`client` / `client_with_timeout` 以及只读的 `llm` 后处理模块；工具箱通过这套 socket API 查看状态，daemon 不再依赖 TUI 库。

## 使用

先由主代理选择 `voice-input` aspect，应用并刷新图形会话后使用：

```sh
mayon-voice models fetch  # 显式联网获取校验哈希的模型；识别不自动下载
mayon-voice start
mayon-voice stop
mayon-voice toggle
mayon-voice status       # JSON；不包含转写正文
mayon-tools voice       # 工具箱的中文状态页；通过现有 socket 通信
mayon-voice config       # 输出默认 TOML，用户自行保存修改
mayon-voice llm-check    # 本地 LLM 后处理诊断（可选；不写配置）
```

`start`/`stop` 幂等；识别期间不允许开始第二次录音。`toggle` 在 500ms 内重复收到时忽略并刷新防抖窗口，长按持续重复不会反复开启/结束；显式 `start` / `stop` 不经过防抖。识别期间的再次操作只发送一次“正在识别”提示，完成后重置。录音最长默认 120 秒（可设 1–600），
单次识别最长等待 120 秒，超时释放引擎并报错。默认输入设备由 PipeWire 选择，16kHz/mono/PCM16；`input_device` 可设 PipeWire target 名称。
worker 用 WebRTC VAD 丢弃静音。daemon 在开始录音时向 worker 发 `warm` 请求，SenseVoice/Paraformer
的 Python 启动、依赖导入与模型加载和录音并行，停止录音后只剩解码；模型后续复用，空闲 600 秒退出并释放模型。
预加载失败不打断录音，错误仍在识别阶段按原路径报告；如果首次录音没有语音，模型已加载但不会推理。
结束录音时对 `pw-record` 退出的轮询从 10 ms 收到 2 ms，`stop` 与“识别中”切换更早返回。
daemon 空闲时用 `poll(2)` 等待 control socket（不再每 20 ms 轮询），命令到达立即唤醒；
只有录音/识别期间才按 20 ms 检查录音子进程和完成通道。
Whisper CLI 是兼容路径，每次识别新建进程并加载模型，不常驻复用；其 warm 指标最多
表示系统页缓存已热，不能与 sherpa 的驻留模型等同。
非流式模型的首字与整句同时返回，必须把首字延迟按“停止录音至整句返回”理解，
不能宣称流式首字延迟。`status` 查询不延长空闲计时；socket 自身随图形 target 安装。

服务不启动于登录，只有 socket 监听；首次命令激活服务。通知显示录音、识别和结果状态，
不显示正文。通知使用 `notify-send -p/-r` 复用 ID，状态保存在私有 runtime 的 `notification.json`，并绑定通知服务的 D-Bus owner；服务重启后不会误替换其他应用的新 ID。录音/识别状态有 15 分钟兜底过期，完成、静音或失败替换为 4 秒通知；正常退出关闭通知，进程重启先关闭遗留通知。通知均标记 transient，不进入通知历史。当前采用通知，没有新增 layer-shell 浮标或实时音量条。工具箱为可选查看器，
关闭查看器不会取消录音；通知与 CLI 状态仍工作。

## 配置及状态

没有配置文件使用默认值。`~/.config/mayon-voice/config.toml` 完全归用户写入；HM 不生成，
不 activation patch；建议目录 `0700`、文件 `0600`。修改在下次服务启动读取。
可从 `mayon-voice config` 生成与当前用户 XDG 路径匹配的默认配置。示例：

```toml
engine = "sensevoice"
model_dir = "/home/mayon/.local/share/mayon-voice/models/sensevoice"
device = "cpu"
threads = 4
input_device = "auto"
delivery = "auto"
hotwords = ["NixOS", "Rust", "线性代数"]
idle_seconds = 600
max_record_seconds = 120
polish = false
key_file = "/run/secrets/deepseek-api-key"
```

`engine`、模型文件布局和可用 backend 见 [engine/README.md](engine/README.md)。
CPU 默认不请求 CUDA。可选 GPU 限于 Whisper CLI：设置 `engine = "whisper-cli"`、
`device = "cuda"`、`model_file = "/path/to/ggml-model.bin"` 与
`whisper_binary = "/path/to/cuda-whisper-cli"`；只有 stderr 确认选中 CUDA backend 才接受结果。
用户需另行提供已带 CUDA 的 CLI，本包不从源码编译 CUDA 或自动安装大型 GPU runtime。
该可选路径只有参数/日志判定测试，没有 GPU 硬件实测。热词配置是否可用于 decoder
取决于引擎；不支持的引擎会明确说明，不能用强制替换冒充识别 hotword。

模型保留在 `$XDG_DATA_HOME/mayon-voice/models`（默认 `~/.local/share/…`），显式下载校验
固定 SHA256、私有临时文件、完成后移动；不会在日常录音中联网。
用户拥有模型与下载缓存。选择运行时下载而非 Nix fetchurl 是为了让大模型不进入每代
system closure、避免未选择 feature 就拉模型；代价是包构建不证明模型存在，首次需下载。

录音只暂存 `$XDG_RUNTIME_DIR/mayon-voice/capture-*.wav`：目录 `0700`，音频 `0600`，
成功、失败或结束录音时删除。服务启动会清理自身 runtime 的旧录音；未完成录音在
进程异常退出后可能残留到下次启动或 runtime 清理。不写录音/转写历史、正文日志。
Whisper CLI 的 VAD 中间音频同样位于该私有 runtime 的 `whisper-*` 临时目录，
正常完成自动清理，异常残留在下次服务启动清理。control socket `0600`，只有同一 UID 可连接。没有遥测或后台网络请求。

## 上屏与隐私

[Fcitx addon](fcitx/) 在 Fcitx 主循环中调用 `InputContext::commitString`，适用于
支持 Fcitx 的 Wayland/XIM/GTK/Qt frontend。开录捕获焦点 token，提交要求同一 input
context 仍是 Fcitx 最近聚焦对象且不是密码框。应用禁用 IME、错误的 GTK/Qt/XMODIFIERS 环境、未加载
addon 或焦点改变均可能导致拒绝。未使用剪贴板传递 Fcitx 正常路径正文。

`delivery = "auto"` 优先 Fcitx，失败自动复制到 Wayland 剪贴板并通知手动粘贴；
不猜测终端和 GUI 的粘贴键。此回退会替换现有剪贴板，可能被已有剪贴板历史记录，
不尝试读取或恢复原内容；需要避免复制时用 `delivery = "fcitx"`（失败直接报错）。
`clipboard` 总是复制，`wtype` 是用户显式选择的 virtual-keyboard 路径，
发送首键前等待 150ms，让客户端处理新 virtual keyboard 的初始化，避免测试中出现的首字符丢失。

wtype 成功退出不能证明应用收到了文字，尤其 XWayland；因此不能作为自动成功判据，
也不在其后自动复制/粘贴重复文本。没有能保证“所有程序”的通用上屏协议：Fcitx 正常
注册的应用可直接提交，其余依赖手动粘贴。真实 QQ/微信还需应用后现场核验。

## 可选润色（旧 DeepSeek 路径）

`polish = true` 才向固定 `https://api.deepseek.com/chat/completions` 发送当前句子及热词。
这会使文本离开设备；录音始终不上传。密钥只通过 `key_file` 运行时文件读取，
沿用 inventory 的 sops secret owner/mode（不修改既有秘密声明）。不从环境获取 token，
不在 Nix、store、命令参数、通知或日志包含 key。主进程以 3 秒 deadline 约束 helper，
超时、认证失败或响应异常均返回原文；默认关闭。没有读取真实凭据做联网验证。
若 `~/.config/mayon-voice/llm.toml` 已启用本地后处理，当前句子只走本地 LLM，
不会再调用 DeepSeek（避免同一句话被重复外发）。

## 本地 LLM 后处理（可选，无需密钥）

`~/.config/mayon-voice/llm.toml` 归用户所有，程序只读；文件缺失时功能关闭且不联网。
修改在下次 daemon 启动读取。示例（`mayon-voice llm-check` 在文件缺失时也会打印）：

```toml
enabled = true
endpoint = "http://127.0.0.1:8080"
model = "Qwen3.5-9B-Q4_K_M.gguf"
mode = "polish"        # polish | translate
direction = "auto"     # auto | zh-en | en-zh（仅 translate 使用）
timeout_ms = 5000      # 100..=120000
```

- `endpoint` 只支持 `http://`（本机 llama.cpp 默认无 TLS；代码不支持 https、代理或证书配置）。
  省略路径时自动使用 `/v1/chat/completions`，并从同一地址派生 `GET /v1/models` 供诊断使用。
  启动服务示例：
  `llama-server -m ~/.local/share/llama-cpp/models/<model>.gguf --host 127.0.0.1 --port 8080 -c 8192 --reasoning off`。
- `mode = "polish"` 做轻量整理（标点、口头语、明显同音错字）；`mode = "translate"` 翻译，
  `direction = "auto"` 依据识别文本是否含 CJK 字符决定 zh-en / en-zh。
- 热词沿用 `config.toml` 的 `hotwords`，以提示词形式注入（最多 100 个）；模型仍可能不采用。
- **严格兜底**：超时、连接失败、HTTP 非 200、响应不是 JSON、缺少 content、清洗后为空，
  都交付原始 ASR 文本，并在 systemd journal 记录一行可读原因（不含正文）。上屏最多等待
  `timeout_ms`；本地模式失败不会回退到 DeepSeek。
- 语音输入本身不受影响：后处理在现有 worker 线程内进行，daemon 的 socket/status 仍可响应。

诊断：

```sh
mayon-voice llm-check
```

未找到 `llm.toml` 时打印示例并以 0 退出；`enabled = false` 时不发起任何网络请求；
配置错误或 `GET /v1/models` 失败时打印原因并以 1 退出。成功时列出模型数量与列表；
如果配置的 `model` 不在列表中只提示，不阻止使用（llama.cpp 通常按已加载模型忽略该字段）。

本地冒烟（2026-11-30）：`mayon-voice llm-check` 对真实 llama-server（Qwen3.5-9B，`127.0.0.1:18080`）
返回 1 个模型并退出 0；服务不可达时退出 1 并打印连接错误；`enabled = false` 与缺失配置均不联网。
超时/HTTP 错误/空响应的原文回退由 `cargo test` 的本地 mock HTTP 覆盖。未验证真实麦克风链路下的
端到端润色/翻译，以及不同模型对提示词的遵循程度。

## 开发与验证

独立 Cargo workspace 和 `Cargo.lock`；无 UI 依赖，Python 引擎实现保持独立。

```sh
CARGO_BUILD_JOBS=6 cargo test --locked
CARGO_BUILD_JOBS=6 cargo clippy --locked --all-targets -- -D warnings
cargo fmt --all --check
python3 engine/test_worker.py
python3 tests/daemon.py target/debug/mayon-voice
python3 tests/notifications.py target/debug/mayon-voice # 需要 dbus-next；自动启动私有 D-Bus
```

进程测试只用私有 runtime 与替身录音/引擎，不连接真实 PipeWire、Fcitx 或桌面。
包含命令幂等、识别期间拒绝重复录音、权限与删除、空闲释放、真实 fd3 传递。
隔离基准与桌面截图不等于应用配置或真实麦克风验收。

### 性能测量（2026-12-01）

真实 SenseVoice int8 模型（229 MB，`models/sensevoice`）与模型自带 `test_wavs/zh.wav`；私有
runtime 里的替身 `pw-record` 按实时回放该 wav，替身 `busctl`/`notify-send`，release 构建，
每项 6 次取中位数：

| 指标 | 改动前 | 改动后 |
|---|---|---|
| 停止录音→完成（daemon 首次识别，2.2 s 录音） | 738 ms | 42 ms |
| 停止录音→完成（模型已加载） | 48 ms | 42 ms |
| `stop` 命令响应 | 10.4 ms | 3.4 ms |
| daemon 空闲 10 s 唤醒 | 0 | 0 |

单进程 Python worker：解释器+import 约 37 ms；`warm` 请求（导入 `sherpa_onnx`/`numpy`/
`webrtcvad` 并加载模型）约 685 ms，现在与录音并行；5.6 s 真实语音 warm 解码约 65 ms，首次解码
已与后续相同；120 s 音频 WAV 读取 0.36 ms、VAD 9.2 ms，均不是瓶颈因而未改。worker 常驻 RSS
峰值约 480 MB，由 int8 模型与 onnxruntime 决定。通知与 Fcitx 提交各自是一次 `busctl`/`notify-send`
进程调用，通知在独立线程异步执行、不阻塞 control socket，本次未改。真实麦克风、PipeWire 录音
链路、Fcitx 实机提交与通知服务仍需桌面环境验证。

`mayon-tools voice` 状态页的 `/` 使用共享中文、全拼、首字母和大小写不敏感多词 AND 过滤；
输入立即生效，Enter 保留结果，输入中 Esc 恢复打开前过滤，列表 Esc 先清过滤再退出。
方向键、PgUp/PgDn 和滚轮滚动信息，g/G 到首尾；过滤与刷新保留当前信息行。
标题显示匹配数/总数和当前过滤，无匹配提示 Esc 清除。
输入支持字符光标和单行粘贴，未知 Ctrl/Alt 组合不会写入文字。

录音默认绑定为专用 `Super+Shift+XF86Assistant` 的松开事件；旧 `Super+Shift+V` 已撤销。界面页签与键盘路由由工具箱拥有，daemon 只接受既有 socket 命令。
