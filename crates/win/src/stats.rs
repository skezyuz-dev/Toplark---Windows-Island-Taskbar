//! System statistics, once a second, from counters Windows keeps anyway.
use crate::ctx::Ctx;
use crate::logic::{gpu as gpu_logic, stats::*};
use crate::pdh::{Counter, Query};
use crate::util::*;
use crate::obs::Obs;
use crate::{gpu, process};
use toplark_model::{Process, Stats, Update};
use std::collections::HashMap;
use std::sync::Arc;
use std::time::Duration;
use windows::core::HSTRING;
use windows::Wdk::System::SystemInformation::{NtQuerySystemInformation, SystemProcessorPerformanceInformation};
use windows::Win32::NetworkManagement::IpHelper::{FreeMibTable, GetIfTable2, MIB_IF_TABLE2};
use windows::Win32::NetworkManagement::Ndis::IfOperStatusUp;
use windows::Win32::Storage::FileSystem::{GetDiskFreeSpaceExW, GetDriveTypeW, GetLogicalDrives};
use windows::Win32::System::Registry::HKEY_LOCAL_MACHINE;
use windows::Win32::System::SystemInformation::{GetTickCount64, GlobalMemoryStatusEx, MEMORYSTATUSEX};

const DRIVE_FIXED: u32 = 3;

struct Counters {
    q: Query,
    cpu: Option<Counter>,
    gpu: Option<Counter>,
    vram: Option<Counter>,
    shared: Option<Counter>,
    read: Option<Counter>,
    write: Option<Counter>,
    heat: Option<Counter>,
}
impl Counters {
    fn new() -> Option<Counters> {
        let q = Query::new()?;
        let (build, rev) = windows_build();
        let cpu = if task_manager_uses_utility(build, rev) { "% Processor Utility" } else { "% Processor Time" };
        let c = Counters {
            cpu: q.add(&format!("\\Processor Information(*)\\{cpu}")).or_else(|| q.add("\\Processor Information(*)\\% Processor Time")),
            gpu: q.add("\\GPU Engine(*)\\Utilization Percentage"),
            vram: q.add("\\GPU Adapter Memory(*)\\Dedicated Usage"),
            shared: q.add("\\GPU Adapter Memory(*)\\Shared Usage"),
            read: q.add("\\PhysicalDisk(_Total)\\Disk Read Bytes/sec"),
            write: q.add("\\PhysicalDisk(_Total)\\Disk Write Bytes/sec"),
            heat: q.add("\\Thermal Zone Information(*)\\Temperature"),
            q,
        };
        c.q.collect();
        Some(c)
    }
}

#[derive(Default)]
struct Sampler {
    buf: Vec<u64>,
    procs: Vec<u64>,
    cores: Vec<[i64; 3]>,
    proc_time: HashMap<u32, u64>,
    proc_at: f64,
    down: Rate,
    up: Rate,
    thermal: Thermal,
    adapters: Vec<gpu::Adapter>,
    tick: u64,
    obs: Obs,
    s: Stats,
}

pub fn run(ctx: Arc<Ctx>) {
    let c = Counters::new();
    let mut m = Sampler { adapters: gpu::adapters(), ..Default::default() };
    m.s.cpu_name = reg::string(HKEY_LOCAL_MACHINE, "HARDWARE\\DESCRIPTION\\System\\CentralProcessor\\0", "ProcessorNameString")
        .map(|n| clean_cpu_name(&n))
        .unwrap_or_default();
    m.cpu_by_hand();
    m.processes();
    let mut next = now() + 1.;
    while !ctx.stopping() {
        std::thread::sleep(Duration::from_secs_f64((next - now()).clamp(0.05, 1.)));
        // Not `next += 1`: after sleep mode we would race through the missed ticks.
        next = now() + 1.;
        m.sample(&ctx, c.as_ref());
        ctx.tx.send(Update::Stats(Box::new(m.s.clone())));
    }
}

