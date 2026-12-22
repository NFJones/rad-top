use super::*;
use std::time::Duration;

#[test]
fn account_for_parked_shards_but_not_adapters() {
    let mut fleet:Fleet=serde_json::from_str(r#"{
        "cards":[{"card":1,"vram_bytes":100,"free_bytes":30,"queue_bytes":4}],
        "models":[{"id":"live","state":"resident","cards":[0,1],"vram_bytes_per_card":50},
                  {"id":"parked","state":"parked","vram_bytes_by_card":{"1":10},"restore_seconds":75.87},
                  {"id":"live:k","parent":"live","state":"resident","vram_bytes_by_card":{"1":50}}]
    }"#).unwrap();
    assert_eq!(fleet.physical().count(), 2);
    assert_eq!(fleet.models[1].last_restore_s, Some(75.87));
    assert_eq!(fleet.ledger(&fleet.cards[0]), Some((60, 4, 6)));
    fleet.cards[0].free_bytes = Some(90);
    assert_eq!(fleet.ledger(&fleet.cards[0]), None);
    fleet.cards[0].free_bytes = None;
    assert_eq!(fleet.ledger(&fleet.cards[0]), None);
}

fn sample(t: f64, count: u64) -> History<Stats> {
    History {
        t: vec![t],
        c: [("decode".into(), vec![Some(43.)])].into(),
        requests: vec![Finished {
            id: "request".into(),
            at: (t * 1000.) as u64,
            ttft: Some(0.5),
        }],
        live: Some(Stats {
            preemptions: Some(count),
            ..Default::default()
        }),
    }
}

#[test]
fn overlap_expiry_resets_and_invalid_series() {
    let mut d = Detail::default();
    let now = Instant::now();
    d.update(sample(100., 3), now);
    d.update(sample(100., 3), now);
    assert_eq!(d.recent(), (1, Some(0.5)));
    assert_eq!(d.samples.len(), 1);
    let mut next = sample(101., 4);
    next.requests[0].ttft = Some(1.5);
    d.update(next, now);
    assert_eq!(d.recent(), (2, Some(1.)));
    assert!(d.preempted.is_some());
    d.update(sample(161., 4), now);
    assert_eq!(d.recent().0, 1);
    d.update(sample(162., 0), now);
    assert_eq!(d.samples.len(), 1);
    assert!(d.preempted.is_none());
    let mut bad = sample(163., 1);
    bad.t.push(160.);
    d.update(bad, now);
    assert_eq!(d.fault, Some(Fault::Invalid));
    assert_eq!(d.cursor(), Some(162.));
    assert_eq!(d.rate(true), None);
    d.update(sample(225., 1), now);
    assert_eq!(d.rate(true), Some(43.));
    assert_eq!(d.samples.len(), 1);
    d.update(sample(225., 1), now + Duration::from_secs(4));
    assert_eq!(d.fault, Some(Fault::NoSample));
}

#[test]
fn stale_fleet_and_server_restart() {
    let now = Instant::now();
    let mut s = Snapshot::default();
    let fleet = |at, up| History {
        t: vec![at],
        live: Some(Fleet {
            uptime_s: Some(up),
            ..Default::default()
        }),
        ..Default::default()
    };
    assert!(s.update(fleet(200., 30.), now).unwrap());
    let later = now + Duration::from_secs(4);
    s.update(fleet(200., 30.), later).unwrap();
    assert_eq!(s.health(later), "STALE");
    s.swaps.push_back(now);
    assert!(s.update(fleet(100., 1.), later).unwrap());
    assert!(s.swaps.is_empty());
    assert_eq!(s.cursor, Some(100.));
    assert_eq!(s.health(later), "IDLE");
}
