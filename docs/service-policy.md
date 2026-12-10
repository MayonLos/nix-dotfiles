---
summary: 后台服务的启动方式、session 边界和生命周期归属
read_when: 新增或修改 systemd 服务、socket 激活、排查服务未启动
code: [aspects, docs/config-ownership.md]
checks: [unit-contract]
---

# 后台服务策略

本页写声明与生命周期。服务可安装、可激活与实际正常运行须分别核实；历次应用证据见[Den 记录](history/README.md)（原文 `den-execution.md`）、[应用记录](history/README.md)（原文 `system-polish-execution.md`）、[系统界面记录](history/README.md)（原文 `system-experience-execution.md`）与[架构迁移记录](history/README.md)（原文 `architecture-v2-execution.md`）。

## 当前声明与生命周期

| 功能 | 声明和启动方 | 停止、恢复与数据边界 |
|---|---|---|
| 登录与会话 | host 明选 [login-screen](../aspects/desktop/greeter/greeter.nix)。默认 `noctalia` backend 由 greetd 直接启动 Noctalia Greeter 自带的合成器，登录会话从已安装的 `share/wayland-sessions`（只有 Mango）发现，不再使用旧的 `/etc/greetd/environments` 列表；可选 `gtkgreet` backend 用私有 sway 加 `mango-login` 短脚本，设置 `XDG_CURRENT_DESKTOP=mango:wlroots` 后 exec 主机的 Mango 包。锁定 Mango C 实现先导入动态 DISPLAY/WAYLAND/cursor 环境并请求 `mango-session.target`；HM 非空 `autostart_sh = ":"` 是补充同步钩子，不是唯一启动路径。 | Mango 退出由其会话 target 路径结束。冷登录/退出时序仍需实机核验，不依赖 autostart 比 C 路径先运行。当前移除状态见[执行记录](history/README.md)（原文 `hyprland-removal-execution.md`；2026-11-27 再次移除）。 |
| 桌面 shell | [noctalia-shell/services.nix](../aspects/desktop/noctalia-shell/services.nix) 的 `noctalia.service`、`polkit-gnome-authentication-agent-1` 和 [clipboard-bridge.nix](../aspects/desktop/noctalia-shell/clipboard-bridge.nix)：`PartOf`/`After`/`WantedBy` 指向 Mango session target，没有 `&` 后台启动。Noctalia 是唯一通知/OSD/锁屏/剪贴板历史 owner。 | `noctalia.service` `Type=notify`、`Restart=on-failure`、2 秒；polkit 与 bridge 同 target；`desktop-benchmark` 是 `Type=exec` 的一次性采样，不阻塞 HM activation。会话退出时序与锁屏解锁待实机验收。 |
| 输入法 | [Fcitx5/Rime](../aspects/desktop/session-support/input-method.nix) 的官方 HM daemon 绑定已选 Mango target。输入法环境仅共享明确的键，不复制全部 home vars。 | 用户词库、学习数据和应用状态保留。候选框缩放、QQ/微信、实际退出与恢复未验证。 |
| 剪贴板 | [clipboard-bridge.nix](../aspects/desktop/noctalia-shell/clipboard-bridge.nix) 做 Wayland/X11 selection 桥接；剪贴板历史由 Noctalia 提供。 | 桥接只在 `WAYLAND_DISPLAY` 存在时启动（`ExecCondition`），`Restart=on-failure`、2 秒、3 次/60 秒，干净退出不会变成重启循环；载荷临时文件在 `$XDG_RUNTIME_DIR/clipboard-bridge/`，启动时清理上次残留；历史在 `~/.local/state/noctalia`，不删除、不改道。真实图片/文字双向复制待验收。 |
| 顶栏、搜索、通知、OSD | [noctalia.nix](../aspects/desktop/noctalia-shell/noctalia.nix) 配置唯一 shell；`Alt+Space`/`Super+V`/`Super+W` 都走 Noctalia IPC。 | `noctalia.service` 由 Mango target 拉起；没有 mangobar/fuzzel/mako/swayosd。 |
| X11 DPI | [xrdb-merge](../aspects/desktop/session-support/xresources.nix) 随 Mango target 运行 oneshot，有限重试等待 X server。 | 不替代客户端实际缩放检查；无常驻轮询进程。 |
| Portal / keyring / polkit | [交互宿主支持](../aspects/desktop/session-support/default.nix) 共享提供 GTK portal backend、keyring/PAM 和系统 polkit；图形认证 agent 由 `noctalia-shell/services.nix` 在 Mango 会话内启动。 | 这些是宿主共享能力，不是每账号私有的访问控制。每个 bus 名称只能有实际预期 backend；屏幕共享、解锁与单 agent 需实测。 |
| 音频 | [PipeWire/WirePlumber](../aspects/desktop/session-support/host/audio.nix) 是共享宿主支持，保留 ALSA/Pulse 和现有通信兼容规则；26.11 弃用了 `services.pipewire.jack.enable` 的全局 `LD_LIBRARY_PATH` 注入，宿主只用 `pw-jack` wrapper 提供 JACK 客户端兼容，不设置全局库路径；不常驻 echo-cancel 模块（它常开内置麦并把默认输出拉进麦克风的 256 帧图，导致蓝牙 A2DP 持续丢包），回声消除由通话应用自带。WirePlumber 关闭蓝牙耳机自动切到 HFP：麦克风采集（如 pavucontrol 电平条）曾把 A2DP 切成 8/16 kHz 单声道并导致断连，耳机麦需手动选 HFP profile。全局 `sockets.target` wants 关闭，只有选中账号的桌面 targets 请求 PipeWire sockets。 | 支持 socket 按需激活，音频进程继续遵循 user manager 生命周期，不随桌面组件重启。未选账号不会自动得到个人音频启动配置；共享系统能力仍可被显式请求。实际音频设备与休眠恢复待验收。 |
| 网络与设备 | NM/resolved、Clash、Bluetooth、Intel/NVIDIA、power profiles、thermald、upower、earlyoom 等由真实 laptop host 明确选择。Nix daemon 不强制指向 Clash 本地端口；Clash 关闭时保留直接下载能力。 | 不按通用身份或平台隐式启用。休眠不主动关闭业务/VM/容器；无新增周期设备轮询或通用 sleep inhibitor。 |
| 内核与调度 | legion-laptop 选 26.11 stable 默认 LTS `linuxPackages`（当前 6.18.67）；Legion 用户态与内核模块都取同一 stable 0.1.4，不再有跨频道内核版本约束。已用 `rmmod`/`insmod` 热加载验证扇表（0→4500/4800 RPM，max 5600），下次启动自动加载同一模块。NVIDIA stable（620.73.04）由同一 kernelPackages 提供，保留 open / PRIME offload 与 persistence；`hardware.nvidia.dynamicBoost` 启用 `nvidia-powerd`，只在接电且 GPU 有负载时在 CPU/GPU 间调配 package power，功耗与温度效果仍需实机验证。`services.scx-loader` 随 `multi-user.target` 启动，`config.default_sched = "scx_lavd"`（scx 1.1.5）；空参数保留按负载调整的默认 autopilot，不使用跟随电源 profile 的 `--autopower`。 | 调度器由 scx-loader 的 D-Bus/polkit 接口管理，无需桌面会话提供；后续启动和交互稳定性仍需持续观察；证据与回退见[第四轮记录](history/README.md)（原文 `optimization-2026-10-24.md`）。 |
| SSH | [closed-ssh-socket](../aspects/network/remote-access/host.nix) 保留 socket 激活，仅绑定 `127.0.0.1:22` 与 `[::1]:22`，防火墙不放行，未新增授权 key。 | 这是笔记本现有策略，不能作为已可远程登录的服务器配置。真实机器须另行明确网络、key 与恢复入口。 |
| 本地容器 | [local-containers](../aspects/dev/containers/default.nix) 与 container-client 分开。host 复用官方 rootless support，但关闭全局 daemon wants 和全局 socket 环境；所选 HM binding 提供完整 daemon unit 与 shell/environment.d 的 DOCKER_HOST。 | 所选账号使用 `docker.socket` → `docker-proxy.service` → 私有 socket 的 rootless daemon，daemon 不再有登录 wants，保留官方 `Restart=always`/2 秒和限制。默认不 idle stop；容器 restart policy 在 daemon 首次按需启动时恢复，而非登录立即恢复。未新增 linger，最后注销后不能承诺容器继续。安装 CLI 不启 daemon。 |
| Docker prune | 只由 local-containers binding 声明每周、Persistent timer，拉起 oneshot `docker --host unix://%t/docker.sock builder prune -f --filter until=168h`。 | 2026-10-20 起自动清理限于一周未使用的构建缓存，停止容器、镜像与卷不属于该命令清理范围；保留原计时器名称和每周调度。没有手动执行 prune；清理不替代备份。 |
| 本地虚拟机 | [local-virtual-machines](../aspects/dev/virtual-machines/default.nix) 授予所选 binding 的 libvirtd/kvm，host 配置 QEMU KVM、runAsRoot=false、swtpm、SPICE USB。virt-manager 客户端可单选。 | `libvirtd.service` 的开机 wants 明确清空，保留 Unix sockets；不由 multi-user wants 在开机拉起。`libvirt-guests` 保持关闭，不设置或改变 domain autostart。镜像、TPM 和 guest 生命周期属用户数据。 |
| AI / 应用 | [AI workbench](../aspects/dev/ai-agents/default.nix) 和其他应用 feature 安装 CLI/desktop entry；认证与可变设置留给应用。 | 不新增开机 daemon。工具启动后自身的按需子进程不等同 Nix 服务；模型、OAuth 和各工具自身的配置、历史属用户数据。 |
| 维护 | system-maintenance 提供 Nix optimise 和既有 NH 清理调度；真实 repo path 属于当前 host。 | 保留既有 generation 保留规则；不在回退验收前手动 GC 或清理备份、构建产物。 |

