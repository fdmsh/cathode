//! System metrics straight from /proc, with no external dependencies.

use serde::Serialize;
use std::time::Instant;

#[derive(Serialize, Default)]
pub struct SysInfo {
    pub cpu: f64,
    pub cores: usize,
    pub load: [f64; 3],
    pub mem_total: u64,
    pub mem_used: u64,
    pub swap_total: u64,
    pub swap_used: u64,
    pub disk_total: u64,
    pub disk_used: u64,
    pub uptime: u64,
    pub net_rx: u64,
    pub net_tx: u64,
    pub net_rx_speed: u64,
    pub net_tx_speed: u64,
    pub tcp: u64,
    pub udp: u64,
    pub panel_mem: u64,
}

pub struct Sampler {
    cpu: (u64, u64),
    net: (u64, u64),
    t: Instant,
}

fn read(p: &str) -> String {
    std::fs::read_to_string(p).unwrap_or_default()
}

fn cpu_times() -> (u64, u64) {
    let s = read("/proc/stat");
    let line = s.lines().next().unwrap_or("");
    let v: Vec<u64> = line.split_whitespace().skip(1).filter_map(|x| x.parse().ok()).collect();
    if v.len() < 5 {
        return (0, 0);
    }
    let idle = v[3] + v[4];
    let total: u64 = v.iter().take(8).sum();
    (total, idle)
}

fn net_totals() -> (u64, u64) {
    let s = read("/proc/net/dev");
    let (mut rx, mut tx) = (0, 0);
    for l in s.lines().skip(2) {
        let Some((iface, rest)) = l.split_once(':') else { continue };
        let iface = iface.trim();
        if iface == "lo" || iface.starts_with("docker") || iface.starts_with("veth") || iface.starts_with("br-") {
            continue;
        }
        let v: Vec<u64> = rest.split_whitespace().filter_map(|x| x.parse().ok()).collect();
        if v.len() >= 9 {
            rx += v[0];
            tx += v[8];
        }
    }
    (rx, tx)
}

fn count_lines(p: &str) -> u64 {
    read(p).lines().count().saturating_sub(1) as u64
}

impl Sampler {
    pub fn new() -> Sampler {
        Sampler { cpu: cpu_times(), net: net_totals(), t: Instant::now() }
    }

    pub fn sample(&mut self) -> SysInfo {
        let mut i = SysInfo::default();
        let cpu = cpu_times();
        let (dt, di) = (cpu.0.saturating_sub(self.cpu.0), cpu.1.saturating_sub(self.cpu.1));
        if dt > 0 {
            i.cpu = ((dt - di.min(dt)) as f64 * 100.0 / dt as f64 * 10.0).round() / 10.0;
        }
        let net = net_totals();
        let el = self.t.elapsed().as_secs_f64().max(0.001);
        i.net_rx = net.0;
        i.net_tx = net.1;
        i.net_rx_speed = (net.0.saturating_sub(self.net.0) as f64 / el) as u64;
        i.net_tx_speed = (net.1.saturating_sub(self.net.1) as f64 / el) as u64;
        // don't update the baseline more than once a second, so the speed doesn't jump around
        if el >= 1.0 {
            self.cpu = cpu;
            self.net = net;
            self.t = Instant::now();
        }
        i.cores = std::thread::available_parallelism().map(|n| n.get()).unwrap_or(1);
        let la: Vec<f64> = read("/proc/loadavg").split_whitespace().take(3).filter_map(|x| x.parse().ok()).collect();
        if la.len() == 3 {
            i.load = [la[0], la[1], la[2]];
        }
        let mut mem = std::collections::HashMap::new();
        for l in read("/proc/meminfo").lines() {
            if let Some((k, v)) = l.split_once(':') {
                let n: u64 = v.split_whitespace().next().and_then(|x| x.parse().ok()).unwrap_or(0);
                mem.insert(k.to_string(), n * 1024);
            }
        }
        let g = |k: &str| *mem.get(k).unwrap_or(&0);
        i.mem_total = g("MemTotal");
        i.mem_used = i.mem_total.saturating_sub(g("MemAvailable"));
        i.swap_total = g("SwapTotal");
        i.swap_used = i.swap_total.saturating_sub(g("SwapFree"));
        i.uptime = read("/proc/uptime")
            .split_whitespace()
            .next()
            .and_then(|x| x.parse::<f64>().ok())
            .unwrap_or(0.0) as u64;
        unsafe {
            let mut st: libc::statvfs = std::mem::zeroed();
            if libc::statvfs(c"/".as_ptr(), &mut st) == 0 {
                let bs = st.f_frsize as u64;
                i.disk_total = st.f_blocks as u64 * bs;
                i.disk_used = (st.f_blocks as u64 - st.f_bfree as u64) * bs;
            }
        }
        i.tcp = count_lines("/proc/net/tcp") + count_lines("/proc/net/tcp6");
        i.udp = count_lines("/proc/net/udp") + count_lines("/proc/net/udp6");
        i.panel_mem = read("/proc/self/status")
            .lines()
            .find(|l| l.starts_with("VmRSS:"))
            .and_then(|l| l.split_whitespace().nth(1))
            .and_then(|x| x.parse::<u64>().ok())
            .unwrap_or(0)
            * 1024;
        i
    }
}

/// Ports currently in use on the system (TCP LISTEN and bound UDP).
pub fn busy_ports() -> std::collections::HashSet<u16> {
    let mut set = std::collections::HashSet::new();
    for (f, state) in [
        ("/proc/net/tcp", "0A"),
        ("/proc/net/tcp6", "0A"),
        ("/proc/net/udp", "07"),
        ("/proc/net/udp6", "07"),
    ] {
        for l in read(f).lines().skip(1) {
            let c: Vec<&str> = l.split_whitespace().collect();
            if c.len() > 3 && c[3] == state {
                if let Some(p) = c[1].rsplit(':').next().and_then(|h| u16::from_str_radix(h, 16).ok()) {
                    set.insert(p);
                }
            }
        }
    }
    set
}
