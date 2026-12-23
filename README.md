<h1 align="center"><img src="docs/images/stillmeter-cover.png" width="100%" alt="StillMeter · Windows 本地性能监视器"></h1>

<p align="center">
  <strong>查看实时负载，留住卡顿前后的曲线。</strong><br>
  Windows x64 · Rust + Win32 · 本机采样
</p>

<p align="center">
  <a href="#下载与版本"><strong>下载</strong></a> · <a href="#第一次使用">上手</a> · <a href="#传感器与读数">传感器</a> · <a href="#快捷键">快捷键</a> · <a href="#从源码构建">构建</a>
</p>

## 下载与版本

| 使用方式 | 版本 | 入口 |
| :--- | :--- | :--- |
| 安装使用 | **v1.1.0** | [安装包](https://github.com/SILENTGOD0726/StillMeter/releases/download/v1.1.0/StillMeter-1.1.0-Setup.exe) |
| 解压运行 | **v1.1.0** | [便携 ZIP](https://github.com/SILENTGOD0726/StillMeter/releases/download/v1.1.0/StillMeter-1.1.0-Windows-x64.zip) |
| 源码预览 | **v3.0.0** | [本机编译](#从源码构建) |

[版本说明](https://github.com/SILENTGOD0726/StillMeter/releases/tag/v1.1.0)　·　[下载 SHA-256 校验清单](https://github.com/SILENTGOD0726/StillMeter/releases/download/v1.1.0/SHA256SUMS.txt)

**下文展示主分支的 v3.0 预览版。** 当前构建未签名，尚未发布 v3.0 安装包。独立读取 CPU 实时频率、核心温度与功耗仍是正式发布前的验收项。

![StillMeter 3.0 的处理器主页，左侧展示五项实时读数，右侧显示最近一分钟的负载、平均值和峰值](docs/images/overview-v3.png)

<details>
<summary><strong>观看切页演示</strong>　内存、CPU、GPU、传感器与逻辑处理器详情</summary>

![在一段暂停的 Windows 实机记录上切换指标、查看传感器和逻辑处理器，再返回主图](docs/images/navigation-v3.gif)

演示使用暂停后的实机采样，放慢了切换动作并延长停留时间。配图已隐藏个人头像、设备型号和采样时刻。封面曲线取自主图右侧约 30 秒的记录。

</details>

## 第一次使用

启动后直接进入监控。左侧五条小曲线同步更新，选中一项就能在右侧查看细节。页面切换跟随 Windows 的动画效果设置。

**排查一次短暂卡顿**

1. **先留一段基线。** 默认每秒采样一次。要捕捉较短的波动，可在左下角把间隔调到 250 ms，再复现问题。
2. **看哪一项先变化。** 按 <kbd>1</kbd> 到 <kbd>5</kbd> 切换指标。将鼠标移到主曲线上，读出尖峰发生的时间和数值。
3. **趁问题还在时按 <kbd>P</kbd>。** 进程列表约每两秒刷新一次，可按 CPU、工作集或 I/O 查看占用。它只展示当前情况，无法还原过去某个尖峰对应的进程。
4. **保留现场。** 按空格暂停，再按 <kbd>Ctrl</kbd> + <kbd>S</kbd> 保存监控 CSV。需要界面截图时按 <kbd>F12</kbd>。

只想在工作时偶尔看一眼，可以按 <kbd>M</kbd> 切换迷你窗，或按 <kbd>D</kbd> 贴边显示。按 <kbd>K</kbd> 收到托盘，右键托盘图标可恢复窗口、暂停采样或退出。

## 传感器与读数

**日常监控无需安装 MSI Afterburner。** 按 <kbd>F1</kbd> 查看读数来源与状态，按 <kbd>T</kbd> 查看传感器汇总。下表列出各项数字的含义。

| 指标 | 默认来源 | 读数范围与限制 |
| :--- | :--- | :--- |
| CPU | Windows 系统时间、PDH | 总占用率、各逻辑处理器的负载和相对性能 |
| 内存 | Windows 内存接口、SMBIOS | 已用量、可用量与配置速率。配置速率不代表实时带宽 |
| 磁盘 | PDH 物理磁盘总计 | 每秒读取和写入的字节数。计数器预热期间可能留空 |
| 网络 | Windows 活动硬件接口 | 汇总接收与发送速率，不重复计入 VPN 虚拟接口 |
| GPU | NVIDIA 驱动提供的 NVML | 默认读取首个设备。温度、显存、频率、功率等字段取决于驱动支持 |

### 为什么 CPU 性能会超过 100%

按 <kbd>C</kbd> 打开逻辑处理器视图。**负载**表示处理器有多忙，**相对性能**以标称性能为 100%，加速运行时可以更高。两项读数都不能直接换算成实时 MHz。Windows 报告的**系统热区**可能对应主板或其他部件，因此单独显示。

![逻辑处理器详情，对比各处理器的负载与相对性能，高亮当前最忙的处理器](docs/images/processors-v3.png)

<details>
<summary><strong>如何接入 CPU 硬件读数</strong></summary>

- **MSI Afterburner**　在来源端启用所需的 CPU 监控通道。回到 StillMeter，依次按 <kbd>T</kbd>、<kbd>A</kbd> 打开只读接入。收到有效数据后，可在 <kbd>C</kbd> 页查看硬件频率与温度。通道编号由来源端提供，未必与物理核心一一对应。
- **LibreHardwareMonitor**　在本机启用其 Web 服务，再在传感器页打开读取。StillMeter 只请求 `http://127.0.0.1:8085/data.json`。可用字段取决于硬件、权限及来源端实际提供的数据。

来源断开、数据过期或硬件缺少对应字段时，界面显示短横线，CSV 对应项留空。缩短 StillMeter 的采样间隔不会提高外部数据源的刷新频率。

</details>

<details>
<summary><strong>GPU 没有读数，或笔记本待机功耗上升</strong></summary>

按 <kbd>5</kbd> 检查 GPU 页的读取开关，再按 <kbd>F1</kbd> 看状态。当前 GPU 后端要求兼容的 NVIDIA 驱动和 NVML。驱动缺少某个字段时，其他可用读数仍可显示。风扇百分比表示目标比例，单位与转速 RPM 不同。

GPU 读取默认开启，可能唤醒独显。重视续航时可在 GPU 页关闭，正常运行时会记住选择。

</details>

## 采样与导出

主图的 **1、5、15 分钟**只控制显示范围。内存里最多保留最近 **3,600 条**采样，装满后会覆盖最早的记录。<kbd>Ctrl</kbd> + <kbd>S</kbd> 导出当前仍保留的全部监控样本，包括主图范围以外的记录。

| 采样间隔 | 连续采样可保留约 | 适合 |
| ---: | ---: | :--- |
| 100 ms | 6 分钟 | 复现短时尖峰 |
| 250 ms | 15 分钟 | 对照一次启动或加载过程 |
| 1 秒 · 默认 | 60 分钟 | 日常观察 |

间隔可设为 100–60,000 ms。暂停或数据源失效时，曲线会留出断点。平均值和峰值只计算当前时间范围内的有效样本。

<details>
<summary><strong>读懂 CSV 中的空值、时间和状态列</strong></summary>

监控 CSV 使用带 BOM 的 UTF-8 编码。当前格式为 `schema_version=2`，保留旧列顺序，在后面追加采样信息、状态和 Windows 处理器字段。

| 字段 | 分析时怎么用 |
| :--- | :--- |
| `utc_offset_min`、`sample_interval_ms` | 对齐不同时区的记录，检查采样间隔 |
| `gap` | 识别采样中断，避免跨断点计算连续变化 |
| `cpu_status`、`gpu_status` 等 | 区分有效的 `0` 与没有读数的空字段 |
| `win_cpu_G_N_load_pct`、`win_cpu_G_N_performance_pct` | 按处理器组 G 和组内编号 N 对齐负载与相对性能 |
| `win_zone_max_C` | 查看可用系统热区中的最高温度 |

详细单位、采样来源、过期策略和字段迁移见 [监控指标字典](docs/release/METRICS.md)。

</details>

## 快捷键

| 按键 | 主窗口操作 |
| :--- | :--- |
| <kbd>1</kbd> 至 <kbd>5</kbd> | 依次切换 CPU、内存、磁盘、网络、GPU |
| <kbd>↑</kbd> / <kbd>↓</kbd> | 切换上一个或下一个指标 |
| <kbd>空格</kbd> / <kbd>Ctrl</kbd> + <kbd>S</kbd> | 暂停或继续采样 / 导出 CSV |
| <kbd>P</kbd> / <kbd>H</kbd> | 程序占用 / 硬件信息 |
| <kbd>T</kbd> / <kbd>C</kbd> | 传感器 / CPU 逻辑处理器详情 |
| <kbd>A</kbd> | 在传感器页开关 Afterburner 通道 |
| <kbd>L</kbd> | 内存管理与工作集回收记录 |
| <kbd>M</kbd> / <kbd>D</kbd> / <kbd>K</kbd> | 迷你窗 / 侧边浮窗 / 收到托盘 |
| <kbd>F1</kbd> / <kbd>F12</kbd> | 查看来源与状态 / 保存当前窗口 PNG |

## 设置与隐私

| 本机文件 | 位置 |
| :--- | :--- |
| v3.0 偏好 | `%LOCALAPPDATA%\StillMeter-3\settings.ini` |
| 自定义侧栏头像 | `%LOCALAPPDATA%\StillMeter-3\portrait.png` |
| <kbd>F12</kbd> 截图 | `%LOCALAPPDATA%\StillMeter\Screenshots` |
| 导出的 CSV | 保存对话框中选定的位置 |

默认图标用朱红双角和金色指针组成表盘。要更换侧栏头像，请放入一张正方形 PNG，边长 16–1,024 像素，文件不超过 1 MiB，重启生效。头像只保存在本机，程序图标保持不变。

基础监控可离线运行。分享截图、日志或问题报告前，请检查头像、进程名、设备信息和路径。详见[数据流与权限](docs/release/THREATS.md)。

<details>
<summary><strong>内存回收后，占用为什么又涨了</strong></summary>

工作集回收会让部分内存页离开进程的驻留集合。程序再次访问这些页时，占用可能回升，也可能增加读盘和短暂停顿。按 <kbd>L</kbd> 查看回收后的复测记录。自动回收默认关闭，v3.0 预览版不执行系统级清理。

</details>

## 从源码构建

使用 Windows x64、PowerShell 7、Rust GNU x64 和 MinGW-w64。请确保 `windres.exe` 已加入 `PATH`。只运行程序无需 Python 或 NSIS。

```powershell
git clone https://github.com/SILENTGOD0726/StillMeter.git
Set-Location StillMeter
$env:RUSTFLAGS = "-C link-self-contained=yes"
cargo test --locked
cargo build --release --locked
.\target\release\StillMeter.exe --temporary
```

`--temporary` 跳过偏好读写，仍会加载本机头像。去掉该参数即可正常保存设置。下面的命令以 500 ms 间隔运行 20 秒后自动退出。

```powershell
.\target\release\StillMeter.exe --temporary --interval-ms=500 --duration=20
```

<details>
<summary><strong>验证动效、打包和复查资源占用</strong></summary>

```powershell
cargo test --release --locked v3_motion -- --ignored --nocapture
.\package.ps1 -MakeNSIS "C:\Program Files (x86)\NSIS\makensis.exe"
.\qa\verify-dev.ps1
```

打包命令使用 NSIS，请按实际安装位置调整路径。输出目录 `dist\3.0.0` 包含可执行文件、安装包、便携 ZIP 和 `SHA256SUMS.txt`。验证脚本核对哈希、便携包内容、版本以及启动退出行为。

**本机短测**　Windows x64，v3.0.0 优化构建，GPU 读取开启。每组启动后先等 5 秒，再观察 15 次。CPU 占用按全部逻辑处理器归一化，内存统计进程的专用工作集。

| 采样间隔 | 平均 CPU 占用 | 平均专用工作集 |
| ---: | ---: | ---: |
| 1 秒 | 0.114% | 27.60 MiB |
| 100 ms | 0.199% | 27.95 MiB |

以上是这台电脑上的短时结果。驱动、前台负载、硬件和窗口状态都会影响读数，长期运行时的表现还需要单独测量。

</details>

[贡献与测试指南](CONTRIBUTING.md) · [图标绘制与尺寸](assets/PROVENANCE.md) · [第三方许可](THIRD-PARTY-NOTICES.txt) · [软件物料清单](SBOM.cdx.json)

## 许可与美术

[MIT](LICENSE) **只覆盖源代码和构建脚本**。庄方宜及《明日方舟：终末地》相关角色、名称和原作美术权利归鹰角网络及相应权利人所有。StillMeter 与官方无隶属关系，未获官方背书。角色重绘、图标、截图、动图和第三方素材均排除在 MIT 授权之外。复用代码时请自行替换美术或另行取得相应授权。

早期版本中的 `kirin.svg` 为本项目独立绘制的非官方同人图，`kirin.png` 和 `kirin.ico` 由其导出。造型参考官方[表情包 #06](https://www.taptap.cn/moment/792591162794836786)和[庄方宜宣传图](https://www.taptap.cn/moment/792142205551643619)。官方原图未收入安装包。
