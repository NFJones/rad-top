//! One layout for the interactive terminal, snapshots and deterministic buffer tests.
use crate::telemetry::*;
use ratatui::{
    Frame, Terminal,
    backend::TestBackend,
    layout::Rect,
    style::{Color, Modifier, Style},
    text::{Line, Span},
    widgets::Paragraph,
};
use std::time::Instant;
use unicode_width::UnicodeWidthChar;

#[cfg(test)]
mod tests;

type Row = Line<'static>;
const ACCENT: Color = Color::Cyan;
const MUTED: Color = Color::DarkGray;
const WARN: Color = Color::Yellow;
const GOOD: Color = Color::Green;

pub struct View {
    ascii: bool,
    mono: bool,
    demo: bool,
    pub paused: bool,
    pub help: bool,
    pub automatic: bool,
    selected: String,
    pub first_card: usize,
    pool_index: usize,
}

impl View {
    pub fn new(ascii: bool, mono: bool, demo: bool) -> Self {
        Self {
            ascii,
            mono,
            demo,
            paused: false,
            help: false,
            automatic: true,
            selected: String::new(),
            first_card: 0,
            pool_index: 0,
        }
    }
    pub fn next_pool(&mut self, s: &Snapshot) {
        self.pool_index = (self.pool_index + 1) % s.pools.len().max(1);
    }
    pub fn follow(&mut self, s: &Snapshot) {
        if self.pool_index >= s.pools.len() {
            self.pool_index = 0;
        }
        let Some(f) = &s.fleet else { return };
        if self.automatic || !f.physical().any(|m| m.id == self.selected) {
            let best = f.physical().min_by_key(|m| {
                (
                    if m.in_flight.unwrap_or(0) > 0 {
                        0
                    } else if m.state == "resident" {
                        1
                    } else if m.waiting.unwrap_or(0) > 0 {
                        2
                    } else if m.state == "failed" {
                        3
                    } else {
                        4
                    },
                    m.id != self.selected,
                )
            });
            self.selected = best.map(|m| m.id.clone()).unwrap_or_default();
        }
        if self.first_card >= f.cards.len() {
            self.first_card = 0;
        }
    }
    pub fn select(&mut self, s: &Snapshot, delta: isize) {
        let Some(f) = &s.fleet else { return };
        let models: Vec<_> = f.physical().collect();
        if models.is_empty() {
            return;
        }
        let pos = models
            .iter()
            .position(|m| m.id == self.selected)
            .unwrap_or(0);
        let idx = (pos as isize + delta).rem_euclid(models.len() as isize) as usize;
        self.selected = models[idx].id.clone();
        self.automatic = false;
    }
    fn span(&self, text: impl Into<String>, color: Color, strong: bool) -> Span<'static> {
        let mut st = Style::default();
        if !self.mono {
            st = st.fg(color);
        }
        if strong {
            st = st.add_modifier(Modifier::BOLD);
        }
        Span::styled(text.into(), st)
    }
    fn dash(&self) -> &'static str {
        if self.ascii { "-" } else { "—" }
    }
    fn fmt(&self, n: Rate, unit: &str, prec: usize) -> String {
        n.filter(|v| v.is_finite() && *v >= 0.)
            .map(|v| format!("{v:.prec$}{unit}"))
            .unwrap_or_else(|| self.dash().into())
    }
    fn gib(&self, v: Bytes) -> String {
        self.fmt(v.map(|n| n as f64 / 1073741824.), "", 1)
    }
    fn percent(&self, v: Rate) -> String {
        self.fmt(v.filter(|n| *n <= 1.).map(|n| n * 100.), "%", 0)
    }
    fn number(&self, n: Option<u64>) -> String {
        n.map(|v| v.to_string())
            .unwrap_or_else(|| self.dash().into())
    }
    fn tokens(&self, n: Option<u64>) -> String {
        match n {
            Some(v) if v >= 1000 => format!("{:.1}k", v as f64 / 1000.),
            _ => self.number(n),
        }
    }
    /// Never pass terminal controls or direction overrides through from an endpoint.
    fn label(&self, s: &str, width: usize) -> String {
        let mut out = String::new();
        let mut total = 0;
        for c in s.chars().take(width + 1) {
            let c =
                if c.is_control() || c.width().unwrap_or(0) == 0 || (self.ascii && !c.is_ascii()) {
                    '?'
                } else {
                    c
                };
            let w = c.width().unwrap_or(1);
            if total + w > width {
                if total == width {
                    out.pop();
                }
                out.push(if self.ascii { '~' } else { '…' });
                break;
            }
            total += w;
            out.push(c);
        }
        out
    }
    fn section(&self, name: &str, info: &str, width: usize) -> Row {
        let title = format!(" {name}  ");
        let fill = width.saturating_sub(title.len() + info.len() + 3);
        Line::from(vec![
            self.span(title, ACCENT, true),
            self.span(
                if self.ascii { "-" } else { "─" }.repeat(fill),
                MUTED,
                false,
            ),
            self.span(format!("  {info}"), Color::Gray, false),
        ])
    }
    fn notice(&self, s: &Snapshot, now: Instant) -> Row {
        let warning = |text: String| Line::from(self.span(format!(" ! {text}"), WARN, true));
        if let Some(e) = s.fault {
            return warning(e.message());
        }
        let Some(f) = &s.fleet else {
            return Line::from("   Connecting to Radiance...");
        };
        if let Some(m) = f.physical().find(|m| m.state == "failed") {
            return warning(format!("{} failed to load", self.label(&m.id, 35)));
        }
        if let Some(m) = f
            .physical()
            .find(|m| m.waiting.unwrap_or(0) > 0 || m.state == "waiting")
        {
            let reason = m
                .waiting_for
                .as_deref()
                .filter(|t| !t.is_empty())
                .map(|v| format!(" for {}", self.label(v, 38)))
                .unwrap_or_default();
            return warning(format!("{} waiting{reason}", self.label(&m.id, 30)));
        }
        if let Some(e) = s.pool_fault {
            return warning(format!("Pool discovery: {}", e.message()));
        }
        for (id, d) in &s.details {
            if let Some(e) = d.fault {
                return warning(format!("{}: {}", self.label(id, 24), e.message()));
            }
            if d.preempted
                .is_some_and(|t| now.duration_since(t).as_secs() < 60)
            {
                return warning(format!(
                    "{} preempted work in the past minute",
                    self.label(id, 32)
                ));
            }
        }
        if s.swaps.len() >= 2 {
            return warning(format!(
                "{} model parking, unload or restore changes in 60s",
                s.swaps.len()
            ));
        }
        if let Some(m) = f
            .physical()
            .find(|m| matches!(m.state.as_str(), "closing" | "loading"))
        {
            return Line::from(self.span(
                format!("   {} {}", self.label(&m.id, 40), m.state),
                ACCENT,
                true,
            ));
        }
        if let Some(c) = f
            .cards
            .iter()
            .filter_map(|c| Some((c.card, c.free_bytes?)))
            .min_by_key(|v| v.1)
        {
            return Line::from(format!(
                "   Tightest GPU headroom: {:.2} GiB on GPU {}  |  {} model changes in 60s",
                c.1 as f64 / 1073741824.,
                c.0,
                s.swaps.len()
            ));
        }
        Line::from("   No GPU headroom reported")
    }
    fn bar(&self, parts: &[(u64, Color)], total: Bytes, len: usize) -> Vec<Span<'static>> {
        let mut spans = vec![];
        let mut sum = 0u64;
        let mut pos = 0;
        if total.is_none_or(|n| n == 0) {
            return vec![self.span(format!("{:^len$}", "n/a"), MUTED, false)];
        }
        if let Some(cap) = total.filter(|v| *v > 0) {
            for (bytes, color) in parts {
                sum = sum.saturating_add(*bytes).min(cap);
                let to = (sum as f64 / cap as f64 * len as f64).round() as usize;
                spans.push(self.span(
                    if self.ascii { "#" } else { "█" }.repeat(to - pos),
                    *color,
                    false,
                ));
                pos = to;
            }
        }
        spans.push(self.span(
            if self.ascii { "." } else { "░" }.repeat(len - pos),
            MUTED,
            false,
        ));
        spans
    }
    fn capacity(&self, f: &Fleet, cards: &[Card], wide: bool, width: usize, rows: &mut Vec<Row>) {
        let len = if wide {
            width.saturating_sub(87).clamp(11, 38)
        } else {
            10
        };
        for card in cards {
            let ledger = f.ledger(card);
            let used = card
                .vram_bytes
                .zip(card.free_bytes)
                .and_then(|(a, b)| a.checked_sub(b));
            let mut line = vec![self.span(format!(" GPU {:<2} ", card.card), Color::White, true)];
            let (models, queues, other) = ledger.unwrap_or((0, 0, used.unwrap_or(0)));
            line.extend(self.bar(
                &[(models, ACCENT), (queues, WARN), (other, Color::Blue)],
                used.and(card.vram_bytes),
                len,
            ));
            line.push(self.span(
                format!(
                    " {:>5}/{:>5} GiB  {:>5} free",
                    self.gib(used),
                    self.gib(card.vram_bytes),
                    self.gib(card.free_bytes)
                ),
                Color::White,
                false,
            ));
            line.push(self.span(format!("  {:>4} busy", self.percent(card.busy)), GOOD, true));
            if wide {
                line.push(Span::raw(format!(
                    "  {:>4} mem",
                    self.percent(card.mem_busy)
                )));
            }
            line.push(Span::raw(format!(
                "  {:>4}  {:>4}",
                self.fmt(card.power_w, "W", 0),
                self.fmt(card.temp_c, "C", 0)
            )));
            rows.push(Line::from(line));
            if wide {
                let name = self.label(card.name.as_deref().unwrap_or("Accelerator"), 30);
                let text = if ledger.is_some() {
                    format!(
                        "        {name}   models {} GiB   queues {} GiB   other {} GiB",
                        self.gib(Some(models)),
                        self.gib(card.queue_bytes.map(|_| queues)),
                        self.gib(Some(other))
                    )
                } else {
                    format!("        {name}   Breakdown unavailable")
                };
                rows.push(Line::from(self.span(text, Color::Gray, false)));
            }
        }
        let held = f.host.as_ref().and_then(|h| h.held_bytes);
        let limit = f.host.as_ref().and_then(|h| h.budget_bytes);
        let mut host = vec![self.span(" HOST   ", Color::White, true)];
        host.extend(self.bar(&[(held.unwrap_or(0), Color::Magenta)], held.and(limit), len));
        let free = limit.zip(held).and_then(|(a, b)| a.checked_sub(b));
        host.push(Span::raw(format!(
            " {:>5}/{:>5} GiB  {:>5} free   Radiance pinned budget",
            self.gib(held),
            self.gib(limit),
            self.gib(free)
        )));
        rows.push(Line::from(host));
    }
    fn spark(&self, d: &Detail, decode: bool, width: usize) -> String {
        let Some(end) = d.cursor() else {
            return self.dash().into();
        };
        let mut buckets = vec![None::<f64>; width];
        for p in &d.samples {
            let ago = ((end - p.at) * width as f64 / 60.) as usize;
            if ago >= width {
                continue;
            }
            if let Some(rate) = if decode { p.decode } else { p.prefill } {
                let b = &mut buckets[width - 1 - ago];
                *b = Some(b.unwrap_or(0.).max(rate));
            }
        }
        let max = buckets.iter().flatten().copied().fold(1., f64::max);
        let glyphs: Vec<_> = if self.ascii {
            ".:-=+*#@"
        } else {
            "▁▂▃▄▅▆▇█"
        }
        .chars()
        .collect();
        buckets
            .into_iter()
            .map(|v| v.map_or(' ', |x| glyphs[((x / max) * 7.).round() as usize]))
            .collect()
    }
    fn details(&self, s: &Snapshot, m: &Model, wide: bool, width: usize, rows: &mut Vec<Row>) {
        rows.push(self.section(
            &self.label(&m.id, 36),
            if self.automatic {
                "AUTO  /  60s"
            } else {
                "PINNED VIEW  /  60s"
            },
            width,
        ));
        let Some(d) = s.details.get(&m.id) else {
            rows.push(Line::from(format!(
                " {}   Loads {}   Parks {}   Restores {}   Unloads {}",
                self.label(&m.state, 14),
                self.number(m.loads),
                self.number(m.parks),
                self.number(m.restores),
                self.number(m.unloads)
            )));
            rows.push(Line::from(format!(
                " Last load {}   Last restore {}   Detail sampling only while resident",
                self.fmt(m.load_s, "s", 1),
                self.fmt(m.last_restore_s, "s", 1)
            )));
            return;
        };
        if let Some(e) = d.fault {
            rows.push(Line::from(self.span(
                format!(" {}", e.message()),
                WARN,
                true,
            )));
            return;
        }
        let t = &d.stats;
        let mut chart = vec![];
        for (decode, name, color) in [(true, "Decode", GOOD), (false, "Prefill", ACCENT)] {
            chart.push(self.span(
                format!(
                    " {name} {}",
                    self.spark(d, decode, if wide { 22 } else { 10 })
                ),
                color,
                true,
            ));
            chart.push(Span::raw(format!(
                " {:>7} tok/s  ",
                self.fmt(d.rate(decode), "", 1)
            )));
        }
        rows.push(Line::from(chart));
        let a = d.samples.back().and_then(|p| p.accept);
        rows.push(Line::from(format!(
            " KV {} / {} now, {} max   Prefix {}   Draft {}",
            self.tokens(t.kv_tokens_used),
            self.tokens(t.kv_tokens_total),
            self.tokens(t.kv_tokens_max),
            self.percent(t.prefix_hit_rate),
            self.percent(a)
        )));
        let (n, median) = d.recent();
        rows.push(Line::from(format!(
            " TTFT p50 {}   {n} completed   Preemptions {}   Drops {} tok/s",
            self.fmt(median, "s", 2),
            self.number(t.preemptions),
            self.fmt(d.samples.back().and_then(|p| p.drops), "", 0)
        )));
        if let Some(ex) = &t.experts {
            let parts: Vec<_> = ex
                .tiers
                .iter()
                .take(6)
                .map(|v| format!("{} {}", self.label(&v.name, 12), v.units))
                .collect();
            if !parts.is_empty() {
                rows.push(Line::from(format!(" Experts   {}", parts.join("   "))));
            }
        }
        if wide {
            rows.push(Line::from(format!(
                " Loads {}   Parks {}   Restores {}   Unloads {}   Last load {}   Last restore {}",
                self.number(m.loads),
                self.number(m.parks),
                self.number(m.restores),
                self.number(m.unloads),
                self.fmt(m.load_s, "s", 1),
                self.fmt(m.last_restore_s, "s", 1)
            )));
        }
    }
}

