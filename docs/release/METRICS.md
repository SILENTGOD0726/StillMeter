# 监控指标字典及迁移

默认 1000 ms，可选 100–60000 ms。采样间隔以单调钟计算。配置超过 1.5 秒时，启动、继续采样或重新建立基线后，约 1 秒补采一次，用于计算首组速率，之后沿用原定时器。CSV 中的配置间隔与实际相邻时间差可能不同。历史上限 3600 条，范围 60/300/900 秒。历史均值仅计有效样本的算术平均，峰值取同一范围有效样本最大值，无有效样本则均为空。B 为字节，KiB/MiB/GiB 分别除以 1024 的一、二、三次方。下表中“每帧”指采样，不指绘制。

|字段|单位与定义|来源、频度与失效|
|---|---|---|
|cpu_percent|% = 100 × (Δ内核 + Δ用户 − Δ空闲) / (Δ内核 + Δ用户)|GetSystemTimes，OS 累计计时，每帧差分；无基数、分母为零、回退或长间隔时空|
|total_bytes、used_bytes、memory_percent|B，总物理量、总量减可用量、已用 / 总量 × 100%|GlobalMemoryStatusEx，OS 快照，每帧，总量为零或可用超过总量无效|
|disk_read_Bps、disk_write_Bps|B/s，物理磁盘总计，合计为两向之和|PDH PhysicalDisk(_Total)，每帧，预热、权限、无效状态或负值留空|
|net_recv_Bps、net_send_Bps|B/s，按 LUID 对活动硬件接口做字节差分再除以秒|GetIfTable2Ex，每帧，接口集合变化、回绕、错误或无网卡时无法连续比较，不计 VPN 虚拟流量|
|gpu_percent、gpu_temp_C、vram_used_bytes、vram_total_bytes|利用率 %、核心 °C、显存占用与容量 B|GPU 默认开启，可在详情页关闭。负载取自 NVML 或 Windows 引擎，温度与这两项显存仅取自 NVML。缺项留空|
|gpu_core_mhz、gpu_memory_mhz、gpu_power_W、gpu_fan_target_percent|核心/显存 MHz，功率 mW / 1000 得 W，风扇目标 % 非 RPM|NVML 可选函数，每帧，缺项不推断|
|pagefile_percent、pages_in_per_sec、pages_out_per_sec|页文件占比 %、读入/写出页数每秒|PDH Paging File/Memory，每帧，不等于缺页或 DRAM 吞吐|
|ram_configured_MT_s、插槽、装条、配置电压|MT/s、个、条、mV ÷ 1000 得 V|SMBIOS 静态配置，初始化识别，空字段或混合速率不冒充单一实时值|
|mahm_unix_s、cpuN_mhz、cpuN_C、cpu_power_W|发布秒戳、通道 MHz、°C、CPU W|MAHM v2 只读，核对两帧，源端秒级，同一帧可重复。超过 5 s 或未来超过 2 s 无效。编号不保证物理核映射|
|cpu_max_channel_mhz、cpu_max_channel_C|当次有效通道各自最大值，MHz、°C|MAHM 派生，无有效通道则空|
|cpu_temp_C、cpu_core_V、gpu_core_V、ram_read_Bps、ram_write_Bps|封装 °C、核心 V、内存控制器吞吐 B/s|可选 LHM 回环，成功后约 2 s 再请求。拒绝 VID、热点替代和理论带宽。源缺失留空，真实带宽仍未核验|
|提交量/上限、缓存、待机、修改页|页数 × 系统页大小换算 B，缓存与待机可能重叠|Windows 内存接口与 PDH，工具计时器按需更新，失败独立缺失|
|进程 CPU、工作集、I/O|系统归一化时间占比 %、含共享页的驻留 B、进程读写差值 B/s|进程快照约 2 s，PID 与创建时间共同匹配，I/O 可能包括设备与网络|
|清理日志|触发时刻、范围、PID、成功/保护/跳过数、前后与约 5 s 复测的可用量、工作集、待机与修改页 B、实际秒数、进程缺页增量及结果|按操作记录，缺测留空。缺页含软缺页。不把全机变化归因为回收，不承诺净释放|

CSV 使用 UTF-8 BOM、逗号和 CRLF。旧 30 列及动态通道保持顺序，新增列按表头读取。空字段表示未测得，0 为有效测量。旧日志无时区时不得猜测 UTC。清理日志独立于监控 CSV。

## 2.0.0-dev.1 的新增字段

schema_version 固定为 2。utc_offset_min 是采样时本地时间减 UTC 的分钟数，转换失败留空。sample_interval_ms 记录设定周期，实际间隔还包含调度延迟。gap=1 表示与前帧断开。cpu_status、memory_status、disk_status、network_status、gpu_status 和 mahm_status 分别描述总负载、物理占比、磁盘合计、网络合计、GPU 负载和通道来源。某个总量缺失时，独立可用的分量仍可导出。来源与单位见上表，不逐行重复。

ok 有效，loading 等待基数，disabled 未启用，unsupported 不支持，permission_denied 来源拒绝，stale 过期，disconnected 断开，reset 计数不连续，error 读取失败。主指标快照有效期为采样周期的三倍加 1000 ms。暂停明确显示历史。旧日志按原表头读取，缺少的状态和时区保持未知，不按新规则重算历史。当前只在能识别的错误上区分权限，部分 Windows 错误仍合并到 error。

## 2.0.0-dev.2 的 Windows 计数器

