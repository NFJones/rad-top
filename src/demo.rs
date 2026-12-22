//! A reproducible two-card workload for first use, screenshots and terminal tests.
use crate::telemetry::*;
use std::time::Instant;

fn gib(n: f64) -> u64 {
    (n * 1073741824.0) as u64
}

pub fn snapshot(step: u64) -> Snapshot {
    let now = Instant::now();
    let phase = step % 40;
    let switching = (12..20).contains(&phase);
    let qwen = (17..28).contains(&phase);
    let idle = phase >= 34;
    let active = if qwen { "qwen4" } else { "mistral-nano" };
    let mut fleet = Fleet {
        version: "2.12.1".into(),
        uptime_s: Some(8040.0 + step as f64),
        host: Some(Host {
            held_bytes: Some(gib(if qwen { 42.0 } else { 68.0 })),
            budget_bytes: Some(gib(96.0)),
        }),
        ..Fleet::default()
    };
    for i in 0..2 {
        let load = if idle {
            0.04
        } else {
            0.83 + 0.11 * ((step + i) as f64 * 0.7).cos()
        };
        fleet.cards.push(Card {
            card: i as u32,
            name: Some("R9700".into()),
            vram_bytes: Some(gib(31.86)),
            free_bytes: Some(gib(if qwen { 6.5 } else { 2.3 } + i as f64 * 0.16)),
            busy: Some(load),
            mem_busy: Some(load * 0.84),
            queue_bytes: Some(gib(0.32)),
            power_w: Some(12.0 + load * 260.0),
            temp_c: Some(32.0 + load * 41.0),
        });
    }
    for id in [
        "glimmer1.5",
        "mistral-nano",
        "qwen-image",
        "qwen3.8",
        "qwen4",
        "qwen4-uncensored",
    ] {
        let resident = id == active;
        let parked = !resident && matches!(id, "qwen4" | "mistral-nano");
        let waiting = switching && parked;
        let state = if resident {
            "resident"
        } else if parked {
            "parked"
        } else if id == "glimmer1.5" && (29..34).contains(&phase) {
            "failed"
        } else {
            "cold"
        };
        let size = if resident {
            if qwen { 22.3 } else { 25.34 }
        } else if parked {
            if qwen { 1.0 } else { 3.0 }
        } else {
            0.0
        };
        fleet.models.push(Model {
            id: id.into(),
            state: state.into(),
            waiting: Some(waiting as u64),
            in_flight: Some((resident && !idle) as u64),
            waiting_for: waiting.then(|| "GPU space".into()),
            host_bytes: Some(gib(if parked { 20.0 } else { 0.0 })),
            host_pinned_bytes: Some(gib(if resident {
                if qwen { 22.0 } else { 48.0 }
            } else {
                0.0
            })),
            vram_bytes_by_card: Some([("0".into(), gib(size)), ("1".into(), gib(size))].into()),
            loads: Some(1),
            last_restore_s: resident.then_some(4.4),
            ..Model::default()
        });
    }
    let mut s = Snapshot {
        fleet: Some(fleet),
        last: Some(now),
        pools: vec![Pool {
            id: "background".into(),
            pool: Some(vec!["mistral-nano".into(), "qwen4".into()]),
            routes_to: Some(active.into()),
        }],
        ..Snapshot::default()
    };
    let mut d = Detail::default();
    let mut h = History {
        live: Some(Stats {
            max_num_seqs: Some(4),
            running: Some((!idle) as u64),
            step_open_phase: Some(if idle { -1 } else { 1 }),
            kv_tokens_used: Some(if qwen {
                74000
            } else {
                340000 + step % 40 * 1000
            }),
            kv_tokens_total: Some(if qwen { 529112 } else { 907136 }),
            kv_tokens_max: Some(if qwen { 529112 } else { 1700000 }),
            prefix_hit_rate: Some(0.98),
            preemptions: Some(0),
            experts: Some(Experts {
                tiers: vec![
                    Tier {
                        name: "resident".into(),
                        units: 5300,
                    },
                    Tier {
                        name: "host".into(),
                        units: 1120,
                    },
                ],
            }),
            ..Stats::default()
        }),
        ..History::default()
    };
    for n in 0..60 {
        let tick = step + n + 21;
        let busy = tick % 40 < 34;
        let decode = if !busy {
            0.0
        } else {
            (if qwen { 213.0 } else { 132.0 }) + 11.0 * (tick as f64 * 0.41).cos()
        };
        h.t.push(tick as f64);
        for (k, v) in [
            ("decode", decode),
            ("prefill", if busy && tick % 11 == 2 { 4800.0 } else { 0.0 }),
            ("accept", 0.64),
            ("dropVram", 0.0),
        ] {
            h.c.entry(k.into()).or_default().push(Some(v));
        }
        if tick.is_multiple_of(5) {
            h.requests.push(Finished {
                id: n.to_string(),
                at: tick * 1000,
                ttft: Some(0.8),
            });
        }
    }
    d.update(h, now);
    s.details.insert(active.into(), d);
    s
}
