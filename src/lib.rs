// SPDX-License-Identifier: GPL-3.0-or-later
//! SigmaOS-system-monitor — /proc-based system resource monitor.
//!
//! Real implementation in `system_monitor`: process table, per-core
//! CPU utilization, memory/swap, disk and network rates, uptime and
//! load averages — all read from /proc with delta-based rates.
//!
//! CLI: see `sigmaos_system_monitor` binary (snapshot/top/mem/cpu/
//! net/disks/kill).

/// /proc-based system monitor (processes, cpu, mem, disk, net).
pub mod system_monitor;

pub use system_monitor::{
    CPUCore, DiskInfo, MemoryInfo, NetworkInterface, Process, ProcessState, SystemMonitor,
};

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn monitor_refresh_smoke() {
        let mut m = SystemMonitor::new();
        m.refresh();
        assert!(m.uptime_seconds > 0 || !m.processes.is_empty() || m.memory.total > 0);
    }
}
