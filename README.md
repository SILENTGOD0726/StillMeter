<img align="right" src="assets/needle.png" width="80" alt="StillMeter 指针图标">

# StillMeter

Windows x64 离线性能监视器。查看 CPU、内存、磁盘、网络和 GPU 的变化，按 **P** 找出占用最高的程序，按 **Ctrl + S** 导出这段时间的 CSV。

**主分支提供 v3.0 源码预览。** 预览版尚未签名，也没有发布 v3.0 安装包。需要直接安装时，请使用下方的 v1.1.0 下载入口。

[下载 v1.1.0 安装包](https://github.com/SILENTGOD0726/StillMeter/releases/download/v1.1.0/StillMeter-1.1.0-Setup.exe)　[便携 ZIP](https://github.com/SILENTGOD0726/StillMeter/releases/download/v1.1.0/StillMeter-1.1.0-Windows-x64.zip)　[版本说明与校验值](https://github.com/SILENTGOD0726/StillMeter/releases/tag/v1.1.0)　[构建 v3.0](CONTRIBUTING.md)

![StillMeter 3.0 默认主题，实时负载和各指标的历史曲线](docs/images/overview-v3.png)

截图来自 Windows 实机采样，已隐藏设备型号和采样时刻。

## v3.0 有哪些变化

- 打开即进入监控。切换指标和时间范围时，选中位置会平滑移动。关闭 Windows 动画效果后可直接切换。
- 按 **C** 查看 Windows 提供的逻辑处理器负载与相对性能，无需安装 Afterburner。相对性能允许超过 100%。系统热区单独标注，不用来推断 CPU 核心温度。
- 兼容的 NVIDIA 显卡默认开启监控。读取 GPU 可能唤醒独显，增加功耗。在 GPU 页关闭后会记住选择。
- 默认每秒采样，支持 100 毫秒至 60 秒。暂停、恢复或计数器失效时，曲线保留断点。导出 CSV 会区分零值和缺失值。

![Windows 逻辑处理器视图，底色标出当前负载最高的逻辑处理器](docs/images/processors-v3.png)

## 常用操作

| 想查看什么 | 操作 |
| --- | --- |
| 主图和历史采样值 | 按 **1–5** 切换指标，将指针移到曲线上查看对应时刻 |
| 进程占用和硬件信息 | **P** 打开进程列表，**H** 查看设备 |
| 读数来源或空值原因 | **F1** 查看来源与状态，**T** 打开传感器页 |
| 内存管理 | **L** 查看工作集回收与复测记录。回收后占用可能回涨，也可能增加读盘 |
| 小窗和托盘 | **M** 切换迷你窗，**D** 切换侧栏，**K** 收入托盘 |
| 暂停和导出 | **空格** 暂停或继续，**Ctrl + S** 导出本次记录 |

## 使用边界

独立 CPU 实时频率、核心温度与功耗仍待验证。需要这些指标时，可在传感器页按 **A** 读取本机正在运行的 MSI Afterburner。LibreHardwareMonitor 也可单独开启，只访问本机回环地址。可用字段取决于硬件、驱动及数据源配置。

v3.0 将偏好保存在 `%LOCALAPPDATA%\StillMeter-3`，与早期版本分开。可在此目录放置方形 `portrait.png` 作为本机静态头像，边长 16–1024 像素，最大 1 MiB，重启后生效。默认使用应用图标。分享截图或日志之前，请检查个人头像、进程名和设备信息。

[构建与测试](CONTRIBUTING.md) · [指标与 CSV 字段](docs/release/METRICS.md) · [数据流与权限](docs/release/THREATS.md) · [图标说明](assets/PROVENANCE.md) · [第三方许可](THIRD-PARTY-NOTICES.txt)

## 许可与美术

[MIT](LICENSE) **只覆盖源代码和构建脚本**。庄方宜及《明日方舟：终末地》相关角色、名称和原作美术权利归鹰角网络及相应权利人所有。StillMeter 与官方无隶属关系，未获官方背书。角色重绘、图标、截图、动图和第三方素材均排除在 MIT 授权之外。复用代码时请自行替换美术或另行取得相应授权。

`kirin.svg` 为本项目独立绘制的非官方同人图，`kirin.png` 和 `kirin.ico` 由其导出。造型参考官方[表情包 #06](https://www.taptap.cn/moment/792591162794836786)和[庄方宜宣传图](https://www.taptap.cn/moment/792142205551643619)。官方原图未收入安装包。