fn phase<'a>(m: &'a Model, d: Option<&Detail>) -> &'a str {
    if m.state == "resident"
        && let Some(d) = d
    {
        if d.fault.is_some() {
            return "unavailable";
        }
        match d.stats.step_open_phase {
            Some(0) => return "prefill",
            Some(1) => return "decode",
            Some(2) => return "mixed",
            _ => (),
        }
    }
    &m.state
}

fn rows(s: &Snapshot, v: &View, width: usize, height: usize) -> Vec<Row> {
    let now = Instant::now();
    let status = s.health(now);
    let wide = width >= 100 && height >= 29;
    let color = match status {
        "IDLE" | "BUSY" => GOOD,
        "OFFLINE" | "AUTH REQUIRED" => Color::Red,
        _ => WARN,
    };
    let age = s
        .last
        .map(|t| format!("{:.1}s ago", now.duration_since(t).as_secs_f32()))
        .unwrap_or_default();
    let mut title = vec![
        v.span(" rad-top ", ACCENT, true),
        v.span(format!(" {status} "), color, true),
    ];
    if v.demo {
        title.push(v.span(" DEMO ", Color::Magenta, true));
    }
    if v.paused {
        title.push(v.span(" PAUSED ", WARN, true));
    }
    if let Some(f) = &s.fleet {
        let up = f
            .uptime_s
            .map(|x| format!("up {}h {:02}m", x as u64 / 3600, x as u64 / 60 % 60))
            .unwrap_or_default();
        title.push(Span::raw(format!(
            "  Radiance {}   {up}   {age}",
            v.label(&f.version, 18)
        )));
    }
    let mut lines = vec![Line::from(title)];
    if width < 62 || height < 15 {
        lines.push(Line::from(" Resize to 80x24 for the overview. q quits."));
        return lines;
    }
    if v.help {
        lines.push(v.section("KEYS & METRICS", "? or Esc closes", width));
        lines.push(Line::from(" p               Cycle through virtual pools"));
        for text in [
            " j/k or arrows   Select a model without changing the server",
            " a               Follow the active model again",
            " h/l             Move across GPU columns",
            " Space           Pause/resume polling   r  Read once / retry",
            " q or Ctrl-C     Quit and restore the terminal",
            "",
            " GPU: models + queues + other (driver and buffers) + free.",
            " Host is Radiance's pinned budget, not total system RAM.",
            " KV: used / currently available capacity, then potential max.",
            " TTFT: median first-token latency of recent completions.",
            " Draft: accepted fraction. Prefix: prompt token hit rate.",
            " Charts: 60-second peak buckets, scaled independently.",
            " Missing data is not zero. Stale values are not live.",
        ] {
            lines.push(Line::from(text));
        }
        return lines;
    }
    let Some(f) = s.fleet.as_ref() else {
        lines.push(v.notice(s, now));
        return lines;
    };
    let models: Vec<_> = f.physical().collect();
    let count = |state: &str| models.iter().filter(|m| m.state == state).count();
    let sum = |get: fn(&Model) -> Option<u64>| {
        models.iter().try_fold(0u64, |n, m| n.checked_add(get(m)?))
    };
    lines.push(Line::from(format!(
        " {} active   {} waiting   {} resident   {} parked   {} cold   {} failed",
        v.number(sum(|m| m.in_flight)),
        v.number(sum(|m| m.waiting)),
        count("resident"),
        count("parked"),
        count("cold"),
        count("failed")
    )));
    lines.push(v.notice(s, now));
    let first = v.first_card.min(f.cards.len().saturating_sub(2));
    let cards = &f.cards[first..(first + 2).min(f.cards.len())];
    let card_title = if f.cards.len() > 2 {
        format!(
            "GPU {}-{} of {}  h/l",
            first + 1,
            first + cards.len(),
            f.cards.len()
        )
    } else {
        "used / total    headroom".into()
    };
    lines.push(v.section("CAPACITY", &card_title, width));
    v.capacity(f, cards, wide, width, &mut lines);
    let selected = models.iter().position(|m| m.id == v.selected).unwrap_or(0);
    let space = height
        .saturating_sub(lines.len() + if wide { 11 } else { 9 })
        .max(1);
    let start = (selected.saturating_sub(space / 2)).min(models.len().saturating_sub(space));
    let end = (start + space).min(models.len());
    let title = if models.len() > space {
        format!("MODELS {}-{end}/{}", start + 1, models.len())
    } else {
        "MODELS".into()
    };
    lines.push(v.section(&title, "memory in GiB", width));
    let name_width = width.saturating_sub(60).clamp(12, 44);
    let mut heading = format!("   {:<name_width$} {:<11}", "MODEL", "STATE");
    for c in cards {
        heading.push_str(&format!(" {:>6}", format!("GPU{}", c.card)));
    }
    heading.push_str(&format!(
        " {:>6} {:>8} {:>5} {:>7}",
        "HOST", "ACTIVE", "WAIT", "TOK/S"
    ));
    lines.push(Line::from(v.span(heading, Color::Gray, true)));
    for m in &models[start..end] {
        let marked = m.id == v.selected;
        let d = s.details.get(&m.id);
        let mark = if !marked {
            " "
        } else if v.ascii {
            ">"
        } else {
            "›"
        };
        let mut line = vec![v.span(format!(" {mark} "), ACCENT, true)];
        let name = Span::raw(v.label(&m.id, name_width));
        let gap = name_width.saturating_sub(name.width());
        line.push(v.span(
            format!("{}{} ", name.content, " ".repeat(gap)),
            if marked { ACCENT } else { Color::White },
            marked,
        ));
        let shade = match m.state.as_str() {
            "resident" => GOOD,
            "failed" => Color::Red,
            "cold" => MUTED,
            _ => WARN,
        };
        line.push(v.span(format!("{:<11}", v.label(phase(m, d), 11)), shade, marked));
        for c in cards {
            line.push(Span::raw(format!(" {:>6}", v.gib(m.on_card(c.card)))));
        }
        let mut active = v.number(m.in_flight);
        if let Some(max) = m
            .max_in_flight
            .or(m.max_num_seqs)
            .or_else(|| d.and_then(|x| x.stats.max_num_seqs))
        {
            active.push_str(&format!("/{max}"));
        }
        line.push(Span::raw(format!(
            " {:>6} {:>8} {:>5} {:>7}",
            v.gib(m.host()),
            active,
            v.number(m.waiting),
            v.fmt(d.and_then(|x| x.rate(true)), "", 1)
        )));
        let row = Line::from(line);
        lines.push(if marked {
            row.style(Style::default().add_modifier(Modifier::REVERSED))
        } else {
            row
        });
    }
    if models.is_empty() {
        lines.push(Line::from(" No models configured"));
    }
    if let Some(p) = s.pools.get(v.pool_index) {
        let members = p
            .pool
            .iter()
            .flatten()
            .map(|n| v.label(n, 24))
            .take(6)
            .collect::<Vec<_>>()
            .join(" / ");
        let extra = if s.pools.len() > 1 {
            format!(" ({}/{} p)", v.pool_index + 1, s.pools.len())
        } else {
            String::new()
        };
        lines.push(Line::from(v.span(
            format!(
                " Pool {}{} -> {}   [{}]",
                v.label(&p.id, 22),
                extra,
                v.label(p.routes_to.as_deref().unwrap_or(v.dash()), 24),
                members
            ),
            Color::Magenta,
            false,
        )));
    }
    if let Some(m) = models.get(selected) {
        v.details(s, m, wide, width, &mut lines);
    }
    lines
}

