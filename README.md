<p align="center">
  <img src="docs/images/stillmeter-cover.png" width="100%" alt="StillMeter · Windows 本地性能监视器">
</p>

**StillMeter** 是一款轻量的 Windows 性能监视器。它在同一个窗口里显示 CPU、内存、磁盘、网络和 GPU 的实时变化，并保留最近一段时间的曲线。即使卡顿只持续了几秒，你也能回看当时的负载，找到值得排查的地方。

<p align="center">
  <a href="https://github.com/SILENTGOD0726/StillMeter/releases/download/v3.0.0-preview.1/StillMeter-3.0.0-Setup.exe"><strong>下载 StillMeter 3.0 预览版（Windows x64 安装包）</strong></a>
</p>

![StillMeter 主窗口，左侧是五项资源的实时读数，右侧是处理器最近一分钟的负载曲线](docs/images/overview-v3.png)

## 回看卡顿发生的那几秒

游戏突然掉帧，切回桌面时，CPU 占用可能已经恢复正常。StillMeter 会保留刚才的采样。把鼠标移到曲线的尖峰上，就能读出当时的数值，再切换到磁盘或 GPU，查看同一时刻其他资源的变化。

主图可切换最近 **1、5 或 15 分钟**。默认每秒采样一次，观察短时波动时，最快可调至 100 毫秒。按下空格可以暂停曲线，方便逐项查看。

## 从整机负载看到具体进程

按 <kbd>P</kbd> 打开程序占用，按 CPU、内存或 I/O 排序，找出此刻最忙的程序。进程列表约每两秒刷新一次，只显示当前占用。

有时 CPU 总占用并不高，其中一个逻辑处理器却已满载。按 <kbd>C</kbd> 展开逻辑处理器视图，就能对比各个处理器的负载和相对性能。底色会标出当前最忙的一项。

![逻辑处理器视图，逐项显示负载和相对性能，并突出显示当前最忙的处理器](docs/images/processors-v3.png)

## 工作时留在屏幕一角

写代码、剪视频或运行游戏时，可以把主窗口缩成迷你窗，也可以让监控面板停靠在屏幕边缘。暂时不需要看曲线时，收到系统托盘即可继续采样。

| 迷你窗 | 侧边浮窗 | 收到托盘 | 恢复窗口 |
| :---: | :---: | :---: | :---: |
| <kbd>M</kbd> | <kbd>D</kbd> | <kbd>K</kbd> | 单击托盘图标 |

<details>
<summary>观看界面演示</summary>

![StillMeter 在内存、CPU、GPU、传感器和逻辑处理器视图之间切换](docs/images/navigation-v3.gif)

</details>

## 对比两次运行的表现

想知道调整画质、换用编码器或关闭后台程序有没有效果，可以分别记录两次相同的操作。按 <kbd>Ctrl</kbd> + <kbd>S</kbd> 导出 CSV，在表格里对照两次运行的峰值和持续时间。只需要分享当前画面时，按 <kbd>F12</kbd> 即可保存 PNG。

StillMeter 最多保留 3,600 条采样。默认间隔下约为一小时，调至 100 毫秒时约为六分钟。CSV 包含当前保留的全部样本。读数缺失时，曲线会断开，导出的单元格也会留空，方便与真实的零值区分。

## 硬件支持

日常监控可离线使用，无需安装 MSI Afterburner。按 <kbd>T</kbd> 打开传感器面板，按 <kbd>F1</kbd> 查看各项数据的来源和状态。

- **CPU 和内存**　通过 Windows 读取处理器负载、相对性能、内存用量及可用容量。相对性能以标称性能为 100%，加速时可以超过 100%。
- **磁盘和网络**　分别显示磁盘读写与网络收发速率，便于判断下载、解压或复制文件时哪项资源最忙。
- **NVIDIA 显卡**　通过驱动自带的 NVML 读取首个兼容设备的利用率、显存、温度和功耗。GPU 监控默认开启，可能唤醒独显，使用电池时可在 GPU 页关闭。

<details>
<summary>如何查看 CPU 实时频率和温度？</summary>

Windows 提供的系统热区可能对应主板或其他部件，StillMeter 会将它与 CPU 核心温度分开显示。当前预览版仍需外部传感器来源才能显示 CPU 的实际频率、温度或功耗。

在 MSI Afterburner 中启用需要的 CPU 监控通道，然后在 StillMeter 的传感器页按 <kbd>A</kbd> 接入。也可以开启 LibreHardwareMonitor 的本机 Web 服务，在传感器页启用读取。程序只访问 `http://127.0.0.1:8085/data.json`。具体可用的指标取决于硬件和数据源。

</details>

<details>
<summary>安装、设置与本地文件</summary>

下载后运行 `StillMeter-3.0.0-Setup.exe`，按提示安装到当前 Windows 账户。预览版尚未进行数字签名。启动后直接进入实时监控。

| 文件 | 保存位置 |
| :--- | :--- |
| 偏好设置 | `%LOCALAPPDATA%\StillMeter-3\settings.ini` |
| 自定义侧栏头像 | `%LOCALAPPDATA%\StillMeter-3\portrait.png` |
| 窗口截图 | `%LOCALAPPDATA%\StillMeter\Screenshots` |
| 监控记录 | 导出时自行选择 |

自定义头像支持边长 16–1,024 像素、大小不超过 1 MiB 的正方形 PNG，重启后生效。

</details>

<details>
<summary>更多快捷键</summary>

| 按键 | 功能 |
| :--- | :--- |
| <kbd>1</kbd> 至 <kbd>5</kbd> | 依次切换 CPU、内存、磁盘、网络、GPU |
| <kbd>↑</kbd> / <kbd>↓</kbd> | 切换上一个或下一个指标 |
| <kbd>H</kbd> | 查看硬件信息 |
| <kbd>L</kbd> | 打开内存管理，查看工作集回收和复测记录 |

工作集回收后，程序再次访问内存时占用可能回升，也可能产生额外读盘。自动回收默认关闭。

</details>

---

[开发指南](CONTRIBUTING.md) · [指标与 CSV 字段](docs/release/METRICS.md) · [数据与权限](docs/release/THREATS.md) · [第三方许可](THIRD-PARTY-NOTICES.txt)

## 许可与美术

[MIT](LICENSE) **只覆盖源代码和构建脚本**。庄方宜及《明日方舟：终末地》相关角色、名称和原作美术权利归鹰角网络及相应权利人所有。StillMeter 与官方无隶属关系，未获官方背书。角色重绘、图标、截图、动图和第三方素材均排除在 MIT 授权之外。复用代码时请自行替换美术或另行取得相应授权。

早期版本中的 `kirin.svg` 为本项目独立绘制的非官方同人图，`kirin.png` 和 `kirin.ico` 由其导出。造型参考官方[表情包 #06](https://www.taptap.cn/moment/792591162794836786)和[庄方宜宣传图](https://www.taptap.cn/moment/792142205551643619)。官方原图未收入安装包。