## 环境、文件与授权

Mango 和会话服务只消费 [白名单投影](../aspects/desktop/mango-session/session-environment.nix) 的安全静态值；动态 DISPLAY/WAYLAND 由 Mango 导入。AI workbench 只安装 CLI/桌面入口，不向 shell 或 systemd 会话注入编辑器变量。不是所有 `home.sessionVariables` 都进入 user manager，更不将 secret 复制进去。Docker 的动态运行时 socket 值由所选账号 environment.d 提供，首次应用需完整重登录以刷新旧 manager。

[写入归属](config-ownership.md) 规定声明文件、应用 mutable 设置、历史/缓存/模型与 runtime secret 的边界。GTK/Qt 静态文件、Firefox managed block、Kitty/Mango 单 renderer 及逐字段 patch 的实际效果仍需应用后验证。用户组按 binding，host udev/portal/PAM 是共享支持；USB `uaccess` 按活动 seat，并不提供按 Den binding 的 USB 隔离。

## 验收与资源测量

根 checks 验证生产组合的宿主/账号选择、共享支持、移除最后 consumer、客户端不启 daemon、unit wants、组授权、配置 parser 和有限字段工具。构建不启动服务。ARM 只做无头组合求值，未做目标系统构建或运行；没有虚构服务器。

应用后按实际 generation 记录以下项目，未完成者不得标成通过：

