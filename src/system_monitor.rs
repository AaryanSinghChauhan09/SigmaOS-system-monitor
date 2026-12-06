// SPDX-License-Identifier: GPL-3.0-or-later
// SigmaOS - System Monitor
// Linux /proc-based system resource monitoring.

extern crate alloc;
use alloc::string::{String, ToString};
use alloc::vec::Vec;
use std::collections::HashMap;
use std::fs;
use std::time::Instant;

/// Process state
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ProcessState {
    Running,
    Sleeping,
    Waiting,
    Stopped,
    Zombie,
}

/// Process
#[derive(Debug, Clone)]
pub struct Process {
    pub pid: u32,
    pub name: String,
    pub state: ProcessState,
    pub cpu_percent: f32,
    pub memory_percent: f32,
    pub memory_bytes: u64,
    pub user: String,
    pub priority: i32,
    pub threads: u32,
    pub command: String,
}

/// CPU core info
#[derive(Debug, Clone)]
pub struct CPUCore {
    pub id: u32,
    pub usage_percent: f32,
    pub frequency_mhz: u32,
    pub temperature: Option<f32>,
}

/// Memory info
#[derive(Debug, Clone)]
pub struct MemoryInfo {
    pub total: u64,
    pub used: u64,
    pub free: u64,
    pub available: u64,
    pub cached: u64,
    pub buffers: u64,
    pub swap_total: u64,
    pub swap_used: u64,
}

/// Disk info
#[derive(Debug, Clone)]
pub struct DiskInfo {
    pub device: String,
    pub mount_point: String,
    pub file_system: String,
    pub total_bytes: u64,
    pub used_bytes: u64,
    pub free_bytes: u64,
    pub read_bytes_per_sec: u64,
    pub write_bytes_per_sec: u64,
}

/// Network interface
#[derive(Debug, Clone)]
pub struct NetworkInterface {
    pub name: String,
    pub bytes_sent: u64,
    pub bytes_recv: u64,
    pub packets_sent: u64,
    pub packets_recv: u64,
    pub bytes_sent_per_sec: u64,
    pub bytes_recv_per_sec: u64,
}

/// System monitor
pub struct SystemMonitor {
    pub processes: Vec<Process>,
    pub cpu_cores: Vec<CPUCore>,
    pub memory: MemoryInfo,
    pub disks: Vec<DiskInfo>,
    pub network_interfaces: Vec<NetworkInterface>,
    pub uptime_seconds: u64,
    pub load_average: [f32; 3],
    sort_by: String,
    sort_descending: bool,
    filter: String,
    // Rate-calculation state: previous cumulative samples with timestamps.
    cpu_prev: HashMap<u32, (u64, u64, Instant)>,
    proc_prev: HashMap<u32, (u64, Instant)>,
    net_prev: HashMap<String, (u64, u64, Instant)>,
    mem_total_kb: u64,
}

impl SystemMonitor {
    pub fn new() -> Self {
        Self {
            processes: Vec::new(),
            cpu_cores: Vec::new(),
            memory: MemoryInfo {
                total: 0,
                used: 0,
                free: 0,
                available: 0,
                cached: 0,
                buffers: 0,
                swap_total: 0,
                swap_used: 0,
            },
            disks: Vec::new(),
            network_interfaces: Vec::new(),
            uptime_seconds: 0,
            load_average: [0.0, 0.0, 0.0],
            sort_by: "cpu".to_string(),
            sort_descending: true,
            filter: String::new(),
            cpu_prev: HashMap::new(),
            proc_prev: HashMap::new(),
            net_prev: HashMap::new(),
            mem_total_kb: 0,
        }
    }

    /// Refresh all data
    pub fn refresh(&mut self) {
        self.refresh_memory();
        self.refresh_cpu();
        self.refresh_processes();
        self.refresh_disks();
        self.refresh_network();
        self.refresh_uptime();
        self.refresh_load_average();
    }

