<p align="center">
<picture>
  <source media="(max-width: 560px)" srcset="docs/images/stillmeter-compact.jpg">
  <img src="docs/images/stillmeter-landscape.jpg" width="100%" alt="StillMeter · Windows 性能监视器。主窗口显示五项资源的实时曲线与最近一分钟的 CPU 负载。">
</picture>
</p>

**StillMeter** 是一款轻量的 Windows 桌面性能监视器。打开就能看到 CPU、内存、磁盘、网络和 GPU 的实时变化。平时把它放在屏幕一角，遇到卡顿就暂停曲线，对照刚才那几秒里各项资源的变化。

<p align="center">
  <a href="https://github.com/SILENTGOD0726/StillMeter/releases/download/v3.0.0-preview.1/StillMeter-3.0.0-Setup.exe"><img src="docs/images/download-win.png" width="340" alt="下载 StillMeter 3.0 预览版 Windows x64 安装包"></a>
  <br>
  <sub>v3.0.0 预览版　·　499 KiB　·　未签名</sub>
</p>

## 卡顿过去了，曲线还在

游戏画面停了一下，等你切回桌面，任务管理器里的数字可能已经恢复正常。只要 StillMeter 当时正在采样，你就能把鼠标移到曲线上，查看那一刻的读数。

![一分钟的实机记录。CPU 当前负载 60.5%，一分钟平均值 35.1%，指针指向此前 80.9% 的峰值。](docs/images/cpu-history.jpg)

这段记录里，CPU 当前占用 **60.5%**，过去一分钟平均只有 **35.1%**。沿着曲线往回看，几秒前它一度达到 **80.9%**。如果只看当前读数，就会错过这次持续很短的波动。

按下空格暂停，曲线就会停在原处。按 <kbd>1</kbd> 到 <kbd>5</kbd> 依次切换处理器、内存、磁盘、网络和显卡，对照同一时刻的变化。主图可以在 **1 分钟、5 分钟和 15 分钟**之间切换，既能看清一次尖峰，也能观察内存是否在缓慢增长。

## 哪个程序在忙，哪个核心最吃力

**查程序**　按 <kbd>P</kbd> 打开程序占用。渲染时看 CPU，工程越开越慢时看内存，遇到磁盘繁忙则分别按读取或写入排序。切换到「窗口程序」，还可以把范围缩小到有窗口的应用。

**看处理器**　按 <kbd>C</kbd> 展开每个逻辑处理器的负载。CPU 总占用有时会掩盖各个核心之间的差异，浅绿色底色会标出当前最忙的一项。

![同一时刻 CPU 总负载为 60.5%，16 个逻辑处理器中 CPU 10 的负载最高，达到 88.4%。](docs/images/logical-cpu.jpg)

同一次采样里，最忙的 **CPU 10** 达到了 **88.4%**，比整机高出 **27.9 个百分点**。如果总占用一直不高，应用却频繁卡顿，就值得看看负载是否集中在少数几个逻辑处理器上。

进程列表约每两秒刷新一次，显示的是当前占用。要定位具体程序，最好在问题仍然出现时打开列表。历史曲线保留的是整机指标，无法从过去的一次尖峰反查进程名。

## 给正在做的事留出屏幕

写代码时，可能只想瞄一眼内存还够不够。等一段视频导出时，可能更关心显卡负载、温度和磁盘写入。StillMeter 提供两种紧凑视图，随时可以切回主窗口。

![同一次采样下的两种窗口。左侧迷你窗显示 CPU、内存和 GPU，右侧浮窗显示五组实时读数与小曲线。](docs/images/desktop-modes.jpg)

- **迷你窗**　按 <kbd>M</kbd> 将读数收成一行。开启 GPU 监控时显示 CPU、内存和 GPU，关闭后第三项改为网络速率。
- **侧边浮窗**　按 <kbd>D</kbd> 把面板停靠在屏幕边缘。在传感器页可以选择显示器、停靠方向、是否置顶，以及要保留的指标组。
- **系统托盘**　按 <kbd>K</kbd> 收起窗口，采样继续。单击托盘图标恢复主窗口，右键可暂停、继续或退出。

