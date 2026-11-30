# mayon-backup

restic 备份的**只读**概览：读取一个归用户所有、程序只读的配置文件，执行
`restic snapshots --json` 与 `restic stats --json`，展示快照数量、最新/最旧快照的
时间、主机与标签、数据量、超过阈值的告警和仓库所在文件系统的剩余空间。GUI 与
`--json` 共用同一份报告；程序绝不执行 backup、restore、forget、prune、check 等写
操作，也不写配置、缓存、历史或状态。

界面复用 `mayon-ui`（One Dark、`Color::Reset` 画布、小节标题 + 细分隔线、蓝色 `▎`
选中标记、右下通知，最小 72 × 18）；事件驱动、只在状态变化时重绘，失焦
（`FocusLost`）暂停后台查询。

```sh
mayon-backup                                  # 只读 TUI
mayon-backup --json                           # 稳定 JSON，供脚本/定时器
mayon-backup --config PATH --restic PATH      # 自定义配置与 restic 可执行文件
mayon-backup --help | --version
```

截至 2026-11-30，本机**没有安装 restic，也没有已部署的备份仓库**，所以默认运行会
显示“未配置”的空状态与配置示例；装上 restic 并配置仓库后才会查询。程序的
未配置/未安装路径有完整中文引导（见下）。

## 配置（用户所有，程序只读）

`${XDG_CONFIG_HOME:-~/.config}/mayon-backup/config.toml`。文件由用户创建和维护：
程序只读取，不创建、不改写、不迁移；文件缺失或损坏时显示默认空状态与配置示例。

```toml
# ~/.config/mayon-backup/config.toml（用户所有；程序只读，不会创建或改写）
repo = "/mnt/backup/restic"            # 必填：本地路径或 restic URL（sftp:/rest:/s3:/rclone:）
# password_file = "/path/to/password"  # 可选：restic --password-file
# host = "nixos-btw"                   # 可选：只统计该主机名的快照
newest_max_age_hours = 48             # 可选：最新快照超过该小时数告警（默认 48）
```

- `repo`（必填，字符串）是 restic 仓库位置：绝对/相对本地路径，或 restic 支持的
  URL（`sftp:`、`rest:`、`s3:`、`rclone:`、`local:` …）。`~/` 按 `$HOME` 展开；
  `local:` 前缀到 `df` 时会被剥掉。没有 `repo` 的文件视为损坏配置。
- `password_file`（可选，字符串）：传给 `restic --password-file`。相对路径相对
  配置文件所在目录解析，`~/` 展开。未配置时不传该参数，restic 自己的
  `RESTIC_PASSWORD` / `RESTIC_PASSWORD_COMMAND` 环境变量仍然生效（继承，不读取）。
  文件不存在时报告会在 `warnings` 里提示，但仍让 restic 决定成败。
- `host`（可选，字符串）：只影响“最新/最旧快照”与超阈值告警的统计范围——只统计
  `hostname` 等于该值的快照；快照表仍然列出所有主机的快照。配置了但没有任何匹配
  快照时给出警告，不会把“没有本机快照”误报成“过期”。
- `newest_max_age_hours`（可选，正整数，默认 48）：最新快照年龄超过该小时数时，
  界面显示黄色 `!` 警号与告警行，`--json` 的 `repository.age_exceeded` 为 `true`，
  退出码为 1。

解析器只接受本程序需要的 TOML 子集：顶层 `key = "字符串" | '字符串' | 整数`、
`#` 注释；未知键与 `[table]` 段被忽略以便向前兼容。字符串支持 `\" \\ \n \r \t`
转义；解析错误带行号（例如 `第 2 行：字符串缺少结尾的引号`）。加载逻辑在
`src/config.rs`，测试覆盖缺失/损坏/不可读文件、行号错误、`~/` 与相对路径解析、
以及“加载不创建/不改写文件”。

## 只读边界

程序只会构造并执行下面三条命令：

```sh
restic --repo <repo> [--password-file <file>] --no-lock --no-cache snapshots --json
restic --repo <repo> [--password-file <file>] --no-lock --no-cache stats --json --mode raw-data
df -P -B1 <本地 repo 路径>          # 仅本地仓库；远程仓库不探测
```