    /// Refresh processes from /proc
    fn refresh_processes(&mut self) {
        let mut seen = Vec::new();
        let mut procs = Vec::new();
        let passwd = load_passwd();
        let now = Instant::now();
        if let Ok(entries) = fs::read_dir("/proc") {
            for entry in entries.flatten() {
                let name = entry.file_name();
                let Some(name) = name.to_str() else { continue };
                let Ok(pid) = name.parse::<u32>() else {
                    continue;
                };
                let Some((proc, jiffies)) = read_process(pid, &passwd, self.mem_total_kb) else {
                    continue;
                };
                // Per-process CPU%: jiffies delta over wall delta, in units of
                // one CPU (matches htop convention; may exceed 100 on MT).
                let cpu_percent = match self.proc_prev.get(&pid) {
                    Some(&(prev_j, prev_at)) => {
                        let dj = jiffies.saturating_sub(prev_j) as f64;
                        let dt = now.duration_since(prev_at).as_secs_f64();
                        if dt > 0.0 {
                            (dj / (CLK_TCK as f64 * dt) * 100.0) as f32
                        } else {
                            0.0
                        }
                    }
                    None => 0.0,
                };
                let mut proc = proc;
                proc.cpu_percent = cpu_percent;
                procs.push(proc);
                seen.push(pid);
                self.proc_prev.insert(pid, (jiffies, now));
            }
        }
        self.proc_prev.retain(|pid, _| seen.contains(pid));
        self.processes = procs;
        self.sort_processes();
    }

    /// Refresh per-core CPU usage from /proc/stat (delta-based)
    fn refresh_cpu(&mut self) {
        let Ok(stat) = fs::read_to_string("/proc/stat") else {
            return;
        };
        let now = Instant::now();
        let mut cores = Vec::new();
        for line in stat.lines() {
            let mut it = line.split_whitespace();
            let Some(tag) = it.next() else { continue };
            let Some(id) = tag.strip_prefix("cpu") else {
                continue;
            };
            if id.is_empty() || !id.bytes().all(|b| b.is_ascii_digit()) {
                continue; // aggregate "cpu" line
            }
            let vals: Vec<u64> = it.filter_map(|v| v.parse().ok()).collect();
            if vals.len() < 4 {
                continue;
            }
            let idle = vals[3] + vals.get(4).copied().unwrap_or(0);
            let total: u64 = vals.iter().sum();
            let cid = id.parse::<u32>().unwrap_or(0);
            let usage = match self.cpu_prev.get(&cid) {
                Some(&(p_idle, p_total, _)) => {
                    let di = idle.saturating_sub(p_idle);
                    let dt = total.saturating_sub(p_total);
                    if dt > 0 {
                        ((1.0 - di as f64 / dt as f64) * 100.0) as f32
                    } else {
                        0.0
                    }
                }
                None => 0.0,
            };
            self.cpu_prev.insert(cid, (idle, total, now));
            cores.push(CPUCore {
                id: cid,
                usage_percent: usage.clamp(0.0, 100.0),
                frequency_mhz: read_cpu_freq_mhz(cid),
                temperature: read_cpu_temp_c(cid),
            });
        }
        self.cpu_cores = cores;
    }

    /// Refresh memory from /proc/meminfo
    fn refresh_memory(&mut self) {
        let Ok(text) = fs::read_to_string("/proc/meminfo") else {
            return;
        };
        let mut kv = HashMap::new();
        for line in text.lines() {
            let mut it = line.split_whitespace();
            let (Some(k), Some(v)) = (it.next(), it.next()) else {
                continue;
            };
            if let Ok(n) = v.parse::<u64>() {
                kv.insert(k.trim_end_matches(':'), n);
            }
        }
        let kb = |k: &str| kv.get(k).copied().unwrap_or(0) * 1024;
        let total = kb("MemTotal");
        self.mem_total_kb = total / 1024;
        let available = kb("MemAvailable");
        let free = kb("MemFree");
        self.memory = MemoryInfo {
            total,
            used: total.saturating_sub(available),
            free,
            available,
            cached: kb("Cached") + kb("SReclaimable"),
            buffers: kb("Buffers"),
            swap_total: kb("SwapTotal"),
            swap_used: kb("SwapTotal").saturating_sub(kb("SwapFree")),
        };
    }

