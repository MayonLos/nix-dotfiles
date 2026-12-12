---
summary: 求值、构建、应用、回滚、清理的命令和四个验证层级
read_when: 需要验证改动、应用配置、回滚或清理；汇报验证结果前
code: [nix/checks.nix, nix/dev.nix, flake.nix]
checks: [treefmt, architecture, docs]
---

# 操作与验证

## 验证层级

报告时写明达到哪一层，不把前一层写成后一层。

| 层级 | 示例 | 能证明什么 |
|---|---|---|
| 求值 | `nix flake check --no-build --no-write-lock-file` | 模块和检查能求值；`checks.architecture` 在此触发 |
| 构建 | 构建 check 或 toplevel | derivation 能生成；不激活任何东西 |
| 应用 | `nr` | 切换系统与 Home Manager generation |
| 实机 | 登录、启动应用、核对设备和文件 | 只证明实际执行过的那个行为 |

## 常用命令

```sh
git status --short && git diff --check
nix fmt                                      # 会改文件
nix flake check --no-build --no-write-lock-file
nix build --no-link --no-write-lock-file .#checks.x86_64-linux.<名>
nix build --no-link --no-write-lock-file --print-out-paths .#nixosConfigurations.nixos-btw.config.system.build.toplevel
nix eval --no-write-lock-file --raw .#checks.x86_64-linux --apply 'c: builtins.concatStringsSep " " (builtins.attrNames c)'   # 列出全部检查
```

检查登记在 `nix/checks.nix`。内存：全系统求值 3–7 GB，全量 checks 可达 9 GB，同一时刻只跑一个；本机 31 GB。

## 应用与回滚

