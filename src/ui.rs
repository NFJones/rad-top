//! One layout for the interactive terminal, snapshots and deterministic buffer tests.
use crate::telemetry::*;
use ratatui::{
    Frame, Terminal,
    backend::TestBackend,
    layout::Rect,
    style::{Color, Modifier, Style},
    text::{Line, Span},
    widgets::Block,
};
use std::time::Instant;
use unicode_width::UnicodeWidthChar;

mod overview;
#[cfg(test)]
mod tests;

type Row = Line<'static>;

#[derive(Clone, Copy, Default, clap::ValueEnum)]
pub enum Theme {
    #[default]
    Terminal,
    Dark,
    Light,
}

#[derive(Clone, Copy)]
enum Tone {
    Primary,
    Secondary,
    Memory,
    Work,
    Selection,
    Warning,
    Failure,
}

const fn rgb(hex: u32) -> Color {
    Color::Rgb((hex >> 16) as u8, (hex >> 8) as u8, hex as u8)
}

impl Theme {
    fn foreground(self, tone: Tone) -> Option<Color> {
        use Tone::*;
        match self {
            Self::Terminal => match tone {
                Primary => None,
                Secondary => Some(Color::Indexed(246)),
                Memory => Some(Color::LightCyan),
                Work => Some(Color::LightGreen),
                Selection => Some(Color::LightMagenta),
                Warning => Some(Color::Yellow),
                Failure => Some(Color::LightRed),
            },
            Self::Dark => Some(rgb(match tone {
                Primary => 0xedf4fb,
                Secondary => 0x9fb2c7,
                Memory => 0x7dc2ff,
                Work => 0x5de2b2,
                Selection => 0xc7abff,
                Warning => 0xffd080,
                Failure => 0xff8c91,
            })),
            Self::Light => Some(rgb(match tone {
                Primary => 0x192739,
                Secondary => 0x455973,
                Memory => 0x005e96,
                Work => 0x00664c,
                Selection => 0x6841aa,
                Warning => 0x864800,
                Failure => 0xac2336,
            })),
        }
    }

    fn background(self) -> Option<Color> {
        match self {
            Self::Terminal => None,
            Self::Dark => Some(rgb(0x101720)),
            Self::Light => Some(rgb(0xf6f8fc)),
        }
    }
}

