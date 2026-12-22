<img src="mallow.png" width="86" align="right" alt="庄方宜和性能曲线">

# StillMeter

Windows 上的轻量性能监视器。双击一个 EXE，就能看见 CPU、内存、磁盘和网络的实时变化。按 **P** 找出占用高的程序，按 **M** 切换到置顶小窗，按 **Ctrl + S** 保存最近的记录。

**[下载 v1.0 · Windows x64](https://github.com/SILENTGOD0726/StillMeter/releases/download/v1.0.0/StillMeter.exe)**　·　[版本说明与校验值](https://github.com/SILENTGOD0726/StillMeter/releases/tag/v1.0.0)

<img src="overview.png" alt="StillMeter 总览，左侧是五项指标，右侧是最近一分钟的 CPU 曲线" width="850">

## 从一个尖峰查起

1. 在左侧选中指标，切换 1、5 或 15 分钟视图。把鼠标停在曲线上，可以看到对应的时间和读数。平均值和峰值按当前视图中的有效 CPU 样本计算。
2. 打开 **程序占用**，点 CPU、内存、读取或写入列，按从高到低排序。每 2 秒刷新一次。选择「窗口程序」可以过滤大部分后台进程。进程内存是工作集，可能包含共享页。读写包含文件、网络和设备 I/O，不能直接等同于物理磁盘吞吐量。
3. 需要关闭时，核对提示里的进程名和 PID。程序只向一个可见主窗口发送正常关闭请求。对方可能要求保存，也可能缩到托盘。进程退出后可在「关闭记录」里重开，最近 6 条仅保留到本次退出。重开使用原 EXE 路径，不还原命令行参数和文档。没有主窗口的服务不提供关闭按钮。
4. 要看单个进程的网络或 GPU 数据，可从面板右上角进入 Windows 资源监视器或任务管理器。v1.0 的内置排行覆盖 CPU、内存和 I/O。

### 让它留在屏幕一角

<img src="mini.png" width="354" alt="迷你窗显示 CPU、内存和网络速率">

拖动顶栏移动窗口。按 **M** 进入或退出迷你窗，**Esc** 返回总览，**空格** 暂停或继续，**1–5** 切换指标。默认不启用 GPU。开启后，迷你窗第三项切换为显卡使用率。最小化时停止绘制，基础采样继续。

### 调整采样间隔

<img src="sampling.png" width="620" alt="自定义采样设置，示例为 250 毫秒，每秒 4 次">

点击左下角的时间，打开「自定义采样间隔」，输入 **100–60,000 毫秒**的整数，回车应用。也可以选 100、250、500 毫秒或 2 秒。关闭开关即恢复 1 秒。设置仅对本次运行有效。高频采样时，数据仍按指定间隔采集，自动重绘限制在约每秒两次。Windows 调度和硬件计数器的刷新周期会影响实际间隔。

## 日志与离线使用

- 只在内存中循环保留最近 **3,600 条**记录。1 秒间隔约覆盖 60 分钟，100 毫秒约 6 分钟。长时间视图只画已有数据，启动初期或暂停期间会留白。退出前请及时导出。
- 导出 UTF-8 BOM CSV，包含本地时间、CPU 和物理内存百分比、已用和总内存字节、磁盘读写与网络收发字节每秒、GPU 利用率、温度和已用显存。首个差分值、未开启或不可用的指标留空。进程名、路径和关闭记录不写入 CSV。
- 无登录、遥测、更新检查或后台服务。无需安装 Python、Rust 或 WebView。程序没有数字签名。首次运行前可用 `Get-FileHash .\StillMeter.exe` 对照发布页的 SHA-256。
- 面向 Windows 10/11 x64，已在 Windows 11 x64 上测试。可选 GPU 数据从系统目录的 NVIDIA NVML 读取，只支持第一块兼容显卡。开启后会加载驱动组件，可能唤醒独显，内存和功耗都会上升。

## 资源开销

在 Windows 11 x64、16 个逻辑处理器上测得。发布版主窗打开，GPU 和进程面板关闭，预热 5 秒后每档监测约 25 秒。每档取 25 个内存样本，CPU 按进程消耗的 CPU 时间除以墙钟时间和逻辑处理器数计算。

| 采样间隔 | 平均 CPU（整机） | 平均专用工作集 | 平均总工作集 | 平均专用提交量 |
| --- | ---: | ---: | ---: | ---: |
| 1 秒（默认） | 0.095% | 7.81 MiB | 26.05 MiB | 60.99 MiB |
| 100 毫秒 | 0.353% | 8.02 MiB | 26.28 MiB | 60.97 MiB |

专用工作集是该进程独占的驻留物理内存，总工作集还包含共享页。提交量反映系统承诺提供的虚拟内存。测试环境加载了第三方屏幕叠加模块，未从结果中扣除。以上是短时单机实测，不能当作其他设备或长时间运行的上限。

## 开发

由 [SILENTGOD0726](https://github.com/SILENTGOD0726) 维护，使用 Rust 2021、windows-sys、Win32 和 GDI+，借助 OpenAI Codex 开发与测试。界面参考小窗监控工具 [TrafficMonitor](https://github.com/zhongyang219/TrafficMonitor) 的使用场景，代码独立实现。

- `monitor.rs` 负责 [CPU 时间差](https://learn.microsoft.com/windows/win32/api/sysinfoapi/nf-sysinfoapi-getsystemtimes)、物理内存、PDH 磁盘计数器、[活动物理网卡](https://learn.microsoft.com/windows/win32/api/netioapi/nf-netioapi-getiftable2ex)和可选 [NVML](https://docs.nvidia.com/deploy/nvml-api/group__nvmlDeviceQueries.html)。虚拟网卡不参与汇总，避免 VPN 与物理接口重复计数。
- `processes.rs` 仅在打开面板时读取 [系统进程快照](https://learn.microsoft.com/windows/win32/api/winternl/nf-winternl-ntquerysysteminformation)，用 PID 与创建时间识别进程。依赖 x64 系统记录布局，未来系统版本可能需要适配。
- `main.rs` 处理窗口与定时器，`canvas.rs`、`view.rs` 和 `sampling.rs` 负责绘制和交互。选项切换遵循 Windows 动画设置。

在 Windows x64 上安装 Rust stable 和对应的资源编译器。GNU 工具链需有 `windres`，MSVC 工具链需在能找到 Windows SDK `rc.exe` 的开发者命令行中运行。发布包使用 GNU 工具链构建。

```powershell
# GNU 构建使用 Rust 随附的链接组件，避免混用本机旧版 MinGW
$env:RUSTFLAGS = "-C link-self-contained=yes"
cargo test --locked
cargo build --release --locked
.\target\release\StillMeter.exe
```

可选实机测试会在本地产生数据。请勿将个人日志和进程列表上传至公开仓库。

```powershell
New-Item -ItemType Directory -Force build
rustc -C link-self-contained=yes window-fixture.rs -o build/window-fixture.exe
cargo test --locked controlled_window -- --ignored
cargo test --locked live_view -- --ignored
# 仅限支持 NVML 的 NVIDIA 显卡
cargo test --locked gpu_readout -- --ignored
.\measure.ps1 -Exe .\target\release\StillMeter.exe -Seconds 25
```

启动参数 `--interval-ms=250` 设置本次采样间隔，`--duration=60` 让测试实例在 60 秒后退出。定时退出不会自动保存日志。

## 关于图标

图标为参照《明日方舟：终末地》庄方宜形象绘制的非官方同人图，参考了[官方表情包第 6 弹](https://www.taptap.cn/moment/792591162794836786)。角色相关权利归原权利人所有。本项目与游戏官方没有关联。