CSV 在 mahm_status 之后追加字段，保留 v2 旧列和顺序。每帧采集，首帧、恢复时的第一帧以及不可用的值留空。动态列取该次导出中出现过的逻辑处理器编号并按数值排序。

- win_cpu_G_N_load_pct 取自 Processor Information 实例 G,N 的 % Processor Time，单位为百分比。
- win_cpu_G_N_performance_pct 取自同一实例的 % Processor Performance。100% 对应标称性能，允许超过 100%。汇总页对可用值求算术平均，不据此换算 MHz。
- win_zone_max_C 为 Thermal Zone Information 各可用热区的最高温度。High Precision Temperature 的原始值除以 10 后减 273.15，结果单位为 °C。热区归属由设备固件决定，不能据此认定 CPU 温度。
- Windows 计数器与可选的 MAHM 和 LHM 独立。原有频率、功耗和 CPU 温度列仍只记录对应的硬件来源。独立 CPU 硬件传感器仍为正式发布条件。

## 3.0.2 预览版新增数据

CSV 在末尾追加 `gpu_source`（nvml、wddm、unavailable 或 off）和每个逻辑处理器的 `win_cpu_G_N_reported_mhz`。Windows 报告频率在某些机器上恒定，只作参考，不能补入实测频率或核心温度字段。
混合显卡、多个 NVML 设备或 NVML 不可用时，优先通过 Windows 选择活动适配器。WDDM 按适配器、物理设备、引擎编号汇总各进程负载，选最繁忙的引擎。缺少计数器时留空。该模式不推算温度、频率和功耗。若最忙引擎属于唯一的 NVIDIA 适配器，物理节点为 0，且型号与唯一的 NVML 设备一致，可改用该设备整组 NVML 读数。若无法打开 Windows 查询但 NVML 可用，显示 NVML 设备读数，不能据此推断其他显卡的活动。Windows 查询已打开却连续两次没有负载时，也允许切到唯一且型号明确的 NVML 设备。Windows 负载为 0% 属于有效读数，不触发这一回退。连续无读数满 30 秒后，先尝试读取原查询，仍无数据时尝试重新建立。

GPU 关闭、仅使用 Windows 引擎、NVML 设备数量不明确或负载无效时，外部传感器的 gpu_core_V 留空。更换显卡或数据源时，图表从新一段开始。

## 历史回看

曲线横坐标使用单调时钟。1、5、15 分钟为显示上限，初始跨度至少 6 秒，随后按保留的记录展开。回看时冻结右端时刻和已记录跨度，较早样本被覆盖时留白。独立采样点单独显示，暂停、缺失读数和换卡处断开。空白区域不吸附到远处的孤立点。点选和拖动会选中采样记录，顶部时刻取该记录的本地时间，精确显示到毫秒。后台继续采集，导出仍包含保留的全部记录。每项指标取同一条记录中的值，硬件驱动与外部传感器可能有各自的刷新周期。

「定位峰值」只考虑时间范围内有效的采样。并列时选最近一次，磁盘按读取与写入之和计算，网络按接收与发送之和计算。断点两侧不插值。历史容量为 3,600 条，所选记录被覆盖后退出回看。时间轴显示的是记录跨度，其中可能存在暂停或休眠造成的空白。

## 3.1.0 新增数据

- GPU 使用 Windows 计数器时，以同一次查询中最繁忙引擎的 LUID 和物理设备编号匹配 GPU Adapter Memory。win_gpu_dedicated_bytes、win_gpu_shared_bytes 分别为 Dedicated Usage 和 Shared Usage，单位为字节。两列互相独立，读不到对应适配器时留空，零按零导出。设备标识仅用于内存中匹配，不写入 CSV。最繁忙引擎可能随采样切换。旧版 vram_used_bytes 和 vram_total_bytes 仍专用于 NVML。
- 逻辑处理器分项读数连续缺失约 30 秒后，在下一次采样尝试重建 Windows 查询。新查询先建立差分基线，CPU 总负载继续使用 GetSystemTimes。

- CSV 末尾新增 lhm_cpu_core_max_C 和 lhm_cpu_core_max_mhz。仅从 LibreHardwareMonitor 明确标记的 CPU 编号核心读数取各自最大值，两项可以来自不同核心。封装温度、热区、距温度上限的差值和标称频率均不补入。某一来源或字段缺失时，对应列留空。
- 历史进程记录限当前 Windows 会话。实时程序面板在暂停或唤醒时丢弃未完成的旧快照。恢复后保留选中项、搜索内容与内存读数，首份快照只建立基线，从第二份起计算 CPU 和读写速率。采样线程在距离上次快照至少 900 ms 时再取一次，慢速采样按用户设置的间隔取得。PID 和创建时刻都相同时才计算 CPU 时间、I/O 字节的差分。CPU 占用按逻辑处理器总数归一化，内存为区间结束时工作集。进程 I/O 包含文件、设备等读写。各保留前五名，第一条、跨断点和未完成的区间不使用实时列表代替。
- 游戏帧时间仅处理所选进程的 DXGI Present 和多平面呈现开始事件，排除测试提交。只统计一个活跃交换链，多窗口时按提交频度选择，不能保证始终选中游戏主画面。切换后重新建立基线。超过 2 秒的间隔断开，最近 5 秒最多保留 4096 个间隔。P99 取排序后第 ceil(0.99 × 样本数) 项，提交帧率为 1000 除以平均间隔毫秒数。曲线横轴按帧排列，不代表屏幕实显时间。读数只留在本次测量中，不并入整机 CSV。