    /// Refresh mounted filesystems via `df` (no unsafe FFI needed)
    fn refresh_disks(&mut self) {
        const SKIP_FS: &[&str] = &[
            "tmpfs",
            "devtmpfs",
            "proc",
            "sysfs",
            "devpts",
            "cgroup",
            "cgroup2",
            "securityfs",
            "debugfs",
            "tracefs",
            "configfs",
            "fusectl",
            "mqueue",
            "hugetlbfs",
            "autofs",
            "bpf",
            "pstore",
            "efivarfs",
            "nsfs",
            "ramfs",
            "squashfs",
            "overlay",
            "binfmt_misc",
            "selinuxfs",
            "smackfs",
            "fuse.gvfsd-fuse",
            "fuse.portal",
        ];
        let Ok(out) = std::process::Command::new("df")
            .args(["-B1", "-P", "-T"])
            .output()
        else {
            return;
        };
        if !out.status.success() {
            return;
        }
        let text = String::from_utf8_lossy(&out.stdout);
        let mut disks = Vec::new();
        for line in text.lines().skip(1) {
            // df -T columns: Filesystem Type 1B-blocks Used Available Use% Mounted-on
            let f: Vec<&str> = line.split_whitespace().collect();
            if f.len() < 7 || SKIP_FS.contains(&f[1]) {
                continue;
            }
            let (Ok(total), Ok(used), Ok(avail)) = (
                f[2].parse::<u64>(),
                f[3].parse::<u64>(),
                f[4].parse::<u64>(),
            ) else {
                continue;
            };
            disks.push(DiskInfo {
                device: f[0].to_string(),
                mount_point: f[6..].join(" "),
                file_system: f[1].to_string(),
                total_bytes: total,
                used_bytes: used,
                free_bytes: avail,
                read_bytes_per_sec: 0,
                write_bytes_per_sec: 0,
            });
        }
        self.disks = disks;
    }

    /// Refresh network counters from /proc/net/dev (per-second rates)
    fn refresh_network(&mut self) {
        let Ok(text) = fs::read_to_string("/proc/net/dev") else {
            return;
        };
        let now = Instant::now();
        let mut ifaces = Vec::new();
        for line in text.lines().skip(2) {
            let Some((name, rest)) = line.split_once(':') else {
                continue;
            };
            let name = name.trim();
            if name == "lo" {
                continue;
            }
            let nums: Vec<u64> = rest
                .split_whitespace()
                .filter_map(|v| v.parse().ok())
                .collect();
            if nums.len() < 9 {
                continue;
            }
            let recv = nums[0];
            let sent = nums[8];
            let (rs, ss) = match self.net_prev.get(name) {
                Some(&(pr, ps, pat)) => {
                    let dt = now.duration_since(pat).as_secs_f64();
                    if dt > 0.0 {
                        (
                            recv.saturating_sub(pr) as f64 / dt,
                            sent.saturating_sub(ps) as f64 / dt,
                        )
                    } else {
                        (0.0, 0.0)
                    }
                }
                None => (0.0, 0.0),
            };
            ifaces.push(NetworkInterface {
                name: name.to_string(),
                bytes_sent: sent,
                bytes_recv: recv,
                packets_sent: nums[9],
                packets_recv: nums[1],
                bytes_sent_per_sec: rs as u64,
                bytes_recv_per_sec: ss as u64,
            });
            self.net_prev.insert(name.to_string(), (recv, sent, now));
        }
        self.net_prev
            .retain(|k, _| ifaces.iter().any(|i| i.name == *k));
        self.network_interfaces = ifaces;
    }

    /// Refresh uptime from /proc/uptime
    fn refresh_uptime(&mut self) {
        if let Ok(text) = fs::read_to_string("/proc/uptime") {
            if let Some(secs) = text
                .split_whitespace()
                .next()
                .and_then(|s| s.parse::<f64>().ok())
            {
                self.uptime_seconds = secs as u64;
            }
        }
    }

