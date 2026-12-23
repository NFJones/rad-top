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
    lines: &mut Vec<Row>,
    width: usize,
    height: usize,
) {
    let first = v.first_card.min(f.cards.len().saturating_sub(2));
    let cards = &f.cards[first..(first + 2).min(f.cards.len())];
    let least = least_free(&f.cards);
    let least_visible = least.is_some_and(|(card, _)| cards.iter().any(|c| c.card == card.card));

    if height >= 20 && lines.last().is_some_and(|row| row.width() > 0) {
        lines.push(Line::default());
    }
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
    lines.push(Line::from(vec![
        v.span(" CAPACITY", Tone::Primary, true),
        v.span(page, Tone::Secondary, false),
    ]));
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
    let bar_len = if width >= 72 { 10 } else { 6 };
    let usage_width = bar_len + 17;
    lines.push(Line::from(v.span(
        format!(
            " {:<id_width$} {:>8} {:>usage_width$} {:>8}",
            "", "Free GiB", "Used / total GiB", "GPU busy"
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
        lines.push(Line::from(vec![
            v.span(
                format!(" {id:<id_width$} {:>8}  ", v.gib(card.free_bytes)),
                Tone::Primary,
                is_least,
            ),
            bar,
            Span::raw(format!(
                " {:>6} / {:>6} {:>8}",
                v.gib(used),
                v.gib(card.vram_bytes),
                v.percent(card.busy)
            )),
        ]));
    }
    if let Some(host) = &f.host {
        let free = host
            .budget_bytes
            .zip(host.held_bytes)
            .and_then(|(cap, held)| cap.checked_sub(held));
        lines.push(Line::from(v.span(
            format!(
                " {:<id_width$} {:>8}  {:bar_len$} {:>6} / {:>6}",
                "Host pinned",
                v.gib(free),
                "",
                v.gib(host.held_bytes),
                v.gib(host.budget_bytes)
            ),
            Tone::Secondary,
            false,
        )));
    }

    let models: Vec<_> = f.physical().collect();
    let selected = models
        .iter()
        .find(|m| m.id == v.selected)
        .or_else(|| models.first());
    let spaced = height >= 24;
    if spaced {
        lines.push(Line::default());
    }
    // Reserve both table headings, the selected-model summary, and the footer.
    let space = height
        .saturating_sub(lines.len() + 3 + usize::from(selected.is_some()))
        .max(1);
    v.model_table(s, &models, &[], width, space, lines);
    if let Some(m) = selected {
        if spaced && lines.len() + 2 < height - 1 {
            lines.push(Line::default());
        }
        let d = s.details.get(&m.id).filter(|d| d.fault.is_none());
        let summary = match d {
            Some(d) => format!(
                "Decode {}   TTFT p50 {}",
                v.fmt(d.rate(true), " tok/s", 1),
                v.fmt(d.recent().1, "s", 2),
            ),
            None => "Model telemetry unavailable".into(),
        };
        let name_width = width.saturating_sub(13 + summary.len()).clamp(8, 36);
        lines.push(Line::from(vec![
            v.span(" Selected: ", Tone::Primary, true),
            v.span(v.label(&m.id, name_width), Tone::Selection, true),
            v.span(format!("   {summary}"), Tone::Secondary, false),
        ]));
    }
}
