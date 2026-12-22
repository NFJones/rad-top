//! Subset of the dashboard contract. No request bodies, file paths, or session labels.
use serde::Deserialize;
use std::collections::{BTreeMap, VecDeque};
use std::time::Instant;

#[cfg(test)]
mod tests;

pub type Bytes = Option<u64>;
pub type Rate = Option<f64>;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Fault {
    Auth,
    Forbidden,
    Offline,
    Timeout,
    Invalid,
    Oversize,
    Http(u16),
    NoSample,
}

impl Fault {
    pub fn denied(self) -> bool {
        matches!(self, Self::Auth | Self::Forbidden)
    }
    pub fn message(self) -> String {
        match self {
            Self::Auth => "401: use --save-key for local Radiance or supply --key-file".into(),
            Self::Forbidden => "403: monitoring access denied; check permissions".into(),
            Self::Offline => "Cannot connect to Radiance; check URL and TLS".into(),
            Self::Timeout => "Telemetry request timed out".into(),
            Self::Invalid => "Unsupported telemetry response".into(),
            Self::Oversize => "Telemetry response exceeded size limit".into(),
            Self::Http(code) => format!("Radiance returned HTTP {code}"),
            Self::NoSample => "Waiting for a server sample".into(),
        }
    }
}

#[derive(Deserialize, Default)]
pub struct History<T> {
    pub t: Vec<f64>,
    pub c: BTreeMap<String, Vec<Rate>>,
    #[serde(default)]
    pub requests: Vec<Finished>,
    pub live: Option<T>,
}

impl<T> History<T> {
    fn valid(&self) -> bool {
        self.t.iter().all(|t| t.is_finite() && *t >= 0.)
            && self.t.windows(2).all(|w| w[0] <= w[1])
            && self.c.values().all(|column| column.len() == self.t.len())
    }
}

#[derive(Clone, Deserialize, Default)]
pub struct Fleet {
    #[serde(default)]
    pub version: String,
    pub uptime_s: Rate,
    pub cards: Vec<Card>,
    pub models: Vec<Model>,
    pub host: Option<Host>,
}

#[derive(Clone, Deserialize, Default)]
pub struct Host {
    pub held_bytes: Bytes,
    pub budget_bytes: Bytes,
}

#[derive(Clone, Deserialize, Default)]
pub struct Card {
    pub card: u32,
    pub name: Option<String>,
    pub vram_bytes: Bytes,
    pub free_bytes: Bytes,
    pub queue_bytes: Bytes,
    pub busy: Rate,
    pub mem_busy: Rate,
    pub power_w: Rate,
    pub temp_c: Rate,
}

#[derive(Clone, Deserialize, Default)]
pub struct Model {
    pub id: String,
    pub state: String,
    pub adapter: Option<bool>,
    pub parent: Option<String>,
    #[serde(skip)]
    pub virtual_id: bool,
    pub max_in_flight: Option<u64>,
    pub max_num_seqs: Option<u64>,
    pub cards: Option<Vec<u32>>,
    pub vram_bytes_by_card: Option<BTreeMap<String, u64>>,
    pub vram_bytes_per_card: Bytes,
    pub host_bytes: Bytes,
    pub host_pinned_bytes: Bytes,
    pub in_flight: Option<u64>,
    pub waiting: Option<u64>,
    pub waiting_for: Option<String>,
    pub loads: Option<u64>,
    pub parks: Option<u64>,
    pub restores: Option<u64>,
    pub unloads: Option<u64>,
    #[serde(alias = "restore_seconds", alias = "last_restore_seconds")]
    pub last_restore_s: Rate,
    #[serde(alias = "load_seconds")]
    pub load_s: Rate,
}

impl Model {
    pub fn on_card(&self, index: u32) -> Bytes {
        if let Some(map) = &self.vram_bytes_by_card {
            return Some(*map.get(&index.to_string()).unwrap_or(&0));
        }
        if self.state == "resident" {
            return if self.cards.as_ref()?.contains(&index) {
                self.vram_bytes_per_card
            } else {
                Some(0)
            };
        }
        None
    }
    pub fn host(&self) -> Bytes {
        match (self.host_bytes, self.host_pinned_bytes) {
            (None, None) => None,
            (a, b) => Some(a.unwrap_or(0).saturating_add(b.unwrap_or(0))),
        }
    }
    fn swaps(&self) -> Option<u64> {
        [self.parks, self.restores, self.unloads]
            .into_iter()
            .flatten()
            .reduce(u64::saturating_add)
    }
}