<details>
<summary><strong>观看操作演示</strong>　从实时曲线切换到传感器和逻辑处理器</summary>

![StillMeter 在内存、CPU、GPU、传感器和逻辑处理器之间切换的实机演示，已放慢播放。](docs/images/navigation-v3.gif)

切换页面和时间范围时，选中项会随之移动。关闭 Windows 动画效果后，界面直接切换。

</details>

## 读懂温度、功耗和显存

按 <kbd>T</kbd> 打开传感器面板。这里把处理器、内存、显卡、磁盘、网络和内存分页放在同一屏，方便把不同部件的状态放在一起看。

![传感器面板实机截图。显卡负载 99.0%，显存占用 7.10 GiB，温度 71.0 °C，功耗 145.7 W。](docs/images/sensor-panel.png)

例如上图的显卡负载是 **99.0%**，显存用了 **7.10 / 8.0 GiB**。前者表示 GPU 在采样期间有多忙，后者表示已经占用了多少显存。判断调低纹理质量有没有帮助时，可以重点对照显存用量，再观察卡顿是否改善。

| 想了解什么 | 在哪里看 | 如何理解 |
| :--- | :--- | :--- |
| 处理器是否在加速 | CPU 详情里的相对性能 | 以标称性能为 100%，加速时可以更高，不能直接换算成 MHz |
| 物理内存还够不够 | 已用量、可用量及内存分页 | 结合一段时间的变化看，单次分页读数不能确定卡顿原因 |
| 文件传输卡在哪一步 | 磁盘读写、网络收发 | 分开比较下载、解压、复制时的吞吐量 |
| 显卡是否接近满载 | GPU 利用率、显存、温度和功耗 | 默认读取首个兼容 NVIDIA 设备，具体字段由驱动提供 |

基础监控使用 Windows 自带接口，可离线运行，无需安装 Afterburner。按 <kbd>H</kbd> 查看硬件配置，按 <kbd>F1</kbd> 查看读数来源和状态。

<details>
<summary><strong>为什么能看到系统热区，却看不到 CPU 核心温度？</strong></summary>

Windows 报告的热区由设备固件定义，可能对应主板或其他部件。图中的系统热区和显卡温度来自不同传感器，不能据此推断 CPU 核心温度。

预览版读取 CPU 实时频率、核心温度或功耗仍需外部数据源。可以按已有的软件选择接入方式。

- **MSI Afterburner**　在来源端启用需要的 CPU 通道，回到 StillMeter 的传感器页按 <kbd>A</kbd> 接入，再按 <kbd>C</kbd> 查看可用的硬件读数。
- **LibreHardwareMonitor**　在本机启用 Web 服务，再在传感器页打开读取。StillMeter 只访问 `http://127.0.0.1:8085/data.json`。

数据源未提供某一项或读数过期时，对应位置显示短横线。

</details>

<details>
<summary><strong>笔记本使用电池时，怎么避免唤醒独显？</strong></summary>

GPU 读取默认开启，访问 NVIDIA 驱动的 NVML 接口可能唤醒独显。按 <kbd>5</kbd> 进入 GPU 页关闭读取，StillMeter 会记住这个选择。其他监控项目仍可使用。

</details>

## 把两次运行放在一起比较

更换编码器、调整游戏画质，或者关闭一个常驻程序后，可以用相同采样间隔重复一次相同的操作。分别按 <kbd>Ctrl</kbd> + <kbd>S</kbd> 导出 CSV，在表格中比较峰值、持续时间和恢复速度。只需要保留画面时，按 <kbd>F12</kbd> 保存当前窗口。

**采样间隔决定细节，也决定能回看多久。** StillMeter 保留最近 3,600 条记录，填满后逐条覆盖最早的样本。切换主图的显示范围不会清空记录。