1. Mango 冷登录/退出 target 顺序、退出后共享服务清理、unit PartOf/After/WantedBy、manager 安全环境与 D-Bus 单 agent。
2. 已移除组件不遗留 unit、socket 或声明，用户历史保留；会话服务故障恢复与已启动应用存活。
3. GTK/Qt/Firefox 生成文件、Kitty/Mango 单 renderer、壁纸渲染与锁屏解锁；IME、截图、剪贴板与屏幕共享。
4. Docker timer 仅预期用户运行、socket 环境正确、prune 范围；libvirt socket 连接、各 URI 的 domain XML/autostart 只读核对。
5. 音频/蓝牙/USB/外屏、greeter、游戏、休眠/唤醒和低电量 hook（放电跨越 5% 时 suspend）的真实行为。
6. 同负载前后测量 CPU、RSS、IO、进程数、重启间隔及电池，记录 commit/lock/generation、内核、接电/profile、显示器/网络、命令、采样窗口与波动。无同条件基线不归因于重构，不宣称性能或续航改善。

长期不可恢复任务可由用户选择 sleep inhibitor；配置不自动阻止休眠、杀游戏、暂停/关闭 VM 或容器。未来服务器另按[真实实例规划](server-plan.md)确定服务账号、端口、数据保护和部署。

源码依据为当前 `flake.lock` 的 Mango C/HM、Noctalia 5.6.0 上游模块和 stable nixpkgs 的 docker-rootless/libvirtd/pipewire 模块；以锁定源码核实，不沿用旧注释推断启动行为。

执行操作与回滚见[操作说明](operations.md)。

Portal 与 D-Bus：GTK 提供 FileChooser/Settings，移除需要 Mutter 的 GNOME portal；gnome-keyring Secret 与 Mango wlr capture 保留。共享 session-support 合并显式 D-Bus 服务目录并保留标准 XDG 用户目录发现。PipeWire 不再加载无人使用的 X11 bell 模块，常规音频与通知声音保留。蓝牙关闭未使用的实验性 LE Audio profile；经典 A2DP 保留。

内存与 Nix：Legion 保留 earlyoom 的 RAM 5% / swap 10% 阈值，关闭没有监控 cgroup 的 systemd-oomd；保留 zstd / 50% RAM 的 zram 容量，设置 swappiness 100、page-cluster 0。该笔记本的 Nix 并行度改为 2 个构建、每个 8 个 worker，nix-daemon 使用 `idle` CPU 策略与 `idle` I/O 类（`aspects/hardware/legion-laptop/memory.nix`）；ext4 根挂载使用 noatime。维护显式保持 keep-outputs=false，删除上游已提供的重复 root trust/官方 cache key。SSH socket 改为仅 loopback；远程访问仍需明确授权与接线。生成配置和构建不能证明应用后的内存峰值、启动时间或功耗改善。

