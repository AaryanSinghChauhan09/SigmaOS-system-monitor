// SPDX-License-Identifier: GPL-3.0-or-later
//! sigmaos_system_monitor — system resource monitor CLI.

use sigmaos_system_monitor::system_monitor::SystemMonitor;
use std::process::ExitCode;
use std::thread::sleep;
use std::time::Duration;

fn usage() -> ! {
    eprintln!("usage: sigmaos_system_monitor <cmd> [args]");
    eprintln!("  snapshot [n]        one-shot system snapshot (top n procs, default 10)");
    eprintln!("  top [n] [sort]      process table sorted by cpu|mem|name (default cpu)");
    eprintln!("  mem                 memory/swap summary");
    eprintln!("  cpu                 per-core + total CPU utilization");
    eprintln!("  net                 per-interface rx/tx rates");
    eprintln!("  disks               mounted disk usage + io rates");
    eprintln!("  kill <pid> [sig]    send signal (default SIGTERM=15)");
    std::process::exit(2);
}

/// Two refreshes ~250ms apart so rate counters produce real deltas.
fn sampled() -> SystemMonitor {
    let mut m = SystemMonitor::new();
    m.refresh();
    sleep(Duration::from_millis(250));
    m.refresh();
    m
}

fn mib(b: u64) -> String {
    format!("{:.1}MiB", b as f64 / 1048576.0)
}

fn gib(b: u64) -> String {
    format!("{:.1}GiB", b as f64 / 1073741824.0)
}

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.is_empty() {
        usage();
    }
    match args[0].as_str() {
        "snapshot" | "top" => {
            let n: usize = args.get(1).and_then(|s| s.parse().ok()).unwrap_or(10);
            let mut m = sampled();
            if args.len() > 2 {
                m.set_sort_by(args[2].clone());
            }
            let procs = m.get_filtered_processes();
            println!(
                "{:<7} {:<6} {:>6} {:>6} {:>10}  COMMAND",
                "PID", "STATE", "CPU%", "MEM%", "RSS"
            );
            for p in procs.iter().take(n) {
                println!(
                    "{:<7} {:<6} {:>6.1} {:>6.1} {:>10}  {}",
                    p.pid,
                    format!("{:?}", p.state),
                    p.cpu_percent,
                    p.memory_percent,
                    mib(p.memory_bytes),
                    p.command
                );
            }
            println!(
                "load {:.2} {:.2} {:.2}  uptime {}s  {} processes",
                m.load_average[0],
                m.load_average[1],
                m.load_average[2],
                m.uptime_seconds,
                m.process_count()
            );
            ExitCode::SUCCESS
        }
        "mem" => {
            let m = sampled();
            let mem = &m.memory;
            println!("total:      {}", gib(mem.total));
            println!("used:       {}", gib(mem.used));
            println!("free:       {}", gib(mem.free));
            println!("available:  {}", gib(mem.available));
            println!("cached:     {}", gib(mem.cached));
            println!("buffers:    {}", gib(mem.buffers));
            println!("swap total: {}", gib(mem.swap_total));
            println!("swap used:  {}", gib(mem.swap_used));
            ExitCode::SUCCESS
        }
        "cpu" => {
            let m = sampled();
            let total = m.get_cpu_usage_percent();
            println!("total cpu: {:.1}%", total);
            for c in &m.cpu_cores {
                println!("  cpu{}: {:.1}%", c.id, c.usage_percent);
            }
            ExitCode::SUCCESS
        }
        "net" => {
            let m = sampled();
            println!("{:<12} {:>12} {:>12}", "IFACE", "RX/s", "TX/s");
            for n in &m.network_interfaces {
                println!(
                    "{:<12} {:>12} {:>12}",
                    n.name,
                    mib(n.bytes_recv_per_sec),
                    mib(n.bytes_sent_per_sec)
                );
            }
            ExitCode::SUCCESS
        }
        "disks" => {
            let m = sampled();
            println!(
                "{:<16} {:<8} {:>10} {:>10} {:>10}  MOUNT",
                "DEVICE", "FS", "TOTAL", "USED", "FREE"
            );
            for d in &m.disks {
                println!(
                    "{:<16} {:<8} {:>10} {:>10} {:>10}  {}",
                    d.device,
                    d.file_system,
                    gib(d.total_bytes),
                    gib(d.used_bytes),
                    gib(d.free_bytes),
                    d.mount_point
                );
            }
            ExitCode::SUCCESS
        }
        "kill" if args.len() >= 2 => {
            let pid: u32 = match args[1].parse() {
                Ok(p) => p,
                Err(_) => {
                    eprintln!("bad pid");
                    return ExitCode::FAILURE;
                }
            };
            let sig: i32 = args.get(2).and_then(|s| s.parse().ok()).unwrap_or(15);
            let mut m = SystemMonitor::new();
            match m.kill_process(pid, sig) {
                Ok(()) => {
                    println!("sent signal {sig} to pid {pid}");
                    ExitCode::SUCCESS
                }
                Err(e) => {
                    eprintln!("kill failed: {e}");
                    ExitCode::FAILURE
                }
            }
        }
        _ => usage(),
    }
}