impl Fleet {
    pub fn physical(&self) -> impl Iterator<Item = &Model> {
        self.models.iter().filter(|m| {
            !m.virtual_id
                && m.adapter != Some(true)
                && m.parent.as_deref().is_none_or(str::is_empty)
        })
    }
    /// A queue is charged only against memory not already named by the model ledger.
    pub fn ledger(&self, card: &Card) -> Option<(u64, u64, u64)> {
        let used = card.vram_bytes?.checked_sub(card.free_bytes?)?;
        let named = self
            .physical()
            .filter_map(|m| m.on_card(card.card))
            .try_fold(0u64, u64::checked_add)?;
        let remaining = used.checked_sub(named)?;
        let queues = card.queue_bytes.unwrap_or(0).min(remaining);
        Some((named, queues, remaining - queues))
    }
}

#[derive(Clone, Deserialize, Default)]
pub struct Pool {
    pub id: String,
    pub pool: Option<Vec<String>>,
    pub routes_to: Option<String>,
}

#[derive(Clone, Deserialize, Default)]
pub struct Stats {
    pub uptime_s: Rate,
    pub max_num_seqs: Option<u64>,
    pub running: Option<u64>,
    pub kv_tokens_used: Option<u64>,
    pub kv_tokens_total: Option<u64>,
    pub kv_tokens_max: Option<u64>,
    pub prefix_hit_rate: Rate,
    pub preemptions: Option<u64>,
    pub experts: Option<Experts>,
    pub step_open_phase: Option<i32>,
    pub decode_tps: Rate,
    pub prefill_tps: Rate,
}
#[derive(Clone, Deserialize, Default)]
pub struct Experts {
    #[serde(default)]
    pub tiers: Vec<Tier>,
}
#[derive(Clone, Deserialize, Default)]
pub struct Tier {
    pub name: String,
    pub units: u64,
}
#[derive(Clone, Deserialize, Default)]
pub struct Finished {
    pub id: String,
    pub at: u64,
    pub ttft: Rate,
}

#[derive(Clone, Default)]
pub struct Point {
    pub at: f64,
    pub decode: Rate,
    pub prefill: Rate,
    pub accept: Rate,
    pub drops: Rate,
}

#[derive(Clone, Default)]
pub struct Detail {
    pub stats: Stats,
    pub samples: VecDeque<Point>,
    finished: VecDeque<Finished>,
    pub fault: Option<Fault>,
    pub last: Option<Instant>,
    pub preempted: Option<Instant>,
}

impl Detail {
    pub fn cursor(&self) -> Rate {
        self.samples.back().map(|p| p.at)
    }
    pub fn update(&mut self, h: History<Stats>, now: Instant) {
        if !h.valid() {
            self.fault = Some(Fault::Invalid);
            return;
        }
        let Some(stats) = h.live else {
            self.fault = Some(Fault::NoSample);
            return;
        };
        if decreased(stats.uptime_s, self.stats.uptime_s)
            || decreased(stats.preemptions, self.stats.preemptions)
        {
            *self = Self::default();
        }
        if decreased(self.stats.preemptions, stats.preemptions) {
            self.preempted = Some(now);
        }
        self.stats = stats;
        let old_cursor = self.cursor();
        self.fault = None;
        for (i, at) in h.t.into_iter().enumerate() {
            if !at.is_finite() || at < 0.0 || self.cursor().is_some_and(|end| at <= end) {
                continue;
            }
            let value = |key: &str| {
                h.c.get(key)?
                    .get(i)
                    .copied()
                    .flatten()
                    .filter(|n| n.is_finite() && *n >= 0.0)
            };
            let drops = ["dropVram", "dropHost", "dropRun", "dropHit"]
                .into_iter()
                .filter_map(value)
                .reduce(|a, b| a + b);
            self.samples.push_back(Point {
                at,
                decode: value("decode"),
                prefill: value("prefill"),
                accept: value("accept"),
                drops,
            });
            while self.samples.len() > 400 || self.samples.front().is_some_and(|p| p.at < at - 60.0)
            {
                self.samples.pop_front();
            }
        }
        if self.cursor() != old_cursor || self.last.is_none() {
            self.last = Some(now);
        }
        if self
            .last
            .is_some_and(|t| now.duration_since(t).as_secs() >= 3)
        {
            self.fault = Some(Fault::NoSample);
        }
        let Some(end) = self.cursor() else { return };
        let cutoff = ((end - 60.0) * 1000.0).round() as u64;
        self.finished.retain(|r| r.at > cutoff);
        for r in h.requests {
            if r.at > cutoff && !self.finished.iter().any(|p| p.at == r.at && p.id == r.id) {
                self.finished.push_back(r);
                if self.finished.len() > 500 {
                    self.finished.pop_front();
                }
            }
        }
    }
    pub fn recent(&self) -> (usize, Rate) {
        let mut times: Vec<_> = self
            .finished
            .iter()
            .filter_map(|r| r.ttft)
            .filter(|t| *t >= 0.0)
            .collect();
        times.sort_by(f64::total_cmp);
        let mid = times.len() / 2;
        let median = times.get(mid).map(|v| {
            if times.len().is_multiple_of(2) {
                (times[mid - 1] + v) / 2.0
            } else {
                *v
            }
        });
        (self.finished.len(), median)
    }
    pub fn rate(&self, decode: bool) -> Rate {
        if self.fault.is_some() {
            return None;
        }
        if let Some(p) = self.samples.back() {
            return if decode { p.decode } else { p.prefill };
        }
        if self.stats.running == Some(0) {
            return Some(0.0);
        }
        if decode {
            self.stats.decode_tps
        } else {
            self.stats.prefill_tps
        }
    }
}

