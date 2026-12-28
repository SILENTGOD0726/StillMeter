# 参与 StillMeter 开发

请用尽量小的改动解决一个具体问题。涉及采样时写明单位、刷新频率和数据缺失时的行为。界面改动附实机截图，遮盖进程名、设备标识和私人路径。请勿提交本机日志、个人设置或未授权素材。

## 构建 Windows x64 版

本次验证采用 Rust 1.100.1 GNU x64、MinGW-w64 的 `windres.exe` 和 NSIS 3.11。使用 PowerShell 7，在仓库根目录执行。确保 Rust GNU x64 是当前工具链，资源编译器已加入 PATH。MSVC 路径使用 Windows SDK 的 `rc.exe`，本次未验证。

```powershell
$env:RUSTFLAGS = "-C link-self-contained=yes"
cargo test --locked
cargo build --release --locked
.\target\release\StillMeter.exe --temporary
```

`--temporary` 跳过偏好读写，仍可加载本机头像。可用 `--duration=20` 做定时退出测试，或 `--interval-ms=500` 指定本次采样间隔。

## 同步发布与软件内更新

发布时运行 `.\package.ps1 -PrepareRelease`，构建通过后脚本按 Cargo 版本更新 README 唯一的安装包直链。常规本地构建不改主页。GitHub 标签使用 `vX.Y.Z`，附件使用 `StillMeter-X.Y.Z-Setup.exe`，预览版勾选 Pre-release。保留旧版本的附件。上传后核对匿名下载的 SHA-256 与本地文件一致。

软件从 GitHub 最近 20 条公开发行记录中选取版本号最高且安装包匹配的版本，包含预览版。`cargo test github_live -- --ignored --nocapture` 可以检查软件实际识别的版本和直链。自动检查可以在「关于与更新」中关闭。`--temporary` 和 `--duration` 不启动自动检查。

## 测试与打包

3.x 版本的安装目录和用户首选项与 1.x 和 2.x 隔离。先执行 cargo fmt --check 和 cargo test --locked --offline。若改动依赖，在已缓存对应 crate 的环境运行 python qa/notices.py 更新 Windows x64 GNU 的依赖清单和许可文本。重建图标需 Pillow 与 PyMuPDF，源文件与边界见 assets/PROVENANCE.md。程序运行本身不需要 Python。打包后运行 qa/verify-dev.ps1 从便携包校验版本、SHA-256、旧参数拒绝和短时间启动退出。


```powershell
New-Item -ItemType Directory -Force build
rustc -C link-self-contained=yes window-fixture.rs -o build/window-fixture.exe
cargo test --release --locked v3_motion -- --ignored --nocapture
cargo test --locked direct_controls_window -- --ignored --nocapture
cargo test --locked native_scroll -- --ignored --nocapture
cargo test --locked controlled_window -- --ignored
cargo test --locked live_view -- --ignored
# 兼容 NVIDIA 驱动的机器另测
cargo test --locked gpu_readout -- --ignored --nocapture

# 内存清理仅针对测试子进程，保留其他进程的工作集
rustc -C link-self-contained=yes memory-fixture.rs -o build/memory-fixture.exe
cargo test --locked real_working_set_trim -- --ignored --nocapture
cargo test --locked live_tools -- --ignored --nocapture
cargo test --locked live_memory_lists -- --ignored --nocapture
# 仅在 MSI Afterburner 正在发布 CPU 频率时运行
cargo test --locked live_afterburner -- --ignored --nocapture
# 以下仅为遗留协议的普通权限测试，提升权限时严禁运行
cargo test --locked limited_token_reports_privilege_failure -- --ignored --nocapture

# makensis.exe 已在 PATH 时可省略 -MakeNSIS 参数
.\package.ps1 -MakeNSIS 'C:\Program Files (x86)\NSIS\makensis.exe'
.\measure.ps1 -Exe .\dist\3.0.1\StillMeter.exe -Seconds 15
```

打包脚本先运行常规测试，再构建发布版，生成 `dist\<版本号>` 下的 EXE、安装器、便携 ZIP 和 SHA-256 清单。发布前在无已安装副本的标准账户检查两项快捷方式的选中和取消状态。静默测试可用 `/S /NoDesktop /NoStartMenu`。用两个快捷方式各启动一次，检查目标和图标，重启确认偏好恢复。便携版应能单独运行。