impl Sampler {
    fn sample(&mut self, ctx: &Ctx, c: Option<&Counters>) {
        let ok = c.is_some_and(|c| c.q.collect());
        if !(ok && c.is_some_and(|c| self.cpu(c))) {
            self.cpu_by_hand();
        }
        if let (true, Some(c)) = (ok, c) {
            self.gpu(c);
            let v = |k: Option<Counter>| k.and_then(|k| c.q.value(k)).unwrap_or(0.).max(0.);
            (self.s.disk_read, self.s.disk_write) = (v(c.read), v(c.write));
            if let Some(h) = c.heat {
                let mut top: Option<f32> = None;
                c.q.each(h, &mut self.buf, |_, k| {
                    let t = k as f32 - 273.15;
                    top = Some(top.map_or(t, |o| o.max(t)));
                });
                self.s.cpu_temp = self.thermal.next(top);
            }
        }
        self.memory();
        self.network();
        if self.tick % 30 == 0 {
            self.disks();
        }
        // Listing processes costs more than everything else together.
        if self.tick % 2 == 1 {
            let obs = self.processes();
            self.obs.tick(obs, ctx);
        }
        // SAFETY: plain getter.
        self.s.uptime = unsafe { GetTickCount64() } / 1000;
        self.tick += 1;
    }

    fn cpu(&mut self, c: &Counters) -> bool {
        let Some(k) = c.cpu else { return false };
        let (mut total, mut cores) = (None, vec![]);
        c.q.each(k, &mut self.buf, |name, v| {
            let v = v.clamp(0., 100.) as f32;
            if name == "_Total" {
                total = Some(v);
            } else if let Some((Ok(g), Ok(i))) = name.split_once(',').map(|(g, i)| (g.parse::<u32>(), i.parse::<u32>())) {
                cores.push((g, i, v));
            }
        });
        cores.sort_by_key(|c| (c.0, c.1));
        let Some(t) = total.filter(|_| !cores.is_empty()) else { return false };
        self.s.cpu = t;
        self.s.cores = cores.into_iter().map(|c| c.2).collect();
        true
    }

    /// Without performance counters: tick counts straight from the kernel.
    fn cpu_by_hand(&mut self) {
        // SYSTEM_PROCESSOR_PERFORMANCE_INFORMATION: idle, kernel, user, dpc, interrupt, count.
        let mut raw = [[0i64; 6]; 256];
        let mut len = 0u32;
        // SAFETY: the kernel writes at most the given number of bytes.
        let r = unsafe {
            NtQuerySystemInformation(SystemProcessorPerformanceInformation, raw.as_mut_ptr() as _, std::mem::size_of_val(&raw) as u32, &mut len)
        };
        if r.is_err() {
            return;
        }
        let now: Vec<[i64; 3]> = raw[..(len as usize / 48).min(256)].iter().map(|r| [r[0], r[1], r[2]]).collect();
        if now.len() == self.cores.len() && !now.is_empty() {
            let mut sum = [0u64; 3];
            self.s.cores = now
                .iter()
                .zip(&self.cores)
                .map(|(a, b)| {
                    let d = [0, 1, 2].map(|i| (a[i] - b[i]).max(0) as u64);
                    (0..3).for_each(|i| sum[i] += d[i]);
                    busy_percent(d[0], d[1], d[2])
                })
                .collect();
            self.s.cpu = busy_percent(sum[0], sum[1], sum[2]);
        }
        self.cores = now;
    }

    fn gpu(&mut self, c: &Counters) {
        // Graphics cards come and go with docks and driver updates.
        if self.tick % 60 == 59 {
            self.adapters = gpu::adapters();
        }
        let Some(k) = c.gpu else { return };
        let mut raw: Vec<(String, f64)> = vec![];
        c.q.each(k, &mut self.buf, |n, v| {
            if v > 0. {
                raw.push((n.to_string(), v));
            }
        });
        let load = gpu_logic::load_per_adapter(raw.iter().map(|(n, v)| (n.as_str(), *v)));
        let sizes: Vec<(u64, u64)> = self.adapters.iter().map(|a| (a.luid, a.dedicated)).collect();
        let Some(a) = gpu_logic::pick_adapter(&sizes, &load).and_then(|l| self.adapters.iter().find(|a| a.luid == l)) else {
            (self.s.gpu, self.s.gpu_temp) = (None, None);
            return;
        };
        let used = load.get(&a.luid).copied().unwrap_or(0.);
        self.s.gpu = Some(used);
        // Asking a sleeping laptop card for its temperature would wake it.
        if self.adapters.len() == 1 || used > 0. {
            if self.tick % 2 == 0 || a.name != self.s.gpu_name {
                self.s.gpu_temp = gpu::temperature(a.luid);
            }
        } else {
            self.s.gpu_temp = None;
        }
        self.s.gpu_name = a.name.clone();
        let (mem, total) = if a.integrated() { (c.shared, a.shared) } else { (c.vram, a.dedicated) };
        let mut in_use = 0.;
        if let Some(m) = mem {
            c.q.each(m, &mut self.buf, |n, v| {
                if gpu_logic::parse_luid(n) == Some(a.luid) {
                    in_use += v.max(0.);
                }
            });
        }
        (self.s.vram_used, self.s.vram_total) = (in_use as u64, total);
    }