- `nr`（`nh os switch`）或 `sudo nixos-rebuild switch --flake .#nixos-btw` 会改变运行系统，只有任务明确包含应用时才执行。需要在真实终端输入密码。内核或 NVIDIA 驱动的版本跨更新时先用 `sudo nixos-rebuild boot --flake .#nixos-btw` 暂存为默认 generation，重启后才生效：本机 eDP 由独显驱动，运行中切换会让旧内核模块与新用户态驱动不匹配。
- Home Manager 随系统一起切换，没有独立 switch。`nixos-rebuild test` 也会激活配置，不是只读检查。
- 应用后要手动处理的：合成器、greeter、内核相关改动要重新登录或重启。`noctalia.service` 用 `X-Restart-Triggers` 在生成的配置变化时重启；polkit agent 与 clipboard bridge 只随 `graphical-session.target` 启动；`desktop-benchmark` 是登录后一次性采样，切 generation 不会重跑。
- 应用后核对两件事：`readlink /run/current-system` 是新 toplevel，且 `systemctl status home-manager-mayon.service` 为 `active (exited)`。系统 generation 提升但 HM activation 失败时，用户配置仍是旧的；失败原因与恢复见 [desktop.md 排障](desktop.md#排障)。
- 从代理或自动化会话执行 `switch`：它会重启用户会话单元，可能中断正在运行的 GUI/代理。用 `systemd-run` 之类的分离方式执行并写日志，再从日志和上面两项核对结果，不要依赖发起的那个会话存活。Noctalia 以 `shell.launch_apps_as_systemd_services` 启动的应用有自己的 user service cgroup，shell 重启不会带走；修改前从 Noctalia 启动的旧进程仍继承 `noctalia.service` cgroup，需重启一次。
- 回滚：启动菜单选上一代，或 `sudo nixos-rebuild switch --rollback`。之后核对 system 和 Home Manager generation。回滚不能替代应用数据备份。
- `boot.loader.systemd-boot.bootCounting.enable = true`（26.11 起）：新 generation 连续 3 次未能启动会被 systemd-boot 自动跳过，回退到上一代；正常启动后计数器清零。它不改变 `timeout = 0` 的默认直启行为。
- 清理：`nc`（`nh clean all --keep 5 --keep-since 14d --keep-one`）会删旧 generation，确认不再需要回退和诊断后再用。`--keep-one` 为每个 direnv 项目保留一个 gcroot，避免项目 devshell 的源码（如 HAL flake inputs）被回收后 clangd 找不到头文件。

## 未跟踪文件

Git flake 只包含已跟踪文件，新文件 `git add` 后才进入求值。`path:.` 会把 `.work/` 等被忽略的文件带入 store，可能含秘密，不要用。确需临时诊断时，用 `git ls-files` 加显式文件构造快照，排除 `.git/`、`.work/`、`.team/`、`.worktrees/`、`result*`、运行时状态和秘密。

## 用户数据

配置迁移不等于删除数据。项目、模型、历史、登录状态、容器卷和 VM 镜像都要保留；移除功能时只撤回声明，数据是否清理由用户决定。

## 隔离视觉验证

不在用户的 Wayland 会话里开窗口、模拟按键，也不重启 fcitx5、umbriel 等桌面守护进程。

| 对象 | 方式 |
|---|---|
| Wayland 应用（Kitty、Neovim、GTK/Qt、文件选择器） | 私有无头 sway：`WLR_BACKENDS=headless WLR_LIBINPUT_NO_DEVICES=1`，独立 `XDG_RUNTIME_DIR`（路径要短，超过 `sun_path` 起不来）、`WAYLAND_DISPLAY`、`HOME`/XDG 与 D-Bus 会话；输出 2560×1600、scale 1.5；`grim` 指定该 socket 截图 |
| 终端界面 | 必须用真实 Kitty（放进上面的无头 sway）。tmux→HTML 转换看不出内边距、字体图标、背景色差异 |
| 设计稿 | HTML 用 nixpkgs chromium `--headless=new --screenshot` 渲染；`html{zoom:1.5}` 对应实机 1.5 缩放 |

无头 GUI 验证的已知坑（2026-12-11 审计确认）：

- 启动私有 sway 前必须 `unset DISPLAY WAYLAND_DISPLAY`；否则应用可能连到真实会话，窗口不会出现在私有 sway 里。
- `WLR_RENDERER=gles2` 与 `pixman` 都能映射 GTK3/GTK4/Qt Quick/Electron 窗口（gles2 打开真实 render node）；渲染器不是窗口缺失的原因。
- X11 路径必须让 **sway 自己管理 Xwayland**（config 里 `xwayland force`）；手工启动 `Xwayland :N -rootless` 没有 sway 的 XWM fd，窗口永远不会进入 sway 树。
- 判定“是否渲染”要看 `grim` 截图的字节数/颜色数，不能只看 `swaymsg -t get_tree`：旧一轮曾把已渲染的窗口误判为不映射。
- Electron 的 `'--ozone-platform=wayland' is not compatible with Vulkan` 警告是 Chromium GPU 后端探测，不是打包/配置缺陷；窗口仍正常映射。Audacity 4 默认强制 xcb，真实会话经 Xwayland 运行。

验证要先在旧版本上复现问题：新版“通过”本身不是证据。

## 启动与关闭检查

```sh
systemctl --failed
journalctl -b -p 3 --no-pager | tail -50
journalctl -b -1 --no-pager | tail -50
systemd-analyze blame
mayon-doctor      # 只读体检：generation、服务、磁盘、内存、电池、温度、负载与日志错误
```

`mayon-doctor --json` 输出机器可读报告，退出码 `0/1/2` 表示 ok/warn/fail，可用于更新或登录钩子；阈值见 `packages/mayon-tui/crates/doctor/`。

已修的仓库侧问题：`mayon-voice.socket` 的隐式 `Before=sockets.target` 曾在关机时造成 ordering cycle，现由 `DefaultDependencies=false` 只保留 session 顺序；Tumbler 的 D-Bus 文件名与 bus name 不一致会产生 dbus-broker 警告，现由 `nix/pkgs.nix` 重命名；`pwvucontrol` 启动崩溃已移除；`checks.greeter-tech` 曾在求值期 `readFile` 一个生成文件形成 IFD，`nix store gc` 后 `nix flake check` 会永久失败，现改为把生成文件作为构建输入在 builder 内读取。

仍会出现在 journal 里的固件/驱动噪声：ACPI `AE_ALREADY_EXISTS`/`AE_AML_PACKAGE_LIMIT`、`spd5118` 的 PM 读写错误、`hci0` 的 BlueZ 默认配置、NVRM 的 SBIOS/GSP 断言，以及关机时 `iTCO_wdt` 的 `watchdog did not stop`。这些不是仓库配置能修的行为，不能用清空日志代替。`boot.consoleLogLevel = 0` 只把它们从启动控制台移开（`journalctl -b -p 3` 仍可查），BIOS/驱动更新要单独实测。

26.11 新栈带来的上游噪声（已核对，均不影响功能，修在 nixpkgs/上游而不是本仓库）：
- `gvfsd-fuse` 每次开机在 Home Manager `dconfSettings` activation 期间 SIGSEGV 一次（gvfs 1.62 + glib 2.90 的 mount tracker 初始化竞态）；随后 gvfs-daemon 会重新拉起的实例工作正常，`~/.gvfs` 与 `/run/user/1000/gvfs` 都挂载。
- `systemd-logind` 每次扫描启动项会打印 `Version string 'Generation N NixOS ...' is not a valid version, accepting anyway`：systemd 262 开始校验 boot entry 的 version 字段，而 nixpkgs 仍写入 `Generation N ...`。
- `fcitx5` 启动时一条 `config does not conform to schema` 警告来自 librime 1.17 对 Rime-Ice `opencc/emoji.json` 的校验；部署继续成功。
- `nvidia-persistenced.service` 的 `PIDFile=/var/run/...` 被 systemd 262 提示 legacy 路径（nixpkgs 单元，服务本身正常）。
- 冷启动会话时可能出现短暂的 `Atomic commit failed: Device or resource busy`（eDP-1），之后自行消失，显示与输入正常；原因未定位，不作为配置缺陷处理。

## 已知陷阱

桌面相关陷阱（锁屏、主题、服务）见 [desktop.md](desktop.md#排障)。

- **合成器配置**不使用仓库补丁；生成配置由 `umbriel config validate` 在构建期校验。
- **跨频道输入与图形栈**：compositor/GPU 用户态（如第三方合成器输入）的 `nixpkgs` 必须 follows 主机频道。它链接主机 glibc，并在运行时从 `/run/opengl-driver` 加载系统 Mesa/GBM；独立 pin 的旧 glibc 会报 `version GLIBC_2.xx not found` 并让 compositor 以 `Failed to create GBM device` 退出。日志由 greetd 吞掉，需在会话启动脚本里落盘才能看到。
- **独显断电**：用户常主动给 NVIDIA 断电，`nvidia-smi` 报 No devices 属正常。
- **zsh**：交互 shell 是 zsh，`$var` 不按空格拆分；管道状态用 `$pipestatus`（没有 bash 的 `$PIPESTATUS`）；交互 shell 已显式 `setopt interactive_comments`，粘贴带行内 `#` 注释的命令不会再把注释当参数；`pkill -f`/`pgrep -f` 的模式会匹配自己的命令行。多 PID 操作用 bash 脚本。
- **`git worktree remove --force`** 会删掉其中被忽略的 `.work/`，要保留的产物先拷出。