    /// Refresh load average from /proc/loadavg
    fn refresh_load_average(&mut self) {
        if let Ok(text) = fs::read_to_string("/proc/loadavg") {
            let vals: Vec<f32> = text
                .split_whitespace()
                .take(3)
                .filter_map(|v| v.parse().ok())
                .collect();
            if vals.len() == 3 {
                self.load_average = [vals[0], vals[1], vals[2]];
            }
        }
    }

    /// Kill process by sending a signal (default SIGTERM when signal == 0)
    pub fn kill_process(&mut self, pid: u32, signal: i32) -> Result<(), &'static str> {
        if self.get_process(pid).is_none() {
            return Err("Process not found");
        }
        let sig = if signal == 0 { 15 } else { signal };
        let out = std::process::Command::new("kill")
            .arg(format!("-{sig}"))
            .arg(pid.to_string())
            .output()
            .map_err(|_| "failed to invoke kill")?;
        if out.status.success() {
            Ok(())
        } else {
            Err("kill command failed (permission denied or invalid signal)")
        }
    }

    /// Set sort by
    pub fn set_sort_by(&mut self, field: String) {
        self.sort_by = field;
        self.sort_processes();
    }

    /// Toggle sort direction
    pub fn toggle_sort_direction(&mut self) {
        self.sort_descending = !self.sort_descending;
        self.sort_processes();
    }

    /// Sort processes
    fn sort_processes(&mut self) {
        match self.sort_by.as_str() {
            "pid" => {
                self.processes.sort_by(|a, b| {
                    if self.sort_descending {
                        b.pid.cmp(&a.pid)
                    } else {
                        a.pid.cmp(&b.pid)
                    }
                });
            }
            "name" => {
                self.processes.sort_by(|a, b| {
                    if self.sort_descending {
                        b.name.cmp(&a.name)
                    } else {
                        a.name.cmp(&b.name)
                    }
                });
            }
            "cpu" => {
                self.processes.sort_by(|a, b| {
                    if self.sort_descending {
                        b.cpu_percent
                            .partial_cmp(&a.cpu_percent)
                            .unwrap_or(core::cmp::Ordering::Equal)
                    } else {
                        a.cpu_percent
                            .partial_cmp(&b.cpu_percent)
                            .unwrap_or(core::cmp::Ordering::Equal)
                    }
                });
            }
            "memory" => {
                self.processes.sort_by(|a, b| {
                    if self.sort_descending {
                        b.memory_percent
                            .partial_cmp(&a.memory_percent)
                            .unwrap_or(core::cmp::Ordering::Equal)
                    } else {
                        a.memory_percent
                            .partial_cmp(&b.memory_percent)
                            .unwrap_or(core::cmp::Ordering::Equal)
                    }
                });
            }
            "user" => {
                self.processes.sort_by(|a, b| {
                    if self.sort_descending {
                        b.user.cmp(&a.user)
                    } else {
                        a.user.cmp(&b.user)
                    }
                });
            }
            _ => {}
        }
    }

    /// Set filter
    pub fn set_filter(&mut self, filter: String) {
        self.filter = filter;
    }

    /// Get filtered processes
    pub fn get_filtered_processes(&self) -> Vec<&Process> {
        if self.filter.is_empty() {
            self.processes.iter().collect()
        } else {
            self.processes
                .iter()
                .filter(|p| {
                    p.name.to_lowercase().contains(&self.filter.to_lowercase())
                        || p.command
                            .to_lowercase()
                            .contains(&self.filter.to_lowercase())
                })
                .collect()
        }
    }

    /// Get CPU usage percent
    pub fn get_cpu_usage_percent(&self) -> f32 {
        if self.cpu_cores.is_empty() {
            0.0
        } else {
            self.cpu_cores.iter().map(|c| c.usage_percent).sum::<f32>()
                / self.cpu_cores.len() as f32
        }
    }

    /// Get memory usage percent
    pub fn get_memory_usage_percent(&self) -> f32 {
        if self.memory.total == 0 {
            0.0
        } else {
            (self.memory.used as f32 / self.memory.total as f32) * 100.0
        }
    }

    /// Get swap usage percent
    pub fn get_swap_usage_percent(&self) -> f32 {
        if self.memory.swap_total == 0 {
            0.0
        } else {
            (self.memory.swap_used as f32 / self.memory.swap_total as f32) * 100.0
        }
    }

    /// Get total network bytes sent
    pub fn get_total_bytes_sent(&self) -> u64 {
        self.network_interfaces.iter().map(|n| n.bytes_sent).sum()
    }

    /// Get total network bytes received
    pub fn get_total_bytes_recv(&self) -> u64 {
        self.network_interfaces.iter().map(|n| n.bytes_recv).sum()
    }

    /// Get process by PID
    pub fn get_process(&self, pid: u32) -> Option<&Process> {
        self.processes.iter().find(|p| p.pid == pid)
    }

    /// Get process count
    pub fn process_count(&self) -> usize {
        self.processes.len()
    }

    /// Get thread count
    pub fn thread_count(&self) -> u32 {
        self.processes.iter().map(|p| p.threads).sum()
    }
}