`direct_controls_window` 验证鼠标入口、曲线拖动与释放、同一时刻切换指标、返回实时和传感器说明，并检查字母、数字、空格及 F1–F12 的按下和长按不会触发监控命令。`native_scroll` 用独立 HWND 向实际窗口过程发送滚轮、细分滚动、拖动和按键消息。它不代替实体鼠标和触控板验收。`controlled_window` 只操作测试子程序。`live_view` 约需 65 秒，调用应用绘制代码保存真实采样结果。输出在 `build/qa110`，包含本机进程信息，不要公开上传。`measure.ps1` 获取进程 CPU 时间增量并按墙钟时间与逻辑处理器数归一化，内存取自 Windows 性能计数器。

`live_tools` 在 `build/qa122` 保存传感器、逐通道视图和清理记录，使用测试进程重新访问 128 MiB 内存。测试会注册并移除临时托盘图标，不执行全系统清理。使用 Afterburner 时可按 CSV 中的 `mahm_unix_s` 对齐源端轮询时间。MAHM 读取以本机 SDK 的 `Include/MAHMSharedMemory.h` v2 布局为准，无需分发该头文件。

### 核对 CPU 频率与温度

在根目录用一个 PowerShell 窗口运行 `.\verify-cpu.ps1`，再在另一窗口立即运行 `cargo test --locked live_tools -- --ignored --nocapture`。需事先构建测试子程序和测试二进制，并在 Afterburner 启用 CPU 频率和温度，每秒刷新一次。脚本以 .NET 独立读取同一共享区，按源端时间戳比对 CSV 内每个有效通道的单精度数值，结果写入 `build/qa122/cross-check.json`。它验证数据传递，无法校准硬件传感器。

## 验证动画

运行 `v3_motion` 时可设置 `QA_RECORD=1` 记录测试窗口自己的绘制帧，再执行 `python qa/render-motion.py` 生成视频。录制需要额外磁盘空间，编码需要 FFmpeg 与 Pillow。使用没有个人头像的测试目录生成公开截图。帧间隔衡量的是测试窗口绘制时序，不能据此推断显示器实际刷新率。

## 代码地图

| 模块 | 职责 |
| --- | --- |
| `instance.rs`、`workers.rs` | 单实例唤回、后台采样、进程与硬件快照 |
| `http.rs`、`updates.rs` | 更新检查、下载与安装包校验 |
| `monitor.rs` | CPU 时间差、内存、PDH 磁盘、物理网卡、可选 NVML、循环缓冲和 CSV |
| `windows_cpu.rs` | Windows PDH 逻辑处理器与独立热区读数 |
| `motion.rs` | 窗口缓冲、过渡动画和刷新调度 |
| `cpu_channels.rs` | 只读 MAHM v2 通道与快照检查 |
| `tray.rs` | 托盘菜单和内存数字图标 |
| `hardware.rs`、`ram_specs.rs` | 固件注册信息、Windows 拓扑、SetupAPI、专用显存、系统版本和 SMBIOS 内存配置 |
| `system_cleanup.rs` | 旧协议，仅在测试构建中编译。主程序拒绝旧命令行开关 |
| `memory_tools.rs` | 内存状态、工作集回收、自动清理策略和页列表采样 |
| `sensors.rs`、`tools_view.rs` | 本机传感器读取、内存管理页与侧边浮窗 |
| processes.rs | x64 进程快照、实时列表和回看排行、PID 与创建时间复核、请求关闭与重开 |
| frames.rs | 按需读取所选进程的 Windows DXGI 事件、时间间隔统计和会话释放 |
| `main.rs`、`preferences.rs` | 消息循环、定时器、窗口几何和偏好持久化 |
| `view.rs`、`canvas.rs`、`scroll.rs` | 绘制、坐标变换、滚动与命中测试 |
| `identity.rs`、`dialogs.rs`、`sampling.rs` | 引导、提示、确认和采样设置 |
| `capture.rs`、`checks.rs` | 窗口图像导出、真实设备与交互测试 |

进程快照依赖 Windows x64 记录布局。更新系统版本或依赖后，请核对计数和字段偏移。提交代码即表示你有权按本仓库的 MIT 条款贡献该代码。美术不在此授权范围内。

## 本地验证

预览构建运行 `.\package.ps1`。签名构建显式传入 `-RequireSignature -SigningThumbprint <证书指纹>`，使用当前用户证书库与 Windows SDK 的 SignTool。先签主程序，再构建和签安装包。两者均验证时间戳、信任状态和签名证书，最后计算校验值。签名服务和时间戳服务需要联网。勿提交私钥。

`cargo test --locked --offline live_windows_counters -- --ignored --nocapture` 直接验证 WDDM。`cargo test --locked --offline live_download -- --ignored --nocapture` 通过网络读取公开附件并在内存中校验，不安装。AMD、Intel 多机型实测及 CPU 硬件频率和核心温度验收仍须单独完成。

### 验证帧时间与不支持的情况

