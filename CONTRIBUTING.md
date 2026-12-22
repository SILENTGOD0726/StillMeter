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

`--temporary` 跳过首启和偏好读写。可用 `--duration=20` 做定时退出测试，或 `--interval-ms=500` 指定本次采样间隔。

## 测试与打包

```powershell
New-Item -ItemType Directory -Force build
rustc -C link-self-contained=yes window-fixture.rs -o build/window-fixture.exe
cargo test --locked native_scroll -- --ignored --nocapture
cargo test --locked controlled_window -- --ignored
cargo test --locked live_view -- --ignored
# 兼容 NVIDIA 驱动的机器另测
cargo test --locked gpu_readout -- --ignored --nocapture

# makensis.exe 已在 PATH 时可省略 -MakeNSIS 参数
.\package.ps1 -MakeNSIS 'C:\Program Files (x86)\NSIS\makensis.exe'
.\measure.ps1 -Exe .\dist\StillMeter.exe -Seconds 15
```

打包脚本先运行常规测试，再构建发布版，生成 `dist` 下的 EXE、安装器、便携 ZIP 和 SHA-256 清单。发布前在无已安装副本的标准账户检查两项快捷方式的选中和取消状态。静默测试可用 `/S /NoDesktop /NoStartMenu`。用两个快捷方式各启动一次，检查目标和图标，重启确认偏好恢复。便携版应能单独运行。

`native_scroll` 用独立 HWND 向实际窗口过程发送滚轮、细分滚动、拖动和按键消息。它不代替实体鼠标和触控板验收。`controlled_window` 只操作测试子程序。`live_view` 约需 65 秒，调用应用绘制代码保存真实采样结果。输出在 `build/qa110`，包含本机进程信息，不要公开上传。`measure.ps1` 获取进程 CPU 时间增量并按墙钟时间与逻辑处理器数归一化，内存取自 Windows 性能计数器。

## 代码地图

| 模块 | 职责 |
| --- | --- |
| `monitor.rs` | CPU 时间差、内存、PDH 磁盘、物理网卡、可选 NVML、循环缓冲和 CSV |
| `hardware.rs` | 固件注册信息、Windows 拓扑、SetupAPI、驱动专用显存和系统版本 |
| `processes.rs` | x64 进程快照、排序、PID 与创建时间复核、请求关闭与重开 |
| `main.rs`、`preferences.rs` | 消息循环、定时器、窗口几何和偏好持久化 |
| `view.rs`、`canvas.rs`、`scroll.rs` | 绘制、坐标变换、滚动与命中测试 |
| `identity.rs`、`dialogs.rs`、`sampling.rs` | 引导、提示、确认和采样设置 |
| `capture.rs`、`checks.rs` | 窗口图像导出、真实设备与交互测试 |

进程快照依赖 Windows x64 记录布局。更新系统版本或依赖后，请核对计数和字段偏移。提交代码即表示你有权按本仓库的 MIT 条款贡献该代码。美术不在此授权范围内。
