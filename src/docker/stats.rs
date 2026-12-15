use super::*;
use futures::StreamExt;
use std::{
    collections::{HashMap, HashSet, VecDeque},
    sync::{
        Arc, Mutex,
        atomic::{AtomicU64, Ordering},
    },
    time::Duration,
};
use tokio::{sync::mpsc, task::JoinHandle};
#[derive(Clone, Copy, Default, Debug)]
pub struct RawStats {
    pub cpu_total: u64,
    pub precpu_total: u64,
    pub system: Option<u64>,
    pub presystem: Option<u64>,
    pub online_cpus: Option<u32>,
    pub mem_usage: Option<u64>,
    pub mem_limit: Option<u64>,
    pub mem_inactive_file: Option<u64>,
    pub mem_total_inactive_file: Option<u64>,
    pub net_rx: u64,
    pub net_tx: u64,
    pub blk_read: u64,
    pub blk_write: u64,
    pub pids: Option<u64>,
}

#[derive(Clone, Copy, Default, Debug)]
pub struct StatsSample {
    pub cpu_pct: f64,
    pub mem_used: u64,
    pub mem_limit: u64,
    pub mem_pct: f64,
    pub net_rx: u64,
    pub net_tx: u64,
    pub blk_read: u64,
    pub blk_write: u64,
    pub pids: Option<u64>,
}

impl From<bollard::models::ContainerStatsResponse> for RawStats {
    fn from(r: bollard::models::ContainerStatsResponse) -> Self {
        let cpu = r.cpu_stats.unwrap_or_default();
        let prev = r.precpu_stats.unwrap_or_default();
        let mem = r.memory_stats.unwrap_or_default();
        let cache = mem.stats.unwrap_or_default();
        let mut raw = RawStats {
            cpu_total: cpu
                .cpu_usage
                .and_then(|u| u.total_usage)
                .unwrap_or_default(),
            precpu_total: prev
                .cpu_usage
                .and_then(|u| u.total_usage)
                .unwrap_or_default(),
            system: cpu.system_cpu_usage,
            presystem: prev.system_cpu_usage,
            online_cpus: cpu.online_cpus,
            mem_usage: mem.usage,
            mem_limit: mem.limit,
            mem_inactive_file: cache.get("inactive_file").copied(),
            mem_total_inactive_file: cache.get("total_inactive_file").copied(),
            pids: r.pids_stats.and_then(|p| p.current),
            ..Default::default()
        };
        for net in r.networks.unwrap_or_default().values() {
            raw.net_rx += net.rx_bytes.unwrap_or_default();
            raw.net_tx += net.tx_bytes.unwrap_or_default()
        }
        for b in r
            .blkio_stats
            .and_then(|b| b.io_service_bytes_recursive)
            .unwrap_or_default()
        {
            match b.op.unwrap_or_default().to_ascii_lowercase().as_str() {
                "read" => raw.blk_read += b.value.unwrap_or_default(),
                "write" => raw.blk_write += b.value.unwrap_or_default(),
                _ => {}
            }
        }
        raw
    }
}
pub fn compute(raw: &RawStats, host_ncpu: u32) -> StatsSample {
    let cpu = raw.cpu_total.saturating_sub(raw.precpu_total);
    let pre = raw.presystem.unwrap_or_default();
    let system = raw.system.unwrap_or_default().saturating_sub(pre);
    let cpu_pct = if pre > 0 && system > 0 {
        cpu as f64 / system as f64 * f64::from(raw.online_cpus.unwrap_or(host_ncpu)) * 100.
    } else {
        0.
    };
    let usage = raw.mem_usage.unwrap_or_default();
    let cache = [raw.mem_total_inactive_file, raw.mem_inactive_file]
        .into_iter()
        .flatten()
        .find(|&n| n < usage)
        .unwrap_or_default();
    let mem_used = usage - cache;
    let mem_limit = raw.mem_limit.unwrap_or_default();
    StatsSample {
        cpu_pct,
        mem_used,
        mem_limit,
        mem_pct: if mem_limit > 0 {
            mem_used as f64 / mem_limit as f64 * 100.
        } else {
            0.
        },
        net_rx: raw.net_rx,
        net_tx: raw.net_tx,
        blk_read: raw.blk_read,
        blk_write: raw.blk_write,
        pids: raw.pids,
    }
}