在允许创建 Windows 实时跟踪的开发机上，依次执行以下命令。测试仅使用本项目的离屏窗口和测试进程。专用渲染程序不会打包给用户。

```powershell
New-Item -ItemType Directory -Force build
rustc -C link-self-contained=yes qa/dxgi-fixture.rs -o build/dxgi-fixture.exe
cargo test --locked --offline windows_dxgi_fixture -- --ignored --nocapture
cargo test --locked --offline windows_no_frame_timeout_and_reconnect -- --ignored --nocapture
```

首项使用 D3D11 软件渲染并定期延迟，核查收到事件、目标退出、最后一组读数和 PID 身份切换。第二项测量没有画面提交的测试进程，验证 15 秒超时后可立即重新连接。两项均不能替代实际游戏、普通账户和多品牌显卡的验收。权限不足时保持原账户权限，检查失败说明、CPU 峰值入口和常规监控。

### 无外部传感器和受限权限

在 Windows x64 仓库根目录执行。以下测试均不需要登录其他账户或更改系统权限。

```powershell
New-Item -ItemType Directory -Force build
cargo test --locked --offline restricted_windows_monitor -- --ignored --nocapture
cargo test --locked --offline windows_only_dashboard -- --ignored --nocapture
cargo test --locked --offline live_windows_counters -- --ignored --nocapture
```

第一项仅启动测试程序自身的受限副本。关闭管理员和性能日志用户组的授权能力，删除非必要特权，核验实际拒绝后同一采样器仍能生成样本、回看排行并在 build 下写入和回读 CSV。仅从父测试启动 limited_child，子测试使用专用退出码确认所有断言均已执行。若本机另有跟踪授权，这一拒绝用例可能不适用。

第二项直接使用 WDDM，要求设备提供 GPU 引擎和至少一项适配器显存计数器。截图输出到 build/v3/windows-gpu.png、windows-sensors.png、windows-sources.png。第三项模拟初始 CPU 查询不可用，提前触发重试，再验证真实 CPU 和 GPU 计数器。三项均在本机执行，其他机型另行验收。

### 显卡与显示器切换

```powershell
cargo test --locked --offline live_display_change -- --ignored --nocapture
cargo test --locked --offline vendor_can_recover -- --ignored --nocapture
. .\qa\private-build.ps1
cargo build --locked --offline --release --example gpu_check
.\target\release\examples\gpu_check.exe
```

第一项模拟显示配置变化，验证旧结果被丢弃、后台采样可以继续。第二项需要可用的 NVIDIA 驱动和 Windows GPU 计数器，模拟驱动接口延迟就绪。独立检测工具的操作和报告范围见 [GPU-CHECK.txt](qa/GPU-CHECK.txt)。请分别在待测核显、独显上运行视频或游戏，确认报告中该卡有匹配样本。未匹配的设备不能判为不支持。

真机复核时将主窗放在 150% 缩放的屏幕 A，侧窗放在 100% 的屏幕 B。从侧窗分别返回主窗、打开内存管理，确认位置和点击区域均回到 A。交换两屏左右位置再测。主窗最小化后断开原屏，恢复时检查四边都在工作区内，关闭按钮和最外侧拖角均可操作。动画开、关各测一次。记录屏幕排列和缩放，区分模拟消息与物理拔插。

### 暂停、缺少读数与历史回看

```powershell
cargo test --locked --offline gpu_history
cargo test --locked --offline missing_gpu_actions
cargo test --locked --offline gpu_empty_views -- --ignored --nocapture
```

最后一项在 build/v3 生成显卡未提供读数、暂停、传感器、来源与关闭后回看的截图。缺失读数与实测 0% 必须能区分，空白图表区域不能触发关闭监控。用打包版再走一遍「暂停 → 关闭显卡监控 → 定位 CPU 峰值 → 切到 GPU → 返回最新 → 重新开启 → 继续」。核对同一时刻的来源和显存，恢复前不应出现旧的实时读数。

### 长间隔与暂停后的首组读数

```powershell
cargo test --locked --offline isolated_point
cargo test --locked --offline pause_discards_pending
cargo test --locked --offline engine_recovery
cargo test --locked --offline isolated_samples_are_visible -- --ignored --nocapture
```

最后一项直接检查 Windows GDI+ 绘制后的像素。暂停前后的两个独立点都应可见，两点之间不应连线。另用打包版将采样间隔设为 60 秒，选择 CPU 和 1 分钟图，重启后在第 2、63、123 秒记录画面，再切至 5 分钟。确认首组速率尽快出现，后续保持原间隔，窗口内只有一个点时不应误报为首次启动。点选峰值、返回实时、暂停后继续，确认首组速率恢复且没有跨暂停连线。
