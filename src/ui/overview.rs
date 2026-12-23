//! The default view keeps workload, capacity, and model identification in one screen.
use super::*;

pub(super) fn least_free(cards: &[Card]) -> Option<(&Card, u64)> {
    cards
        .iter()
        .filter_map(|card| Some((card, card.free_bytes?)))
        .min_by_key(|(card, bytes)| (*bytes, card.card))
}

pub(super) fn append(
    v: &View,
    f: &Fleet,
    s: &Snapshot,
    models: &[&Model],
    lines: &mut Vec<Row>,
    width: usize,
    height: usize,
) {
    let first = v.first_card.min(f.cards.len().saturating_sub(2));
    let cards = &f.cards[first..(first + 2).min(f.cards.len())];
    let spaced = height >= 29;
    if spaced {
        lines.push(Line::default());
    }
    capacity(v, f, cards, first, width, lines);
    if spaced {
        lines.push(Line::default());
    }

    let mut tail = Vec::new();
    v.pool(s, width, &mut tail);
    if let Some(m) = models
        .iter()
        .find(|m| m.id == v.selected)
        .or_else(|| models.first())
    {
        if spaced {
            tail.push(Line::default());
        }
        trends(v, s, m, width, &mut tail);
    }
    // Keep room for two headings, at least one model and the keyboard strip.
    tail.truncate(height.saturating_sub(lines.len() + 4));
    let space = height.saturating_sub(lines.len() + tail.len() + 3).max(1);
    v.model_table(s, models, cards, width, space, lines);
    lines.extend(tail);
}

fn capacity(v: &View, f: &Fleet, cards: &[Card], first: usize, width: usize, lines: &mut Vec<Row>) {
    let least = least_free(&f.cards);
    let least_visible = least.is_some_and(|(card, _)| cards.iter().any(|c| c.card == card.card));
    let page = if f.cards.len() > 2 {
        format!(
            "   GPUs {}-{}/{} (h/l)",
            first + 1,
            first + cards.len(),
            f.cards.len()
        )
    } else {
        String::new()
    };
    lines.push(v.band(
        vec![
            v.span(" CAPACITY", Tone::Memory, true),
            v.span("   GiB / memory held", Tone::Secondary, false),
            v.span(page, Tone::Secondary, false),
        ],
        false,
    ));
    if let Some((card, bytes)) = least.filter(|_| !least_visible) {
        lines.push(Line::from(v.span(
            format!(
                " Least free: GPU {} - {} GiB (off-screen)",
                card.card,
                v.gib(Some(bytes))
            ),
            Tone::Primary,
            true,
        )));
    } else if cards.is_empty() {
        lines.push(Line::from(" No GPUs reported"));
    }

    let id_width = cards
        .iter()
        .map(|c| format!("GPU {} (least)", c.card).len())
        .max()
        .unwrap_or(0)
        .max(14);
    let wide = width >= 108;
    let temp = width >= 72;
    let bar_len = if wide {
        32
    } else if width >= 80 {
        12
    } else {
        6
    };
    let suffix = if wide {
        "    Temp   Power   Mem busy"
    } else if temp {
        "    Temp"
    } else {
        ""
    };
    lines.push(Line::from(v.span(
        format!(
            " {:<id_width$} {:>7}  {:<bar_len$} {:>15} {:>7}{suffix}",
            "Device", "Free", "Memory", "Used / total", "Busy"
        ),
        Tone::Secondary,
        false,
    )));
    for card in cards {
        let is_least = least.is_some_and(|(c, _)| c.card == card.card);
        let id = format!(
            "GPU {}{}",
            card.card,
            if is_least { " (least)" } else { "" }
        );
        let used = card
            .vram_bytes
            .zip(card.free_bytes)
            .and_then(|(total, free)| total.checked_sub(free));
        let bar = v.bar(
            &[(used.unwrap_or(0), v.used_glyph())],
            used.and(card.vram_bytes),
            bar_len,
        );
        let mut readings = format!(
            " {:>6} / {:>6} {:>7}",
            v.gib(used),
            v.gib(card.vram_bytes),
            v.percent(card.busy)
        );
        if temp {
            readings.push_str(&format!(" {:>7}", v.fmt(card.temp_c, "C", 0)));
        }
        if wide {
            readings.push_str(&format!(
                " {:>7} {:>10}",
                v.fmt(card.power_w, "W", 0),
                v.percent(card.mem_busy)
            ));
        }
        lines.push(Line::from(vec![
            v.span(format!(" {id:<id_width$}"), Tone::Primary, is_least),
            v.span(
                format!(" {:>7}  ", v.gib(card.free_bytes)),
                Tone::Memory,
                is_least,
            ),
            bar,
            Span::raw(readings),
        ]));
    }
    if let Some(host) = &f.host {
        let free = host
            .budget_bytes
            .zip(host.held_bytes)
            .and_then(|(cap, held)| cap.checked_sub(held));
        lines.push(Line::from(vec![
            Span::raw(format!(" {:<id_width$}", "Host pinned")),
            v.span(format!(" {:>7}  ", v.gib(free)), Tone::Memory, false),
            v.bar(
                &[(host.held_bytes.unwrap_or(0), v.used_glyph())],
                host.held_bytes.and(host.budget_bytes),
                bar_len,
            ),
            Span::raw(format!(
                " {:>6} / {:>6}",
                v.gib(host.held_bytes),
                v.gib(host.budget_bytes)
            )),
            v.span("  budget", Tone::Secondary, false),
        ]));
    }
}

