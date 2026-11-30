# mayon-notes

只读的 Obsidian vault 浏览器，唯一写操作是往 inbox 日记追加一条捕捉。沿用
`mayon-ui` 的 One Dark 无边框设计：`Color::Reset` 画布、标题 + 细分隔线、
蓝色 `▎` 选中标记（不填充行底色）、右下角五秒通知，最小 72 × 18。

```sh
mayon-notes                     # 默认 vault：~/Documents/notes/learning
mayon-notes --vault PATH        # 覆盖配置/默认值
mayon-notes --help
mayon-notes --version
```

## 功能

- 递归扫描 vault 内 `*.md`（跳过以 `.` 开头的隐藏项与符号链接），按修改时间从新到旧排列；mtime 相同按相对路径排序。
- 列表显示标题、vault 相对路径和修改时间；选中行使用蓝色 `▎` + 亮色加粗文字，不填充背景。
- `/` 增量搜索：复用 `mayon-ui` 的 `search::Matcher`，支持中文、全拼和首字母，多词 AND；标题或相对路径命中都算。命中字符用现有黄色高亮，标题行右侧计数显示 `命中 N / 总数`（无查询时显示 `N 篇`），`Esc` 清除查询。
- 预览把 markdown 按块渲染成纯文本：标题显示级别与标题文字，列表/任务/引用/代码块/分隔线各有结构标记；不解析链接目标、不做完整语法高亮。顶部显示相对路径与本地修改时间。
- `o` 用 `$EDITOR`（回退 `$VISUAL`，再回退 `vi`）打开当前笔记；编辑期间挂起 TUI，退出后恢复并重新扫描。
- `b` 扫描全库中的 `[[name]]`、`[[name|alias]]`、`[[name#heading]]`、`![[name]]`，列出反向链接；裸名按文件名匹配，含 `/` 的链接按 vault 相对路径匹配，同名笔记不区分（Obsidian 的 link cache 才是权威）；排除自引用。
- `n` 打开单行输入，Enter 写入 inbox 当天的日记，成功后重新扫描；`Esc` 取消。
- `r` 重新扫描 vault；`q` 退出；`?` 帮助。

## 配置

`${XDG_CONFIG_HOME:-~/.config}/mayon-notes/config.toml`，两行均可省略：

```toml
vault = "~/Documents/notes/learning"
inbox = "Inbox"   # 相对路径按 vault 根目录解析；绝对路径原样使用
```

- 配置**只读**：程序不创建、不改写、不迁移该文件；不存在时使用默认值（`~/Documents/notes/learning` 与 `Inbox`）。解析失败的行会以右下角通知提示并回退默认值。
- 只识别顶层 `vault` / `inbox` 字符串；未知键与 `[table]` 段被忽略，便于未来扩展。
- `--vault PATH` 覆盖配置和默认值；`inbox` 仍按配置解析（相对路径跟随新的 vault）。

## 按键

| 场景 | 按键 | 行为 |
|---|---|---|
| 列表 | `j/k`、`↑/↓` | 移动选择 |
| 列表 | `PgUp/PgDn`、`Home/End`、`g/G` | 翻页 / 首尾 |
| 列表 | `Enter` | 预览当前笔记 |
| 列表 | `/` | 进入增量搜索（保留上次查询） |
| 列表 | `n` | 打开捕捉输入 |
| 列表 | `r` | 重新扫描 vault |
| 列表 | `Esc` | 先清除查询，否则退出 |
| 搜索输入 | `↑/↓` | 仍可移动列表选择 |
| 搜索输入 | `Enter` / `Esc` | 保留查询 / 清除查询并退出输入 |
| 预览 | `j/k`、`PgUp/PgDn`、`Home/End`、`g/G` | 滚动 |
| 预览 | `o` / `b` / `n` | 编辑器打开 / 反向链接 / 捕捉 |
| 预览 | `Esc` | 返回列表 |
| 反向链接 | `j/k`、`PgUp/PgDn`、`g/G` | 滚动 |
| 反向链接 | `Esc`、`b`、`q` | 关闭 |
| 任意（非输入） | `?` / `q` / `Ctrl+C` | 帮助 / 退出 / 退出 |

输入行支持字符光标、Home/End、Ctrl+A/E、Ctrl+U/K/W、Alt+Backspace 与单行粘贴；真实终端光标跟随。

## 数据边界

- vault 只读：不创建、不修改、不删除笔记；预览和反向链接扫描都只读文件。
- 唯一写操作是 `n` 的捕捉：目标为 `inbox/YYYY-MM-DD.md`。**inbox 目录必须已存在**，不存在或不是目录时拒绝并提示，不会自动创建未知目录，也不会为了写入创建任何父目录。
- 当天日记已存在时追加 `## HH:MM` 小节，绝不覆盖；文件不存在时新建 `# YYYY-MM-DD` 标题。文件名只由本地时钟生成，不取自用户输入，因此没有路径穿越。
- 配置、缓存、历史与状态均不写；`o` 调用的编辑器可能修改笔记，这是用户主动操作，工具本身不写 vault。
- 不联网，无后台任务；渲染与数据都在单线程事件循环内完成。

## 验证

在 `packages/mayon-tui` 运行：

```sh
cargo test -p mayon-notes
cargo clippy -p mayon-notes --all-targets -- -D warnings
cargo fmt -p mayon-notes -- --check
```

单元测试使用临时目录 fixture（结束自动清理），不依赖真实 vault 或网络，覆盖：递归扫描与 mtime 排序、隐藏项/符号链接过滤、中文/拼音/首字母搜索与命中计数、wikilink 解析与反向链接、纯文本预览分块、inbox 缺失保护与文件/目录拒绝、日记新建与追加（含无结尾换行）、配置只读解析与默认值、编辑器请求、重扫后选择保持，以及 `TestBackend` 下的列表/搜索高亮/预览渲染。