- **只读子命令**：`src/restic.rs` 只提供 `snapshots` 与 `stats` 两个命令构造函数；
  `READ_ONLY_SUBCOMMANDS` 列出全部允许值，`FORBIDDEN_SUBCOMMANDS`
  （backup/restore/forget/prune/check/unlock/repair/rewrite/copy）有单元测试保证任何
  命令行都不包含它们。CLI 也没有任何参数能触发写操作。
- **不写仓库**：`--no-lock` 阻止 restic 往仓库写锁文件；**不写本地缓存**：
  `--no-cache` 阻止 restic 写 `$XDG_CACHE_HOME/restic`。两者都是 restic 官方全局
  选项（见 <https://restic.readthedocs.io/en/stable/manual_rest.html>），使查询在
  只读仓库上也能工作。
- **不交互**：子进程 stdin 为 `null`，需要输入仓库密码时 restic 会立即报错并显示在
  错误摘要里，而不是把 TUI 挂住等待输入。
- **不写任何东西**：没有配置写入、没有缓存、没有历史/状态文件，没有日志文件；`df`
  与 restic 都只读。`r` 重新读取配置文件（只读）并重新查询。
- **网络**：只有 restic 自己会连接远程后端；本程序不发起别的网络请求、无遥测。

`--json` 的 `error.command` 字段和 TUI 的“执行的命令”一栏会给出实际执行的完整命令
（shell 引号仅用于展示，执行从不经过 shell），方便用户手动复现和排查。

## 未配置 / 未安装时的引导

TUI 与 `--json` 都把状态建模为 `status`：

| 状态 | 触发条件 | TUI 显示 | `--json` 关键字段 |
|---|---|---|---|
| `ok` | 仓库可读 | 摘要 + 快照表 | `repository`、`snapshots` 有值 |
| `unconfigured` | 配置文件缺失、不可读、解析失败或缺少 `repo` | 居中提示“备份尚未配置”+ 配置文件路径 + **完整配置示例**；程序不会创建文件 | `config.state`（`missing`/`invalid`/`defaults`）、`config.error` |
| `restic_missing` | 找不到 restic 可执行文件 | “未找到 restic”+ 精确命令 + 错误摘要 + 安装建议 | `error.kind = "restic_missing"`，`error.command` |
| `repo_unreachable` | restic 退出码非 0（路径/URL/密码错误） | “无法访问 restic 仓库”+ 精确命令 + stderr 首行摘要 + 检查建议 | `error.kind = "repo_unreachable"`，`error.summary` |
| `query_failed` | JSON 无法解析、程序无法启动等 | “restic 查询失败”+ 命令 + 错误摘要 | `error.kind = "bad_output"` / `"unexpected_failure"` |

安装建议（界面与 JSON 中都会出现）：`nix shell nixpkgs#restic` 临时使用、把 restic
放进 PATH，或用 `--restic /绝对/路径/restic` 指定。当前 `packages/mayon-tui/default.nix`
的 `tools` 输出 wrapper 的固定 PATH 只包含 docker、libvirt、nix、wl-clipboard、
xdg-utils，**不包含 restic**；因此部署时必须由系统/Home Manager 提供 restic，或用
`--restic PATH`（本 crate 不修改 `default.nix`）。

## TUI

| 键 | 行为 |
|---|---|
| `j/k`、`↑/↓` | 移动选中快照 |
| `PgUp/PgDn` | 翻页 |
| `Home/End`、`g/G` | 首/尾 |
| `Enter` | 打开选中快照详情（`j/k` 滚动，`Enter`/`Esc` 关闭） |
| `r` | 重新读取配置文件并重新查询（完成后右下角通知“已刷新”或失败提示） |
| `?` | 帮助（含只读边界、配置路径与键位） |
| `q` / `Esc` | 退出；浮层打开时先关闭浮层 |
| `Ctrl+C` | 立即退出 |

- 首页先画加载态，后台 `spawn_blocking` 查询完成后经 channel 回到 UI 线程再绘制；
  没有固定帧率循环。
- 失焦暂停：`FocusLost` 中止在途查询，重新聚焦时恢复（已有结果保留，不重复查询）；
  `r` 可强制刷新。
- 快照表按时间新到旧；列：时间（本地时区 `YYYY-MM-DD HH:MM`）、主机、标签、距今。
- 顶栏用绿色 `●` 表示可读；空仓库、配置的 host 无快照、最新快照过期时改为黄色
  `!` + `空仓库` / `本机无快照` / `快照过期`，正文同时给出对应警告行。