fn trends(v: &View, s: &Snapshot, m: &Model, width: usize, lines: &mut Vec<Row>) {
    let name = v.span(
        format!(" > {}", v.label(&m.id, width.saturating_sub(50).min(36))),
        Tone::Selection,
        true,
    );
    let Some(d) = s.details.get(&m.id).filter(|d| d.fault.is_none()) else {
        let info = if m.state == "resident" {
            "   Model telemetry unavailable"
        } else {
            "   Trends only while resident"
        };
        lines.push(v.band(vec![name, v.span(info, Tone::Secondary, false)], false));
        return;
    };
    let (n, median) = d.recent();
    let wide = width >= 108;
    let mut header = vec![
        name,
        v.span("   60s / separate scales", Tone::Secondary, false),
        Span::raw(format!("   TTFT p50 {}", v.fmt(median, "s", 2))),
    ];
    if wide {
        header.push(v.span(format!("   {n} completed"), Tone::Secondary, false));
    }
    lines.push(v.band(header, false));
    for (decode, label, tone) in [
        (true, "Decode", Tone::Work),
        (false, "Prefill", Tone::Secondary),
    ] {
        let rate = v.fmt(d.rate(decode), "", 1);
        let chart = v.spark(d, decode, width.saturating_sub(26).min(60));
        lines.push(Line::from(v.span(
            format!(" {label:<8} {rate:>7} tok/s   {chart}"),
            tone,
            false,
        )));
    }
    let t = &d.stats;
    let sample = d.samples.back();
    let mut cache = vec![
        v.span(
            format!(
                " KV {} / {} tokens",
                v.tokens(t.kv_tokens_used),
                v.tokens(t.kv_tokens_total)
            ),
            Tone::Memory,
            false,
        ),
        Span::raw(format!(
            "    Prefix {}    Draft {}",
            v.percent(t.prefix_hit_rate),
            v.percent(sample.and_then(|p| p.accept))
        )),
    ];
    if wide {
        cache.push(v.span(
            format!("    Potential max {} tokens", v.tokens(t.kv_tokens_max)),
            Tone::Secondary,
            false,
        ));
    }
    lines.push(Line::from(cache));
    if wide {
        lines.push(Line::from(format!(
            " Preemptions {} this load    Drops {} tok/s    Last restore {}",
            v.number(t.preemptions),
            v.fmt(sample.and_then(|p| p.drops), "", 0),
            v.fmt(m.last_restore_s, "s", 1)
        )));
    }
}