保留项：Mango 下的 xrdb-merge 服务承担 Xwayland DPI/根光标设置，不能因 Xorg 会话移除而误删。Docker 使用官方 rootless daemon unit，但没有登录 wants，由按需 `docker.socket` 经 `docker-proxy.service` 拉起（见上表“本地容器”）；不能直接用 fd:// 绕过 RootlessKit 的文件描述符边界。NVIDIA persistence 保留原关机崩溃规避；fine-grained PM 保持关闭以沿用 595 开源驱动默认（offload GPU 运行期 suspend，不当作已验证 D3cold），外屏、CUDA、游戏、电源 profile 与网络后端未改。

性能与游戏：rootless Docker 使用 systemd-socket-proxyd 转发至私有 daemon socket，避免 RootlessKit 的 fd:// 边界；weekly builder prune 保留且可触发 daemon。GameMode 首/末客户端钩子保存并恢复 PPD 原 profile，CPU governor 仅由 PPD 管理（锁定 1.8.2 包补充 ignore 开关）；关闭 GPU 调频、split-lock 和 ioprio 改写，按需持有独立 logind idle inhibitor，gamemoded 退出时执行恢复；不阻止手动锁屏/显式休眠，也不重启 scx。Steam 不再全局 preload（该方式会使 steam-runtime lsof 崩溃）；每个游戏设置 `gamemoderun %command%`，helper blacklist 只处理显式包装链；Prism 在实际游戏启动边界包装 game-run。NVIDIA 模块加载与 persistence 关机规避保持。隔离测试不等同应用后冷登录、真实游戏与容器验证，细节见 [Gaming](../aspects/apps/gaming/README.md) 与 [Containers](../aspects/dev/containers/README.md)。


自写 TUI 位于 [mayon-tui](../packages/mayon-tui/README.md)，不新增后台服务。

Docker TUI 使用公开 `%t/docker.sock`，首次请求可能启动 daemon；确认停止时先取消
并等待自身所有 API 请求，再执行 user docker/docker-proxy stop，并暂停刷新直到
用户按 `s`。公开 socket 保留，下次连接仍可按需启动。端口 TUI 默认不探测尚未
启动的标准 Docker endpoint（即使 DOCKER_HOST 指向该端点，也需私有 daemon
socket 已存在）；`--docker-map` 是显式强制查询。隔离真实 rootless daemon 仍受
newuidmap 权限限制，Docker 交互证据来自私有 API fixture，不代表实机已运行。

原生 [mayon-clash.service](../aspects/network/laptop-network/README.md)
没有 wantedBy、timer、socket 激活或自动重启，开机 inactive；
TUI `s` 手动 start，`X` 确认 stop，退出 TUI 不停服务。绑定用户只有此单元的
start/stop/restart 免密码权限；后台执行内核以该用户运行、无 root，capabilities 仅
NET_ADMIN/BIND_SERVICE，并通过 unit 作用域的三项 resolve1 polkit 授权
（`set-dns-servers`/`set-domains`/`set-default-route`）把 TUN 链路设为 resolved 的默认 DNS
路由，resolved 的上游查询默认绑定物理网卡。nftables 后端只信任 `mayon-clash` 接口；
NetworkManager 的 systemd-resolved DNS 模式与 wait-online 关闭由 `laptop-network` 检查断言。
network-online 是排序/请求依赖，不反向启动 Clash。
preflight 在配置缺失或校验失败时拒绝启动，unit 的 `TimeoutStopSec` 高于 preflight 的 15 s TUN 等待。
TUN 接管网络，不设系统代理或 nix-daemon 代理环境；停止后移除 TUN、恢复直连。
订阅后台更新仅在 TUI 打开且内核运行时执行，没有新常驻服务。
运行证据：2026-12-01 的生产日志显示 TUN 在历次启动中实际接管流量（单次 0.8–15.7 GB）、停止用时 90–230 ms 且 `Deactivated successfully`，说明 TUN 建立/清理与 unit 权限在真实主机生效。休眠/唤醒后的 DNS 与路由恢复仍需实机验收；captive portal 没有专用登录器，NetworkManager 只做连通性检测，门户页面用普通浏览器打开，TUN 与系统代理都不注入门户流量。

native ExecStop 先通过自己的私有 controller 关闭运行中 TUN，再由 systemd
结束内核；这规避 mihomo 1.19.24 在 `hub.Parse` 结束前尚未安装 SIGTERM 清理
处理的竞态。该操作不写 settings.toml/config.yaml，不删除其他服务的路由，
也不将 TUN 出现当成完整启动就绪；TUI 继续等待实际 TUN/端口匹配。