- 年龄在每次绘制时用当前时间从快照 epoch 重新计算，所以窗口长期打开不会显示过期
  年龄；`--json` 的 `age_seconds` 按报告生成时刻计算。
- 仓库不可达/未配置时正文给出中文引导、精确命令与错误摘要；未配置时还给出可直接
  复制的配置示例。
- 空仓库（可读但没有快照）提示“仓库里还没有快照”并说明本工具不会执行备份。
- 远程仓库不探测剩余空间，摘要显示“—（远程仓库不适用）”；本地仓库的 `df` 失败只
  产生警告，不影响快照报告。
- 最小 72 × 18；更小终端显示共用提示。暂无鼠标支持。

## `--json`

输出恰好一行 JSON 对象（字段顺序固定，`null` 字段保留），退出码见下。

```json
{"version":"0.1.0","generated_at":1796014966,
"config":{"path":"/home/mayon/.config/mayon-backup/config.toml","state":"loaded","error":null,
"repo":"sftp:backup@nas:/srv/restic","password_file":null,"host":"nixos-btw","newest_max_age_hours":48},
"status":"ok","error":null,
"repository":{"snapshot_count":2,"host_snapshot_count":1,
"newest":{"id":"…","short_id":"aaaa1111","time":"2026-11-30T05:02:46Z","epoch":1796014966,
"age_seconds":0,"hostname":"nixos-btw","username":"mayon","tags":["home","daily"],
"paths":["/home/mayon"],"program_version":"restic 0.17.3"},
"oldest":{"…":"…"},
"newest_age_seconds":0,"oldest_age_seconds":0,"age_exceeded":false,
"total_bytes":5368709120,"total_file_count":123456,
"free_space":{"path":"/mnt/backup/restic","mount":"/","available_bytes":563658752}},
"snapshots":[{"…":"…"}],
"warnings":[]}
```

| 字段 | 类型 | 含义 |
|---|---|---|
| `version` | string | 本 crate 版本（`CARGO_PKG_VERSION`） |
| `generated_at` | number | 报告生成时刻（Unix 秒）；年龄以此为基准 |
| `config.path` | string \| null | 解析到的配置路径；`defaults` 状态为 null |
| `config.state` | string | `loaded` / `missing` / `invalid` / `defaults` |
| `config.error` | string \| null | 配置读取/解析错误（带行号） |
| `config.repo` / `password_file` / `host` | string \| null | 生效值（`~` 已展开、相对密码文件已解析）；未配置时 null |
| `config.newest_max_age_hours` | number | 生效阈值 |
| `status` | string | `ok` / `unconfigured` / `restic_missing` / `repo_unreachable` / `query_failed` |
| `error` | object \| null | 致命错误：`{kind, summary, command, suggestion}`；`kind` 为 `restic_missing` / `repo_unreachable` / `bad_output` / `unexpected_failure` |
| `repository` | object \| null | 仅在 `ok` 时非 null，见下 |
| `repository.snapshot_count` | number | 仓库快照总数 |
| `repository.host_snapshot_count` | number \| null | 配置了 `host` 时的匹配数；未配置为 null |
| `repository.newest` / `oldest` | object \| null | 统计范围内（有 `host` 时仅该主机）最新/最旧快照；无可解析时间时为 null |
| `repository.newest_age_seconds` / `oldest_age_seconds` | number \| null | 相对 `generated_at` 的秒数 |
| `repository.age_exceeded` | bool | 最新快照是否超过阈值 |
| `repository.total_bytes` / `total_file_count` | number \| null | `restic stats --mode raw-data` 的结果；stats 失败为 null 且写入 `warnings` |
| `repository.free_space` | object \| null | `{path, mount, available_bytes}`；远程仓库或 `df` 失败为 null |
| `snapshots[]` | array | 全部快照（不受 host 过滤影响），新到旧；字段同 `newest` |
| `warnings` | string[] | 非致命问题：`df`/`stats` 失败、密码文件缺失、时间无法解析、host 无匹配等 |

## 退出码

| 码 | 含义 |
|---|---|
| `0` | TUI 正常退出；或 `--json` 且 `status = "ok"`、仓库至少有 1 个快照、（配置了 `host` 时）该主机有快照、最新快照未超过阈值 |
| `1` | `--json` 报告为未配置 / restic 缺失 / 仓库不可达 / 查询失败 / 空仓库 / 配置的 host 无快照 / 最新快照超过阈值 |
| `64` | 参数错误，或非交互式 stdout 下未用 `--json` |
| `74` | 终端或输出错误 |