fn decreased<T: PartialOrd>(new: Option<T>, old: Option<T>) -> bool {
    new.zip(old).is_some_and(|(a, b)| a < b)
}

#[derive(Clone, Default)]
pub struct Snapshot {
    pub fleet: Option<Fleet>,
    pub cursor: Rate,
    pub details: BTreeMap<String, Detail>,
    pub pools: Vec<Pool>,
    pub last: Option<Instant>,
    pub fault: Option<Fault>,
    pub pool_fault: Option<Fault>,
    pub swaps: VecDeque<Instant>,
}

impl Snapshot {
    pub fn update(&mut self, h: History<Fleet>, now: Instant) -> Result<bool, Fault> {
        if !h.valid() {
            return Err(Fault::Invalid);
        }
        let mut f = h.live.ok_or(Fault::NoSample)?;
        if f.models.len() > 512
            || f.cards.len() > 128
            || f.models.iter().any(|m| m.id.is_empty() || m.id.len() > 512)
        {
            return Err(Fault::Invalid);
        }
        f.models.sort_by(|a, b| a.id.cmp(&b.id));
        f.cards.sort_by_key(|c| c.card);
        if self
            .fleet
            .as_ref()
            .is_some_and(|old| decreased(f.uptime_s, old.uptime_s) || old.version != f.version)
        {
            *self = Self::default();
        }
        let mut changed = true;
        if let Some(old) = &self.fleet {
            changed = old
                .models
                .iter()
                .map(|m| (&m.id, &m.state))
                .ne(f.models.iter().map(|m| (&m.id, &m.state)));
            for m in f.physical() {
                if let Some(prev) = old.physical().find(|p| p.id == m.id) {
                    if decreased(prev.swaps(), m.swaps()) {
                        self.swaps.push_back(now);
                    }
                    if m.loads != prev.loads {
                        self.details.remove(&m.id);
                    }
                }
            }
        }
        self.swaps.retain(|t| now.duration_since(*t).as_secs() < 60);
        self.details
            .retain(|id, _| f.physical().any(|m| m.id == *id && m.state == "resident"));
        let old_cursor = self.cursor;
        self.cursor = h.t.into_iter().chain(self.cursor).max_by(f64::total_cmp);
        if old_cursor != self.cursor || self.last.is_none() {
            self.last = Some(now);
        }
        self.fleet = Some(f);
        self.fault = None;
        Ok(changed)
    }
    pub fn health(&self, now: Instant) -> &'static str {
        if self.fault.is_some_and(Fault::denied) {
            return "AUTH REQUIRED";
        }
        let Some(f) = &self.fleet else {
            return if self.fault.is_some() {
                "OFFLINE"
            } else {
                "CONNECTING"
            };
        };
        if self.fault.is_some()
            || self
                .last
                .is_some_and(|t| now.duration_since(t).as_secs() >= 3)
        {
            return "STALE";
        }
        if self.pool_fault.is_some()
            || self.details.values().any(|d| d.fault.is_some())
            || f.physical().any(|m| m.state == "failed")
        {
            return "DEGRADED";
        }
        if f.physical()
            .any(|m| m.waiting.unwrap_or(0) > 0 || m.state == "waiting")
        {
            return "WAITING";
        }
        if f.physical().any(|m| {
            m.in_flight.unwrap_or(0) > 0 || matches!(m.state.as_str(), "loading" | "closing")
        }) {
            return "BUSY";
        }
        "IDLE"
    }
}