pub struct View {
    ascii: bool,
    mono: bool,
    demo: bool,
    pub paused: bool,
    pub help: bool,
    pub details: bool,
    pub theme: Theme,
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
            details: false,
            theme: Theme::default(),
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
    fn style(&self, tone: Tone, strong: bool) -> Style {
        let mut st = Style::default();
        if !self.mono
            && let Some(color) = self.theme.foreground(tone)
        {
            st = st.fg(color);
        }
        if strong {
            st = st.add_modifier(Modifier::BOLD);
        }
        st
    }
    fn span(&self, text: impl Into<String>, tone: Tone, strong: bool) -> Span<'static> {
        Span::styled(text.into(), self.style(tone, strong))
    }
    fn band(&self, spans: Vec<Span<'static>>, selected: bool) -> Row {
        let row = Line::from(spans);
        if self.mono {
            return row;
        }
        let style = match self.theme {
            Theme::Terminal => Style::default()
                .fg(Color::White)
                .bg(Color::Indexed(if selected { 24 } else { 234 })),
            Theme::Dark => Style::default().bg(rgb(if selected { 0x1c3046 } else { 0x192737 })),
            Theme::Light => Style::default().bg(rgb(if selected { 0xdceafa } else { 0xe9eef7 })),
        };
        row.style(style)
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
            self.span(title, Tone::Primary, true),
            self.span(
                if self.ascii { "-" } else { "─" }.repeat(fill),
                Tone::Secondary,
                false,
            ),
            self.span(format!("  {info}"), Tone::Secondary, false),
        ])
    }
    fn notice(&self, s: &Snapshot, now: Instant, status: &str) -> Row {
        let warning =
            |text: String| Line::from(self.span(format!(" ! {text}"), Tone::Warning, true));
        if let Some(e) = s.fault {
            return Line::from(self.span(format!(" ! {}", e.message()), health_tone(status), true));
        }
        let Some(f) = &s.fleet else {
            return Line::from("   Connecting to Radiance...");
        };
        if status == "STALE" {
            return warning("Showing the last sample, not live data".into());
        }
        if let Some(m) = f.physical().find(|m| m.state == "failed") {
            return Line::from(self.span(
                format!(" ! {} failed to load", self.label(&m.id, 35)),
                Tone::Failure,
                true,
            ));
        }
        if let Some(e) = s.pool_fault {
            return warning(format!("Pool discovery: {}", e.message()));
        }
        if let Some((id, e)) = s
            .details
            .iter()
            .find_map(|(id, d)| d.fault.map(|e| (id, e)))
        {
            return warning(format!("{}: {}", self.label(id, 24), e.message()));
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
        for (id, d) in &s.details {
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
                Tone::Primary,
                true,
            ));
        }
        let Some((card, bytes)) = overview::least_free(&f.cards) else {
            return Line::from(" No GPU headroom reported");
        };
        Line::from(vec![
            self.span(" Least free: ", Tone::Memory, true),
            Span::raw(format!("GPU {} - {} GiB", card.card, self.gib(Some(bytes)))),
            self.span(
                format!("    {} model changes in 60s", s.swaps.len()),
                Tone::Secondary,
                false,
            ),
        ])
    }
    fn bar(&self, parts: &[(u64, &str)], total: Bytes, len: usize) -> Span<'static> {
        let mut bar = String::new();
        let mut sum = 0u64;
        let mut pos = 0;
        if total.is_none_or(|n| n == 0) {
            return self.span(format!("{:^len$}", "n/a"), Tone::Secondary, false);
        }
        if let Some(cap) = total.filter(|v| *v > 0) {
            for (bytes, glyph) in parts {
                sum = sum.saturating_add(*bytes).min(cap);
                let to = (sum as f64 / cap as f64 * len as f64).round() as usize;
                bar.push_str(&glyph.repeat(to - pos));
                pos = to;
            }
        }
        bar.push_str(&if self.ascii { "." } else { "░" }.repeat(len - pos));
        self.span(bar, Tone::Memory, false)
    }
    fn used_glyph(&self) -> &'static str {
        if self.ascii { "#" } else { "█" }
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
            let mut line = vec![self.span(format!(" GPU {:<2} ", card.card), Tone::Primary, true)];
            let (models, queues, other) = ledger.unwrap_or((0, 0, used.unwrap_or(0)));
            let fill = [(used.unwrap_or(0), self.used_glyph())];
            let split = if self.ascii {
                [(models, "#"), (queues, "+"), (other, "=")]
            } else {
                [(models, "█"), (queues, "▓"), (other, "▒")]
            };
            let parts = if wide && ledger.is_some() {
                &split[..]
            } else {
                &fill[..]
            };
            line.push(self.bar(parts, used.and(card.vram_bytes), len));
            line.push(self.span(
                format!(
                    " {:>5}/{:>5} GiB  {:>5} free",
                    self.gib(used),
                    self.gib(card.vram_bytes),
                    self.gib(card.free_bytes)
                ),
                Tone::Primary,
                false,
            ));
            line.push(self.span(
                format!("  {:>4} busy", self.percent(card.busy)),
                Tone::Secondary,
                false,
            ));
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
                rows.push(Line::from(self.span(text, Tone::Secondary, false)));
            }
        }
        let held = f.host.as_ref().and_then(|h| h.held_bytes);
        let limit = f.host.as_ref().and_then(|h| h.budget_bytes);
        let mut host = vec![self.span(" HOST   ", Tone::Primary, true)];
        host.push(self.bar(
            &[(held.unwrap_or(0), self.used_glyph())],
            held.and(limit),
            len,
        ));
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
                Tone::Warning,
                true,
            )));
            return;
        }
        let t = &d.stats;
        let mut chart = vec![];
        for (decode, name) in [(true, "Decode"), (false, "Prefill")] {
            chart.push(self.span(
                format!(
                    " {name} {}",
                    self.spark(d, decode, if wide { 22 } else { 10 })
                ),
                Tone::Secondary,
                false,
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

fn health_tone(status: &str) -> Tone {
    match status {
        "OFFLINE" | "AUTH REQUIRED" => Tone::Failure,
        "STALE" | "DEGRADED" | "WAITING" => Tone::Warning,
        "BUSY" => Tone::Work,
        _ => Tone::Primary,
    }
}

fn rows(s: &Snapshot, v: &View, width: usize, height: usize) -> Vec<Row> {
    let now = Instant::now();
    let status = s.health(now);
    let wide = width >= 100 && height >= 29;
    let mut title = vec![
        v.span(" rad-top ", Tone::Primary, true),
        v.span(format!(" {status} "), health_tone(status), true),
    ];
    if v.demo {
        title.push(v.span(" DEMO ", Tone::Selection, true));
    }
    if v.paused {
        title.push(v.span(" PAUSED ", Tone::Primary, true));
    }
    if let Some(t) = s.last {
        let age = now.duration_since(t).as_secs_f32();
        title.push(v.span(format!("  sample {age:.1}s ago"), Tone::Secondary, false));
    }
    if (v.details || width >= 108)
        && let Some(f) = &s.fleet
    {
        let up = f
            .uptime_s
            .map(|x| format!("up {}h {:02}m", x as u64 / 3600, x as u64 / 60 % 60))
            .unwrap_or_default();
        title.push(v.span(
            format!("  Radiance {}   {up}", v.label(&f.version, 18)),
            Tone::Secondary,
            false,
        ));
    }
    let mut lines = vec![v.band(title, false)];
    if width < 62 || height < 15 {
        lines.push(Line::from(" Resize to 80x24 for the overview. q quits."));
        return lines;
    }
    if v.help {
        lines.push(v.section("KEYS & METRICS", "? or Esc closes", width));
        for text in [
            " j/k or arrows   Select a model without changing the server",
            " a               Follow the active model again",
            " d / Esc         Toggle diagnostics / return to overview",
            " h/l             Move across GPUs   p  Inspect/cycle pools",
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
        lines.push(v.notice(s, now, status));
        return lines;
    };
    let models: Vec<_> = f.physical().collect();
    let count = |state: &str| models.iter().filter(|m| m.state == state).count();
    let sum = |get: fn(&Model) -> Option<u64>| {
        models.iter().try_fold(0u64, |n, m| n.checked_add(get(m)?))
    };
    let active = sum(|m| m.in_flight);
    let waiting = sum(|m| m.waiting);
    let failed = count("failed");
    let mut work = vec![
        v.span(
            format!(" {} active   ", v.number(active)),
            if active.is_some_and(|n| n > 0) {
                Tone::Work
            } else {
                Tone::Secondary
            },
            true,
        ),
        v.span(
            format!("{} waiting", v.number(waiting)),
            if waiting.is_some_and(|n| n > 0) {
                Tone::Warning
            } else {
                Tone::Secondary
            },
            true,
        ),
        Span::raw(format!("   {} resident", count("resident"))),
        v.span(
            format!("   {} parked", count("parked")),
            Tone::Selection,
            false,
        ),
        v.span(format!("   {} cold", count("cold")), Tone::Secondary, false),
        v.span(
            format!("   {failed} failed"),
            if failed > 0 {
                Tone::Failure
            } else {
                Tone::Secondary
            },
            failed > 0,
        ),
    ];
    if !v.details
        && width >= 108
        && let Some(rate) = s.details.get(&v.selected).and_then(|d| d.rate(true))
    {
        let text = format!("    {rate:.1} tok/s decode: ");
        let room = width.saturating_sub(work.iter().map(Span::width).sum::<usize>() + text.len());
        if room >= 8 {
            work.push(v.span(text, Tone::Work, true));
            work.push(Span::raw(v.label(&v.selected, room)));
        }
    }
    lines.push(Line::from(work));
    lines.push(v.notice(s, now, status));
    if !v.details {
        overview::append(v, f, s, &models, &mut lines, width, height);
        return lines;
    }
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
    let mut tail = Vec::new();
    let selected = models.iter().position(|m| m.id == v.selected).unwrap_or(0);
    v.pool(s, width, &mut tail);
    if let Some(m) = models.get(selected) {
        v.details(s, m, wide, width, &mut tail);
    }
    // Leave space for both table headings, a selected row, and the footer.
    tail.truncate(height.saturating_sub(lines.len() + 4));
    let space = height.saturating_sub(lines.len() + tail.len() + 3).max(1);
    v.model_table(s, &models, cards, width, space, &mut lines);
    lines.extend(tail);
    lines
}

impl View {
    fn model_table(
        &self,
        s: &Snapshot,
        models: &[&Model],
        cards: &[Card],
        width: usize,
        space: usize,
        lines: &mut Vec<Row>,
    ) {
        let selected = models
            .iter()
            .position(|m| m.id == self.selected)
            .unwrap_or(0);
        let start = selected
            .saturating_sub(space / 2)
            .min(models.len().saturating_sub(space));
        let end = start.saturating_add(space).min(models.len());
        let title = if models.len() > space {
            format!("MODELS {}-{end}/{}", start + 1, models.len())
        } else {
            "MODELS".into()
        };
        let memory = self.details || width >= 76;
        let latency = !self.details && width >= 108;
        let mut section = vec![
            self.span(format!(" {title}"), Tone::Primary, true),
            self.span(
                format!("  {} physical", models.len()),
                Tone::Secondary,
                false,
            ),
        ];
        if memory {
            section.push(self.span("  memory in GiB", Tone::Memory, false));
        }
        if !self.details {
            let mode = if self.automatic {
                "   AUTO: following active work"
            } else {
                "   PINNED VIEW"
            };
            section.push(self.span(mode, Tone::Selection, false));
        }
        lines.push(self.band(section, false));
        if models.is_empty() {
            lines.push(Line::from(" No models configured"));
            return;
        }
        let cards = if memory { cards } else { &[] };
        let card_widths: Vec<_> = cards
            .iter()
            .map(|c| 6.max(format!("GPU{}", c.card).len()))
            .collect();
        let mem_width = if memory {
            7 + card_widths.iter().map(|w| w + 1).sum::<usize>()
        } else {
            0
        };
        // Marker and name gap, state, active, wait, rate, then optional holdings and latency.
        let name_width = width
            .saturating_sub(38 + mem_width + if latency { 11 } else { 0 })
            .clamp(5, if self.details { 44 } else { 36 });
        let mut heading = vec![self.span(
            format!("   {:<name_width$} {:<11}", "MODEL", "STATE"),
            Tone::Secondary,
            true,
        )];
        let mut holdings = String::new();
        for (c, w) in cards.iter().zip(&card_widths) {
            holdings.push_str(&format!(" {:>w$}", format!("GPU{}", c.card)));
        }
        if memory {
            holdings.push_str("   HOST");
        }
        let append_metrics = |line: &mut Vec<Span<'static>>,
                              work: [Span<'static>; 3],
                              memory: Vec<Span<'static>>| {
            if self.details {
                line.extend(memory);
                line.extend(work);
            } else {
                line.extend(work);
                line.extend(memory);
            }
        };
        append_metrics(
            &mut heading,
            [
                self.span("   ACTIVE", Tone::Work, true),
                self.span("  WAIT", Tone::Secondary, true),
                self.span("   TOK/S", Tone::Work, true),
            ],
            vec![self.span(holdings, Tone::Memory, true)],
        );
        if latency {
            heading.push(self.span("   TTFT p50", Tone::Secondary, true));
        }
        lines.push(Line::from(heading));
        for m in &models[start..end] {
            let marked = m.id == self.selected;
            let d = s.details.get(&m.id);
            let mark = if marked { ">" } else { " " };
            let name_tone = if marked {
                Tone::Selection
            } else if m.state == "cold" {
                Tone::Secondary
            } else {
                Tone::Primary
            };
            let mut line = vec![self.span(format!(" {mark} "), name_tone, marked)];
            let name = Span::raw(self.label(&m.id, name_width));
            let gap = name_width.saturating_sub(name.width());
            line.push(self.span(
                format!("{}{} ", name.content, " ".repeat(gap)),
                name_tone,
                marked,
            ));
            let state = phase(m, d);
            let tone = match state {
                "failed" => Tone::Failure,
                "unavailable" | "waiting" => Tone::Warning,
                "cold" => Tone::Secondary,
                "decode" | "prefill" | "mixed" => Tone::Work,
                _ => Tone::Primary,
            };
            let state = self.label(state, 11);
            let state_gap = 11usize.saturating_sub(Span::raw(&state).width());
            line.push(self.span(format!("{state}{}", " ".repeat(state_gap)), tone, false));
            let allocation = |bytes: Bytes, w: usize| {
                let tone = if bytes.is_some_and(|b| b > 0) {
                    Tone::Memory
                } else {
                    Tone::Secondary
                };
                self.span(format!(" {:>w$}", self.gib(bytes)), tone, false)
            };
            let mut holdings = Vec::new();
            for (c, w) in cards.iter().zip(&card_widths) {
                holdings.push(allocation(m.on_card(c.card), *w));
            }
            if memory {
                holdings.push(allocation(m.host(), 6));
            }
            let mut active = self.number(m.in_flight);
            if let Some(max) = m
                .max_in_flight
                .or(m.max_num_seqs)
                .or_else(|| d.and_then(|x| x.stats.max_num_seqs))
            {
                active.push_str(&format!("/{max}"));
            }
            let running = m.in_flight.is_some_and(|n| n > 0);
            let waiting = m.waiting.is_some_and(|n| n > 0);
            let rate = d.and_then(|x| x.rate(true));
            let generating = rate.is_some_and(|x| x > 0.);
            append_metrics(
                &mut line,
                [
                    self.span(
                        format!(" {active:>8}"),
                        if running { Tone::Work } else { Tone::Secondary },
                        running,
                    ),
                    self.span(
                        format!(" {:>5}", self.number(m.waiting)),
                        if waiting {
                            Tone::Warning
                        } else {
                            Tone::Secondary
                        },
                        waiting,
                    ),
                    self.span(
                        format!(" {:>7}", self.fmt(rate, "", 1)),
                        if generating {
                            Tone::Work
                        } else {
                            Tone::Secondary
                        },
                        generating,
                    ),
                ],
                holdings,
            );
            if latency {
                let median = d.filter(|x| x.fault.is_none()).and_then(|x| x.recent().1);
                line.push(Span::raw(format!(" {:>10}", self.fmt(median, "s", 2))));
            }
            lines.push(if marked {
                self.band(line, true)
            } else {
                Line::from(line)
            });
        }
    }

    fn pool(&self, s: &Snapshot, width: usize, lines: &mut Vec<Row>) {
        if let Some(p) = s.pools.get(self.pool_index) {
            let members = p
                .pool
                .iter()
                .flatten()
                .map(|n| self.label(n, 24))
                .take(6)
                .collect::<Vec<_>>()
                .join(" / ");
            let extra = if s.pools.len() > 1 {
                format!(" ({}/{} p)", self.pool_index + 1, s.pools.len())
            } else {
                String::new()
            };
            let mut route = Line::from(vec![
                self.span(" Pool ", Tone::Selection, true),
                Span::raw(format!(
                    "{}{} -> {}",
                    self.label(&p.id, 22),
                    extra,
                    self.label(p.routes_to.as_deref().unwrap_or(self.dash()), 24)
                )),
            ]);
            if !self.details && width >= 108 && !members.is_empty() {
                let members = self.label(&members, width.saturating_sub(route.width() + 13));
                route.push_span(self.span(
                    format!("    Members: {members}"),
                    Tone::Secondary,
                    false,
                ));
            }
            lines.push(route);
            if self.details && !members.is_empty() {
                let members = self.label(&members, width.saturating_sub(10));
                lines.push(Line::from(self.span(
                    format!(" Members: {members}"),
                    Tone::Secondary,
                    false,
                )));
            }
        }
    }
}

fn draw_row(frame: &mut Frame, y: u16, row: Row) {
    let area = frame.area();
    let strip = Rect::new(area.x, y, area.width, 1);
    // Line styles only cover the text. Paint the band through the last cell too.
    if let Some(bg) = row.style.bg {
        frame.buffer_mut().set_style(strip, Style::default().bg(bg));
    }
    frame.render_widget(row, strip);
}

pub fn draw(frame: &mut Frame, s: &Snapshot, v: &View) {
    let area = frame.area();
    let height = area.height as usize;
    if height == 0 || area.width == 0 {
        return;
    }
    if !v.mono
        && let Some(bg) = v.theme.background()
    {
        frame.render_widget(
            Block::default().style(v.style(Tone::Primary, false).bg(bg)),
            area,
        );
    }
    let content = rows(s, v, area.width as usize, height);
    let footer = area.bottom() - 1;
    for (y, row) in (area.y..footer).zip(content) {
        draw_row(frame, y, row);
    }
    let keys = if v.help {
        "?/Esc close|q quit"
    } else if area.width < 62 {
        "q quit|? help"
    } else if v.details {
        "d overview|j/k select|h/l GPU|p pool|? help|q quit"
    } else if area.width >= 108 {
        "d details|j/k select|a auto|Space pause|? help|q quit|r refresh|p pool|h/l GPUs"
    } else if area.width >= 80 {
        "d details|j/k select|a auto|Space pause|? help|q quit|h/l GPUs"
    } else {
        "d details|j/k select|Space pause|? help|q quit"
    };
    let mut shortcuts = Vec::new();
    for item in keys.split('|') {
        if let Some((key, action)) = item.split_once(' ') {
            shortcuts.push(v.span(format!(" {key}"), Tone::Selection, true));
            shortcuts.push(v.span(format!(" {action}  "), Tone::Primary, false));
        }
    }
    draw_row(frame, footer, v.band(shortcuts, false));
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
