use super::*;
use crate::demo;

#[test]
fn overview_includes_both_cards_and_the_entire_six_model_fleet() {
    for (w, h) in [(80, 24), (120, 32), (180, 48)] {
        for (step, health) in [(0, "BUSY"), (13, "WAITING"), (31, "DEGRADED"), (37, "IDLE")] {
            let s = demo::snapshot(step);
            let mut v = View::new(false, false, true);
            v.follow(&s);
            let text = plain(&s, &v, w, h);
            for label in [
                health,
                "GPU 0",
                "GPU 1",
                "Host pinned",
                "glimmer1.5",
                "mistral-nano",
                "qwen-image",
                "qwen3.8",
                "qwen4-uncensored",
                "(least)",
                "TTFT p50",
                "DECODE TOK/S",
            ] {
                assert!(text.contains(label), "{w}x{h}: missing {label}: {text}");
            }
            if step == 13 {
                assert!(text.contains("qwen4 waiting for GPU space"));
            }
            if step == 31 {
                assert!(text.contains("glimmer1.5 failed to load"));
            }
            for label in [
                "Pool background",
                "KV 3",
                "Experts",
                "Prefill",
                "queues 0.3 GiB",
            ] {
                assert!(!text.contains(label), "overview shows {label}: {text}");
            }
            v.details = true;
            let text = plain(&s, &v, w, h);
            for label in ["Pool background", "KV 3", "Experts", "Prefill", "TTFT p50"] {
                assert!(text.contains(label), "{w}x{h}: missing {label}: {text}");
            }
            assert_eq!(text.contains("queues 0.3 GiB"), w >= 120);
        }
    }
}

#[test]
fn pools_and_extra_cards_can_be_inspected_without_changing_selection() {
    let mut s = demo::snapshot(0);
    s.pools.push(Pool {
        id: "second".into(),
        pool: Some(vec!["qwen4".into()]),
        routes_to: Some("qwen4".into()),
    });
    s.fleet.as_mut().unwrap().cards.push(Card {
        card: 2,
        ..Default::default()
    });
    let mut v = View::new(true, true, true);
    v.follow(&s);
    v.details = true;
    v.next_pool(&s);
    v.first_card = 1;
    let screen = plain(&s, &v, 80, 24);
    for text in [
        "Pool second",
        "GPU 2",
        "n/a",
        "TOK/S",
        "134.0",
        "mistral-nano",
    ] {
        assert!(screen.contains(text), "{text}: {screen}");
    }
    v.next_pool(&s);
    assert_eq!(v.pool_index, 0);
}

#[test]
fn least_free_card_is_visible_as_a_cue_even_when_paged_out() {
    let mut s = demo::snapshot(0);
    s.fleet.as_mut().unwrap().cards.extend([
        Card {
            card: 2,
            ..Default::default()
        },
        Card {
            card: 3,
            free_bytes: Some(0),
            vram_bytes: Some(16 << 30),
            ..Default::default()
        },
    ]);
    for ascii in [true, false] {
        let mut v = View::new(ascii, true, true);
        v.follow(&s);
        assert!(plain(&s, &v, 80, 24).contains("Least free: GPU 3 - 0.0 GiB (off-screen)"));
        v.first_card = 2;
        let screen = plain(&s, &v, 80, 24);
        assert!(!screen.contains("off-screen"));
        assert!(
            screen
                .lines()
                .any(|line| line.contains("GPU 3 (least)") && line.contains("0.0"))
        );
        let unknown = screen.lines().find(|line| line.contains("GPU 2")).unwrap();
        assert!(unknown.contains("n/a"));
        assert!(!unknown.contains("0.0"));
    }
}

#[test]
fn paused_is_independent_of_age_and_stale_notice_beats_waiting_reason() {
    let mut s = demo::snapshot(13);
    let mut v = View::new(true, true, true);
    v.follow(&s);
    v.paused = true;
    let fresh = plain(&s, &v, 80, 24);
    assert!(fresh.contains("WAITING") && fresh.contains("PAUSED"));
    s.last = Some(Instant::now() - std::time::Duration::from_secs(4));
    let stale = plain(&s, &v, 80, 24);
    assert!(stale.contains("STALE") && stale.contains("PAUSED"));
    assert!(stale.contains("Showing the last sample, not live data"));
    assert!(!stale.contains("waiting for GPU space"));
    assert!(stale.contains("GPU 0"));
}

#[test]
fn selection_stays_put_across_changes_and_can_follow_again() {
    let nano = demo::snapshot(0);
    let qwen = demo::snapshot(24);
    let mut v = View::new(true, true, true);
    v.follow(&nano);
    assert_eq!(v.selected, "mistral-nano");
    v.select(&nano, 1);
    v.follow(&qwen);
    assert_eq!(v.selected, "qwen-image");
    assert!(plain(&qwen, &v, 80, 24).contains("PINNED VIEW"));
    v.automatic = true;
    v.follow(&qwen);
    assert_eq!(v.selected, "qwen4");
    v.help = true;
    assert!(plain(&qwen, &v, 80, 24).contains("KEYS & METRICS"));
    v.help = false;
    assert!(plain(&qwen, &v, 42, 10).contains("Resize"));
}

#[test]
fn untrusted_labels_cannot_write_terminal_controls() {
    let mut s = demo::snapshot(0);
    let f = s.fleet.as_mut().unwrap();
    f.models[0].id = "\x1b[2J\n\u{202e}東京".into();
    f.cards[0].name = Some("\x07\r\t".into());
    for ascii in [true, false] {
        let mut v = View::new(ascii, true, false);
        v.follow(&s);
        let text = plain(&s, &v, 120, 32);
        assert!(!text.contains(['\x1b', '\r', '\x07', '\t', '\u{202e}']));
        assert_eq!(text.is_ascii(), ascii);
    }
}

#[test]
fn partial_failure_preserves_capacity_but_hides_broken_rates() {
    let mut s = demo::snapshot(0);
    s.details.get_mut("mistral-nano").unwrap().fault = Some(Fault::Timeout);
    let mut v = View::new(true, true, false);
    v.follow(&s);
    let text = plain(&s, &v, 80, 24);
    for label in ["DEGRADED", "GPU 0", "timed out", "unavailable"] {
        assert!(text.contains(label));
    }
    assert!(!text.contains("TTFT p50"));
}