#[derive(Clone, Copy, Default, Debug, PartialEq)]
pub struct IoRate {
    pub net_rx: f64,
    pub net_tx: f64,
    pub blk_read: f64,
    pub blk_write: f64,
}

pub fn io_rate(prev: &StatsSample, cur: &StatsSample, dt_secs: f64) -> Option<IoRate> {
    if dt_secs < 0.2 {
        return None;
    }
    if cur.net_rx < prev.net_rx
        || cur.net_tx < prev.net_tx
        || cur.blk_read < prev.blk_read
        || cur.blk_write < prev.blk_write
    {
        return None;
    }
    Some(IoRate {
        net_rx: (cur.net_rx - prev.net_rx) as f64 / dt_secs,
        net_tx: (cur.net_tx - prev.net_tx) as f64 / dt_secs,
        blk_read: (cur.blk_read - prev.blk_read) as f64 / dt_secs,
        blk_write: (cur.blk_write - prev.blk_write) as f64 / dt_secs,
    })
}

#[derive(Default, Clone, Debug)]
pub struct StatsHistory {
    pub latest: StatsSample,
    pub rate: Option<IoRate>,
    pub cpu: VecDeque<f64>,
    pub mem: VecDeque<u64>,
}
pub type Snapshot = HashMap<String, StatsHistory>;
#[derive(Default)]
pub struct StatsStore {
    by_id: Mutex<Snapshot>,
    prev: Mutex<HashMap<String, (StatsSample, std::time::Instant)>>,
    version: AtomicU64,
}
impl StatsStore {
    fn change(&self, f: impl FnOnce(&mut Snapshot)) {
        let mut data = self.by_id.lock().unwrap_or_else(|e| e.into_inner());
        f(&mut data);
        self.version.fetch_add(1, Ordering::Release);
    }
    pub fn snapshot(&self, version: &mut u64) -> Option<Snapshot> {
        let current = self.version.load(Ordering::Acquire);
        if current == *version {
            return None;
        }
        *version = current;
        Some(self.by_id.lock().unwrap_or_else(|e| e.into_inner()).clone())
    }
    fn push(&self, id: &str, raw: RawStats, cores: u32) {
        let sample = compute(&raw, cores);
        let now = std::time::Instant::now();
        let rate = {
            let mut prev = self.prev.lock().unwrap_or_else(|e| e.into_inner());
            let r = prev.get(id).and_then(|(p, t)| {
                io_rate(p, &sample, now.saturating_duration_since(*t).as_secs_f64())
            });
            prev.insert(id.to_owned(), (sample, now));
            r
        };
        self.change(|data| {
            let entry = data.entry(id.to_owned()).or_default();
            entry.latest = sample;
            entry.rate = rate;
            if raw.presystem.unwrap_or_default() > 0 {
                if entry.cpu.len() >= 120 {
                    entry.cpu.pop_front();
                    entry.mem.pop_front();
                }
                entry.cpu.push_back(sample.cpu_pct);
                entry.mem.push_back(sample.mem_used);
            }
        })
    }
}
#[derive(Clone)]
pub enum StatsCmd {
    RunningSet(HashSet<String>),
    SetEnabled(bool),
}
pub async fn supervise<D: DockerApi>(
    api: D,
    store: Arc<StatsStore>,
    cores: u32,
    mut rx: mpsc::UnboundedReceiver<StatsCmd>,
    notify: mpsc::Sender<crate::app::Msg>,
) {
    let mut tasks: HashMap<String, JoinHandle<()>> = HashMap::new();
    let mut running = HashSet::new();
    let mut enabled = true;
    while let Some(cmd) = rx.recv().await {
        match cmd {
            StatsCmd::RunningSet(ids) => running = ids,
            StatsCmd::SetEnabled(b) => enabled = b,
        }
        let mut retired = vec![];
        for id in tasks.keys().cloned().collect::<Vec<_>>() {
            if (!enabled || !running.contains(&id) || tasks[&id].is_finished())
                && let Some(task) = tasks.remove(&id)
            {
                task.abort();
                retired.push(task);
            }
        }
        if !retired.is_empty() {
            // Aborted tasks can still finish an in-flight update. Join before pruning.
            for task in retired {
                let _ = task.await;
            }
            store.change(|map| map.retain(|id, _| enabled && running.contains(id)));
            store
                .prev
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .retain(|id, _| enabled && running.contains(id));
        }
        if enabled {
            for id in &running {
                if tasks.contains_key(id) {
                    continue;
                }
                let client = api.clone();
                let data = store.clone();
                let name = id.clone();
                tasks.insert(
                    id.clone(),
                    crate::worker::spawn("stats", notify.clone(), move || {
                        let name = name.clone();
                        let client = client.clone();
                        let data = data.clone();
                        async move {
                            for attempt in 0..2 {
                                if attempt > 0 {
                                    tokio::time::sleep(Duration::from_secs(2)).await
                                }
                                let mut stream = client.stats(&name);
                                while let Some(resp) = stream.next().await {
                                    match resp {
                                        Ok(raw) => data.push(&name, raw, cores),
                                        Err(e) => {
                                            tracing::debug!(%e,"stats stream failed");
                                            break;
                                        }
                                    }
                                }
                            }
                        }
                    }),
                );
            }
        }
        tracing::debug!(tasks = tasks.len(), "stats supervisor");
    }
    for task in tasks.into_values() {
        task.abort()
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn captured() {
        let parse = |text: &str| {
            RawStats::from(
                serde_json::from_str::<bollard::models::ContainerStatsResponse>(text).unwrap(),
            )
        };
        let first = parse(include_str!("../../tests/fixtures/stats/first.json"));
        let raw = parse(include_str!("../../tests/fixtures/stats/normal.json"));
        let absent = parse(include_str!("../../tests/fixtures/stats/no_cache.json"));
        let zero = parse(include_str!("../../tests/fixtures/stats/zero_limit.json"));
        assert_eq!(compute(&first, 8).cpu_pct, 0.);
        assert_eq!(compute(&absent, 8).mem_used, 1482752);
        assert_eq!(compute(&zero, 8).mem_pct, 0.);
        assert_eq!(raw.mem_inactive_file, Some(0));
        let store = StatsStore::default();
        let mut v = 0;
        store.push("id", first, 8);
        assert!(store.snapshot(&mut v).unwrap()["id"].cpu.is_empty());
        for _ in 0..130 {
            store.push("id", raw, 8)
        }
        assert_eq!(store.snapshot(&mut v).unwrap()["id"].cpu.len(), 120);
        assert!(store.snapshot(&mut v).is_none());
    }
    #[test]
    fn io_rate_cases() {
        let a = StatsSample {
            net_rx: 1000,
            net_tx: 2000,
            blk_read: 4000,
            blk_write: 8000,
            ..Default::default()
        };
        let b = StatsSample {
            net_rx: 3000,
            net_tx: 6000,
            blk_read: 5000,
            blk_write: 10000,
            ..Default::default()
        };
        assert_eq!(io_rate(&a, &b, 0.1), None);
        assert_eq!(io_rate(&b, &a, 1.0), None);
        let r = io_rate(&a, &b, 2.0).unwrap();
        assert_eq!(r.net_rx, 1000.0);
        assert_eq!(r.net_tx, 2000.0);
        assert_eq!(r.blk_read, 500.0);
        assert_eq!(r.blk_write, 1000.0);
    }

    #[test]
    fn cpu_and_cache() {
        let mut raw = RawStats {
            cpu_total: 300,
            precpu_total: 100,
            presystem: Some(100),
            system: Some(900),
            mem_usage: Some(600),
            mem_limit: Some(1000),
            mem_inactive_file: Some(100),
            mem_total_inactive_file: Some(200),
            ..Default::default()
        };
        let s = compute(&raw, 4);
        assert_eq!(s.cpu_pct, 100.);
        assert_eq!(s.mem_pct, 40.);
        raw.mem_total_inactive_file = Some(800);
        raw.system = Some(1);
        let s = compute(&raw, 8);
        assert_eq!(s.cpu_pct, 0.);
        assert_eq!(s.mem_used, 500)
    }
}