impl Default for SystemMonitor {
    fn default() -> Self {
        Self::new()
    }
}

/// USER_HZ on Linux is 100 on every supported architecture.
const CLK_TCK: u64 = 100;

fn load_passwd() -> HashMap<u32, String> {
    let mut map = HashMap::new();
    if let Ok(text) = fs::read_to_string("/etc/passwd") {
        for line in text.lines() {
            let f: Vec<&str> = line.split(':').collect();
            if f.len() >= 3 {
                if let Ok(uid) = f[2].parse::<u32>() {
                    map.insert(uid, f[0].to_string());
                }
            }
        }
    }
    map
}

fn read_process(
    pid: u32,
    passwd: &HashMap<u32, String>,
    mem_total_kb: u64,
) -> Option<(Process, u64)> {
    let base = format!("/proc/{pid}");
    let stat = fs::read_to_string(format!("{base}/stat")).ok()?;
    // comm may contain spaces/parens; fields resume after the last ')'.
    let close = stat.rfind(')')?;
    let fields: Vec<&str> = stat[close + 1..].split_whitespace().collect();
    // fields[0]=state(3) ... utime=11 stime=12 priority=15 nice=16 threads=17 starttime=19
    if fields.len() < 18 {
        return None;
    }
    let comm = stat
        .find('(')
        .map(|l| &stat[l + 1..close])
        .unwrap_or("")
        .to_string();
    let state_ch = fields[0].chars().next()?;
    let state = match state_ch {
        'R' => ProcessState::Running,
        'S' | 'I' => ProcessState::Sleeping,
        'D' => ProcessState::Waiting,
        'T' => ProcessState::Stopped,
        'Z' => ProcessState::Zombie,
        _ => ProcessState::Sleeping,
    };
    let jiffies = fields[11].parse::<u64>().ok()? + fields[12].parse::<u64>().ok()?;
    let priority = fields[15].parse::<i32>().unwrap_or(0);
    let threads = fields[17].parse::<u32>().unwrap_or(1);

    let status = fs::read_to_string(format!("{base}/status")).unwrap_or_default();
    let mut uid = 0u32;
    let mut rss_kb = 0u64;
    for line in status.lines() {
        if let Some(rest) = line.strip_prefix("Uid:") {
            uid = rest
                .split_whitespace()
                .next()
                .and_then(|v| v.parse().ok())
                .unwrap_or(0);
        } else if let Some(rest) = line.strip_prefix("VmRSS:") {
            rss_kb = rest
                .split_whitespace()
                .next()
                .and_then(|v| v.parse().ok())
                .unwrap_or(0);
        }
    }
    let memory_bytes = rss_kb * 1024;
    let memory_percent = if mem_total_kb > 0 {
        (memory_bytes as f64 / (mem_total_kb * 1024) as f64 * 100.0) as f32
    } else {
        0.0
    };
    let cmdline = fs::read(format!("{base}/cmdline")).unwrap_or_default();
    let command = String::from_utf8_lossy(&cmdline)
        .replace('\0', " ")
        .trim()
        .to_string();
    Some((
        Process {
            pid,
            name: if comm.is_empty() {
                command.lines().next().unwrap_or("").to_string()
            } else {
                comm
            },
            state,
            cpu_percent: 0.0,
            memory_percent,
            memory_bytes,
            user: passwd.get(&uid).cloned().unwrap_or_else(|| uid.to_string()),
            priority,
            threads,
            command,
        },
        jiffies,
    ))
}

