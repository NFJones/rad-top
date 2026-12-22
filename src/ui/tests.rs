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
                "HOST",
                "glimmer1.5",
                "mistral-nano",
                "qwen-image",
                "qwen3.8",
                "qwen4-uncensored",
                "Pool background",
                "KV 3",
                "TTFT p50",
                "Experts",
                "Decode",
                "Prefill",
            ] {
                assert!(text.contains(label), "{w}x{h}: missing {label}: {text}");
            }
            if step == 13 {
                assert!(text.contains("qwen4 waiting for GPU space"));
            }
            if step == 31 {
                assert!(text.contains("glimmer1.5 failed to load"));
            }
            if w >= 120 {
                assert!(text.contains("queues 0.3 GiB"));
            }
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