pub fn draw(frame: &mut Frame, s: &Snapshot, v: &View) {
    let area = frame.area();
    let height = area.height as usize;
    if height == 0 || area.width == 0 {
        return;
    }
    let content = rows(s, v, area.width as usize, height);
    frame.render_widget(
        Paragraph::new(content),
        Rect {
            height: area.height - 1,
            ..area
        },
    );
    let keys = if v.help {
        " ? / Esc close   q quit"
    } else if area.width < 80 {
        " q quit   ? help"
    } else {
        " j/k select  a auto  h/l GPU  p pool  Space pause  r refresh  ? help  q quit"
    };
    frame.render_widget(
        Line::from(v.span(keys, ACCENT, true)),
        Rect::new(area.x, area.bottom() - 1, area.width, 1),
    );
}

pub fn plain(s: &Snapshot, v: &View, width: u16, height: u16) -> String {
    // TestBackend has an uninhabited error type: neither operation performs I/O.
    let Ok(mut term) = Terminal::new(TestBackend::new(width, height));
    let Ok(_) = term.draw(|f| draw(f, s, v));
    let mut text = String::new();
    for y in 0..height {
        let mut row = String::new();
        let mut skip = 0;
        for x in 0..width {
            if skip > 0 {
                skip -= 1;
                continue;
            }
            let symbol = term.backend().buffer()[(x, y)].symbol();
            skip = unicode_width::UnicodeWidthStr::width(symbol).saturating_sub(1);
            row.push_str(symbol);
        }
        if !row.trim().is_empty() && y + 1 < height {
            text.push_str(row.trim_end());
            text.push('\n');
        }
    }
    text.trim_end().to_owned()
}