fn read_cpu_freq_mhz(core_id: u32) -> u32 {
    let paths = [
        format!("/sys/devices/system/cpu/cpu{core_id}/cpufreq/scaling_cur_freq"),
        format!("/sys/devices/system/cpu/cpu{core_id}/cpufreq/cpuinfo_cur_freq"),
    ];
    for p in paths {
        if let Ok(v) = fs::read_to_string(&p) {
            if let Ok(khz) = v.trim().parse::<u64>() {
                return (khz / 1000) as u32;
            }
        }
    }
    0
}

fn read_cpu_temp_c(_core_id: u32) -> Option<f32> {
    // hwmon names vary; scan thermal zones and match "cpu" labels loosely.
    let Ok(entries) = fs::read_dir("/sys/class/thermal") else {
        return None;
    };
    let mut fallback = None;
    for e in entries.flatten() {
        let name = e.file_name();
        let Some(name) = name.to_str() else { continue };
        if !name.starts_with("thermal_zone") {
            continue;
        }
        let zone = fs::read_to_string(e.path().join("type")).unwrap_or_default();
        let is_cpu = zone.to_lowercase().contains("cpu") || zone.to_lowercase().contains("core");
        if let Ok(t) = fs::read_to_string(e.path().join("temp")) {
            if let Ok(millideg) = t.trim().parse::<f32>() {
                let c = millideg / 1000.0;
                if is_cpu {
                    return Some(c);
                }
                fallback.get_or_insert(c);
            }
        }
    }
    fallback
}

/// Global system monitor
static SYSTEM_MONITOR: std::sync::OnceLock<std::sync::Mutex<SystemMonitor>> =
    std::sync::OnceLock::new();

/// Initialize system monitor
pub fn init_system_monitor() {
    let _ = SYSTEM_MONITOR.set(std::sync::Mutex::new(SystemMonitor::new()));
}

/// Get system monitor
pub fn get_system_monitor() -> std::sync::MutexGuard<'static, SystemMonitor> {
    SYSTEM_MONITOR
        .get()
        .expect("System monitor not initialized")
        .lock()
        .expect("SystemMonitor lock poisoned")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_system_monitor_creation() {
        let sm = SystemMonitor::new();
        assert_eq!(sm.process_count(), 0);
    }

    #[test]
    fn test_refresh() {
        let mut sm = SystemMonitor::new();
        sm.refresh();
        // Should not panic
    }

    #[test]
    fn test_set_sort_by() {
        let mut sm = SystemMonitor::new();
        sm.set_sort_by("cpu".to_string());
        assert_eq!(sm.sort_by, "cpu");
    }

    #[test]
    fn test_toggle_sort_direction() {
        let mut sm = SystemMonitor::new();
        sm.toggle_sort_direction();
        assert!(!sm.sort_descending);
    }

    #[test]
    fn test_set_filter() {
        let mut sm = SystemMonitor::new();
        sm.set_filter("test".to_string());
        assert_eq!(sm.filter, "test");
    }

    #[test]
    fn test_get_cpu_usage_percent() {
        let sm = SystemMonitor::new();
        let usage = sm.get_cpu_usage_percent();
        assert!(usage >= 0.0 && usage <= 100.0);
    }

    #[test]
    fn test_refresh_populates_real_data() {
        let mut sm = SystemMonitor::new();
        sm.refresh();
        sm.refresh(); // second sample enables rate calculations
        assert!(sm.memory.total > 0);
        assert!(sm.process_count() > 0);
        assert!(sm.uptime_seconds > 0);
        assert!(!sm.cpu_cores.is_empty());
        assert!(sm.get_cpu_usage_percent() >= 0.0);
    }

    #[test]
    fn test_get_memory_usage_percent() {
        let sm = SystemMonitor::new();
        let usage = sm.get_memory_usage_percent();
        assert!(usage >= 0.0 && usage <= 100.0);
    }
}