    fn memory(&mut self) {
        let mut m = MEMORYSTATUSEX { dwLength: std::mem::size_of::<MEMORYSTATUSEX>() as u32, ..Default::default() };
        // SAFETY: dwLength is set as required.
        if unsafe { GlobalMemoryStatusEx(&mut m) }.is_ok() {
            self.s.ram_total = m.ullTotalPhys;
            self.s.ram_used = m.ullTotalPhys.saturating_sub(m.ullAvailPhys);
        }
    }

    fn network(&mut self) {
        let mut t: *mut MIB_IF_TABLE2 = std::ptr::null_mut();
        let (mut rx, mut tx) = (0u64, 0u64);
        // SAFETY: the table holds NumEntries rows and is freed with FreeMibTable.
        unsafe {
            if GetIfTable2(&mut t).is_err() || t.is_null() {
                return;
            }
            let rows = std::slice::from_raw_parts((&raw const (*t).Table).cast::<windows::Win32::NetworkManagement::IpHelper::MIB_IF_ROW2>(), (*t).NumEntries as usize);
            for r in rows {
                // Real adapters only, or VPN and Hyper-V traffic would count twice.
                let flags = r.InterfaceAndOperStatusFlags._bitfield;
                if flags & 1 != 0 && flags & 2 == 0 && r.OperStatus == IfOperStatusUp {
                    rx = rx.wrapping_add(r.InOctets);
                    tx = tx.wrapping_add(r.OutOctets);
                }
            }
            FreeMibTable(t as _);
        }
        let t = now();
        (self.s.net_down, self.s.net_up) = (self.down.next(rx, t), self.up.next(tx, t));
    }

    fn disks(&mut self) {
        let mut v = vec![];
        // SAFETY: plain calls with NUL-terminated roots; network and removable drives are skipped as they may block.
        unsafe {
            let mask = GetLogicalDrives();
            for i in 0..26u8 {
                let name = format!("{}:", (b'A' + i) as char);
                let root = HSTRING::from(format!("{name}\\"));
                if mask & 1 << i == 0 || GetDriveTypeW(&root) != DRIVE_FIXED {
                    continue;
                }
                let (mut total, mut free) = (0u64, 0u64);
                if GetDiskFreeSpaceExW(&root, None, Some(&mut total), Some(&mut free)).is_ok() && total > 0 {
                    v.push((name, total.saturating_sub(free), total));
                }
            }
        }
        self.s.disks = v;
    }

    /// True while OBS runs.
    fn processes(&mut self) -> bool {
        let list = process::list(&mut self.procs);
        let t = now();
        let span = (t - self.proc_at) * 1e7 * self.s.cores.len().max(1) as f64;
        let first = self.proc_time.is_empty();
        let mut top: Vec<Process> = list
            .iter()
            .filter(|p| p.pid > 4 && !p.name.is_empty())
            .map(|p| {
                let before = self.proc_time.get(&p.pid).copied().unwrap_or(p.time);
                let cpu = if first || span <= 0. { 0. } else { (p.time.saturating_sub(before) as f64 / span * 100.) as f32 };
                Process { pid: p.pid, name: p.name.clone(), cpu: cpu.min(100.), ram: p.ram }
            })
            .collect();
        top.sort_by(|a, b| b.cpu.total_cmp(&a.cpu).then(b.ram.cmp(&a.ram)));
        top.truncate(8);
        for p in &mut top {
            if let Some(path) = process::path(p.pid) {
                p.name = process::friendly_name(&path);
            }
        }
        self.s.top = top;
        let obs = list.iter().any(|p| p.name.eq_ignore_ascii_case("obs64.exe"));
        self.proc_time = list.into_iter().map(|p| (p.pid, p.time)).collect();
        self.proc_at = t;
        obs
    }
}