## 实现结构

```
src/config.rs   只读 config.toml 子集解析、示例、路径/`~` 展开、状态
src/runner.rs   命令执行边界（CommandSpec、Runner、SystemRunner、显示用 shell 引号）
src/restic.rs   snapshots/stats/df 命令构造、restic JSON 与 df 解析、失败摘要
src/report.rs   Overview/Repository/SnapshotRow、年龄与阈值、稳定 JSON
src/app.rs      事件驱动状态、键位、后台查询、失焦暂停
src/ui.rs       mayon-ui 绘制：摘要、快照表、引导页、详情/帮助浮层
src/cli.rs      --json/--config/--restic/--help/--version
tests/cli.rs    端到端：help/参数/未配置/损坏配置/缺 restic/假 restic 脚本
```

测试通过注入 `Runner`（`test_support::FixtureRunner`）使用 fixture JSON，**不启动真实
restic**；少数测试用 `/bin/sh` 脚本替身验证生产路径的进程启动与输出捕获，也用真实
`df` 验证本地仓库剩余空间（临时目录）。

## 验证

```sh
cd packages/mayon-tui
nix develop --command bash -c 'cargo test -p mayon-backup && cargo clippy -p mayon-backup --all-targets -- -D warnings && cargo fmt -p mayon-backup -- --check'
```

当前结果：库 86 个单元测试 + 8 个端到端测试全部通过，clippy `-D warnings` 与
`rustfmt --check` 通过。覆盖：配置缺失/损坏/行号/只读性；restic JSON（缺字段、未知
字段、非法 JSON、stats）；`df` 解析与失败；命令只读断言（不含写子命令、含
`--no-lock --no-cache`）；快照排序、年龄、host 过滤、阈值告警；缺失 restic / 仓库
不可达 / bad output 的命令与摘要；`--json` 字段形状；TUI 各状态渲染、选中/详情/帮助/
过小终端/无背景填充。

运行时验证（本机，2026-11-30）：

- `mayon-backup --json`（默认路径）：`status: unconfigured`、`config.state: missing`、
  退出码 1，且没有创建 `~/.config/mayon-backup/`。
- 临时配置 + 假 restic 脚本：`status: ok`、2 个快照、`total_bytes` / 快照年龄正确，
  退出码 0；本地仓库配置下 `free_space` 来自真实 `df`（`mount: "/tmp"`，字节数与
  `df -P -B1` 输出一致）。
- 隔离 tmux 会话 120 × 34 中运行真实 TUI，捕获到：摘要（仓库/主机/阈值、快照数、
  最新/最旧、数据、剩余空间）、快照表、`Enter` 详情浮层、`?` 帮助浮层；
  未配置状态下显示“备份尚未配置”+ 完整配置示例；缺失 restic 状态下显示“未找到
  restic”、完整命令、错误摘要、安装建议与 `repo`。

### 未验证项

- 本机没有 restic、也没有已部署仓库：真实的 `restic snapshots/stats` 从未运行。
  JSON 解析、命令构造与结果建模由 fixture 与 `/bin/sh` 替身脚本验证；
  `--no-lock`、`--no-cache`、`stats --mode raw-data` 只是按 restic 官方文档构造，
  未针对具体 restic 版本实测。`df` 分支只在本机 `/tmp` 上实测过。
- 未验证真实远程后端（sftp/rest/s3/rclone）的连接、密码文件与
  `RESTIC_PASSWORD` / `RESTIC_PASSWORD_COMMAND` 环境变量行为；这些依赖 restic 本身。
- 未在真实 Kitty 窗口中做像素级视觉核对（只有 `TestBackend` 与 tmux 文本捕获），
  未验证鼠标交互（未实现）、超长标签/路径的截断观感，以及终端缩放下的 CJK 换行。
- 未单独执行 `nix build .#checks.x86_64-linux.mayon-tui`（它会构建整个
  `packages/mayon-tui` 工作区，需在仓库根统一运行）；本 crate 的 cargo
  test/clippy/fmt 已通过。

## 删除方法

删除 `crates/backup`、workspace `members` 里的 `crates/backup`、
`packages/mayon-tui/default.nix` 中的 `"tools mayon-backup"` 映射及
`packages/mayon-tui/README.md`、`docs/tools.md` 的对应条目。没有用户数据需要迁移；
用户自己的 `~/.config/mayon-backup/` 不归程序所有。
