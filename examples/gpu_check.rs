use serde_json::json;
use std::{
    fs::OpenOptions,
    io::Write,
    time::{Duration, SystemTime, UNIX_EPOCH},
};
#[allow(dead_code)]
#[path = "../adapters.rs"]
mod adapters;
#[allow(dead_code)]
#[path = "../windows_cpu.rs"]
mod windows_cpu;
mod monitor {
    pub const PDH_FMT_NOCAP100: u32 = 0x0000_8000;
}
fn run() -> Result<(), Box<dyn std::error::Error>> {
    let parent = std::env::current_exe()?.parent().unwrap().to_owned();
    let stamp = SystemTime::now().duration_since(UNIX_EPOCH)?.as_secs();
    let name = format!("StillMeter-GPU-{}.json", stamp);
    let mut file = OpenOptions::new()
        .create_new(true)
        .write(true)
        .open(parent.join(&name))?;
    let mut adapters = Vec::new();
    let inventory = adapters::Inventory::read();
    for (model, id) in inventory.models() {
        let vendor = match id {
            0x1002 => "AMD",
            0x8086 => "Intel",
            0x10de => "NVIDIA",
            _ => "Other",
        };
        println!("  [{}] {}", adapters.len(), model);
        adapters.push(json!({"model":model,"vendor":vendor}));
    }
    let mut gpu = windows_cpu::GpuCounters::open();
    let mut samples = Vec::new();
    let mut counts = vec![0u32; adapters.len()];
    let mut memory_counts = vec![0u32; adapters.len()];
    let mut active_counts = vec![0u32; adapters.len()];
    println!("StillMeter 3.1.0  ·  Windows 显卡检测  ·  约 12 秒");
    println!("请保持游戏或视频在目标显卡上运行。本工具不联网，不上传结果。");
    if let Some(g) = gpu.as_mut() {
        for _ in 0..24 {
            std::thread::sleep(Duration::from_millis(500));
            let (load, mem) = g.sample();
            let idx = g.selected.and_then(|key| inventory.index(key));
            if let Some(i) = idx {
                if load.is_finite() {
                    counts[i] += 1;
                    if load > 0. {
                        active_counts[i] += 1;
                    }
                    if mem.dedicated.is_some() || mem.shared.is_some() {
                        memory_counts[i] += 1;
                    }
                }
            }
            samples.push(json!({"adapter":idx,"load_pct":load,"dedicated_bytes":mem.dedicated,"shared_bytes":mem.shared}));
            print!(".");
            let _ = std::io::stdout().flush();
        }
    }
    println!();
    for (i, n) in counts.iter().enumerate() {
        println!(
            "[{i}] 匹配 {n}/24　其中有负载 {} 次、读到显存 {} 次",
            active_counts[i], memory_counts[i]
        );
    }
    if gpu.is_none() {
        println!("Windows 未提供 GPU 引擎计数器。");
    } else if counts.iter().all(|&n| n == 0) {
        println!("本次无法匹配显卡，请启动视频或游戏后再试。");
    } else {
        println!("0 / 24 表示本轮未匹配到该适配器，不能据此判断不支持。");
    }
    serde_json::to_writer_pretty(
        &mut file,
        &json!({"test":"StillMeter 3.1.0 WDDM 2","counters_open":gpu.is_some(),"adapters":adapters,"matched_counts":counts,"nonzero_load_counts":active_counts,"memory_counts":memory_counts,"samples":samples}),
    )?;
    file.flush()?;
    println!("结果已保存在程序旁边的 {name}");
    Ok(())
}
fn main() {
    let result = run();
    if result.is_err() {
        eprintln!("无法保存报告，请解压到可写目录后重试。");
    }
    if !std::env::args().any(|s| s == "--quiet") {
        println!("按回车退出。");
        let _ = std::io::stdin().read_line(&mut String::new());
    }
    if result.is_err() {
        std::process::exit(1);
    }
}