| 使用场景 | 采样间隔 | 可连续保留约 |
| :--- | ---: | ---: |
| 观察长时间运行的程序 | 1 秒（默认） | 60 分钟 |
| 对比启动、加载或导出过程 | 250 毫秒 | 15 分钟 |
| 反复定位短时尖峰 | 100 毫秒 | 6 分钟 |

导出包含当前保留的全部样本。曲线遇到采样中断会留出断点，CSV 中缺失的读数留空，测得的零值照常写入。需要做进一步分析时，可以查阅[指标与 CSV 字段说明](docs/release/METRICS.md)。

## 使用与设置

<details>
<summary><strong>如何安装，截图和设置保存在哪里？</strong></summary>

运行下载的 `StillMeter-3.0.0-Setup.exe`，按向导安装到当前 Windows 账户。启动后直接进入监控。若此前已运行 StillMeter 3，请先导出需要保留的记录并退出旧窗口。

| 文件 | 保存位置 |
| :--- | :--- |
| v3 偏好设置 | `%LOCALAPPDATA%\StillMeter-3\settings.ini` |
| 自定义侧栏头像 | `%LOCALAPPDATA%\StillMeter-3\portrait.png` |
| 窗口截图 | `%LOCALAPPDATA%\StillMeter\Screenshots` |
| CSV 记录 | 导出时自行选择 |

默认侧栏使用朱红双角的表盘图标。若想换成自己的头像，将一张正方形 PNG 放在上表对应位置，重启即可。支持边长 16–1,024 像素、大小不超过 1 MiB 的图片。

</details>

<details>
<summary><strong>内存回收之后，为什么占用又上升了？</strong></summary>

按 <kbd>L</kbd> 打开内存管理，可以查看回收前后的可用内存，以及约 5 秒后的复测结果。在程序占用页还可以单独回收一个进程的工作集，或将同名程序加入保护名单。

回收会让部分内存页离开进程的驻留集合。程序再次访问这些页时，占用可能回升，也可能额外读盘或出现短暂停顿。自动回收默认关闭。

</details>

<details>
<summary><strong>快捷键速查</strong></summary>

| 功能 | 按键 |
| :--- | :--- |
| CPU、内存、磁盘、网络、GPU | <kbd>1</kbd> 至 <kbd>5</kbd>，或 <kbd>↑</kbd> <kbd>↓</kbd> |
| 程序占用、硬件信息、内存管理 | <kbd>P</kbd>、<kbd>H</kbd>、<kbd>L</kbd> |
| 传感器、逻辑处理器详情 | <kbd>T</kbd>、<kbd>C</kbd> |
| 迷你窗、侧边浮窗、系统托盘 | <kbd>M</kbd>、<kbd>D</kbd>、<kbd>K</kbd> |
| 暂停或继续 | <kbd>空格</kbd> |
| 保存 CSV、窗口截图 | <kbd>Ctrl</kbd> + <kbd>S</kbd>、<kbd>F12</kbd> |

</details>

---

<p align="center">
  <a href="CONTRIBUTING.md">开发指南</a>　·　<a href="docs/release/THREATS.md">数据与权限</a>　·　<a href="assets/PROVENANCE.md">图标设计</a>　·　<a href="THIRD-PARTY-NOTICES.txt">第三方许可</a>
</p>

## 许可与美术

[MIT](LICENSE) **只覆盖源代码和构建脚本**。庄方宜及《明日方舟：终末地》相关角色、名称和原作美术权利归鹰角网络及相应权利人所有。StillMeter 与官方无隶属关系，未获官方背书。角色重绘、图标、截图、动图和第三方素材均排除在 MIT 授权之外。复用代码时请自行替换美术或另行取得相应授权。

早期版本中的 `kirin.svg` 为本项目独立绘制的非官方同人图，`kirin.png` 和 `kirin.ico` 由其导出。造型参考官方[表情包 #06](https://www.taptap.cn/moment/792591162794836786)和[庄方宜宣传图](https://www.taptap.cn/moment/792142205551643619)。官方原图未收入安装包。
