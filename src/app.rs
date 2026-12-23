//! The network worker publishes complete frames. Terminal input never waits for HTTP.
use crate::{
    Options,
    api::Api,
    demo,
    telemetry::{Fault, Snapshot},
    ui,
};
use crossterm::event::{self, Event, KeyCode, KeyEventKind, KeyModifiers};
use std::{
    io::{self, IsTerminal},
    time::{Duration, Instant},
};
use tokio::{
    sync::watch,
    time::{self, MissedTickBehavior},
};

#[derive(Default, Clone, Copy)]
struct Control {
    paused: bool,
    refresh: u64,
}

async fn sample(api: Option<&Api>, s: &mut Snapshot, step: u64, manual: bool) {
    if let Some(api) = api {
        if time::timeout(Duration::from_secs(5), api.poll(s, manual))
            .await
            .is_err()
        {
            s.fault = Some(Fault::Timeout);
        }
    } else {
        *s = demo::snapshot(step);
    }
}

async fn sampler(
    api: Option<Api>,
    mut controls: watch::Receiver<Control>,
    out: watch::Sender<Snapshot>,
) {
    let mut ticker = time::interval(Duration::from_secs(1));
    ticker.set_missed_tick_behavior(MissedTickBehavior::Skip);
    let mut state = Snapshot::default();
    let mut step = 0;
    let mut previous = Control::default();
    loop {
        let manual = tokio::select! {
            res=controls.changed()=>{
                if res.is_err(){break;}
                let c=*controls.borrow_and_update();
                let refresh=c.refresh!=previous.refresh;
                previous=c;
                if c.paused && !refresh {continue;}
                ticker.reset();refresh
            },
            _=ticker.tick(), if !previous.paused=>false,
        };
        sample(api.as_ref(), &mut state, step, manual).await;
        step += 1;
        if out.send(state.clone()).is_err() {
            break;
        }
    }
}

struct Screen;
impl Drop for Screen {
    fn drop(&mut self) {
        let _ = ratatui::try_restore();
    }
}

async fn shutdown() {
    #[cfg(unix)]
    {
        use tokio::signal::unix::{SignalKind, signal};
        if let (Ok(mut term), Ok(mut hup)) = (
            signal(SignalKind::terminate()),
            signal(SignalKind::hangup()),
        ) {
            tokio::select! {_=term.recv()=>(),_=hup.recv()=>(),_=tokio::signal::ctrl_c()=>()}
            return;
        }
    }
    let _ = tokio::signal::ctrl_c().await;
}

pub async fn run(opts: Options) -> Result<(), String> {
    let api = if opts.demo {
        None
    } else {
        Some(Api::new(&opts.url, opts.key_file.as_deref())?)
    };
    let mut view = ui::View::new(
        opts.ascii,
        opts.once || opts.no_color || std::env::var_os("NO_COLOR").is_some(),
        opts.demo,
    );
    view.theme = opts.theme;
    if opts.once {
        let mut state = Snapshot::default();
        sample(api.as_ref(), &mut state, 0, false).await;
        if let Some(f) = state.fault {
            return Err(f.message());
        }
        view.follow(&state);
        view.details = true;
        let count = state
            .fleet
            .as_ref()
            .map_or(0, |f| f.models.len() + 2 * f.cards.len());
        let text = ui::plain(&state, &view, 120, (count + 22).max(32) as u16);
        println!("{text}");
        return Ok(());
    }
    if !io::stdout().is_terminal() || !io::stdin().is_terminal() {
        return Err("An interactive terminal is required; use --once for text output".into());
    }
    let (tx, rx) = watch::channel(Control::default());
    let (send, mut frames) = watch::channel(Snapshot::default());
    let _screen = Screen;
    let mut term = ratatui::try_init().map_err(|e| format!("Cannot initialize terminal: {e}"))?;
    let worker = tokio::spawn(sampler(api, rx, send));
    let stop = shutdown();
    tokio::pin!(stop);
    let mut snapshot = Snapshot::default();
    let mut dirty = true;
    let mut last_draw = Instant::now();
    loop {
        if frames
            .has_changed()
            .map_err(|_| "Sampler stopped unexpectedly")?
        {
            snapshot = frames.borrow_and_update().clone();
            view.follow(&snapshot);
            dirty = true;
        }
        if dirty || last_draw.elapsed() >= Duration::from_millis(500) {
            term.draw(|frame| ui::draw(frame, &snapshot, &view))
                .map_err(|e| format!("Drawing screen: {e}"))?;
            dirty = false;
            last_draw = Instant::now();
        }
        tokio::select! {_= &mut stop=>break,_=time::sleep(Duration::from_millis(35))=>()}
        if !event::poll(Duration::ZERO).map_err(|e| e.to_string())? {
            continue;
        }
        match event::read().map_err(|e| e.to_string())? {
            Event::Resize(..) => dirty = true,
            Event::Key(k) if k.kind != KeyEventKind::Release => {
                dirty = true;
                match k.code {
                    KeyCode::Char('q') => break,
                    KeyCode::Char('c') if k.modifiers.contains(KeyModifiers::CONTROL) => break,
                    KeyCode::Char('?') => view.help = !view.help,
                    KeyCode::Esc if view.help => view.help = false,
                    KeyCode::Esc => view.details = false,
                    KeyCode::Char('d') if !view.help => view.details = !view.details,
                    KeyCode::Up | KeyCode::Char('k') => view.select(&snapshot, -1),
                    KeyCode::Down | KeyCode::Char('j') => view.select(&snapshot, 1),
                    KeyCode::Char('h') | KeyCode::Left => {
                        view.first_card = view.first_card.saturating_sub(1)
                    }
                    KeyCode::Char('l') | KeyCode::Right => {
                        view.first_card = (view.first_card + 1).min(
                            snapshot
                                .fleet
                                .as_ref()
                                .map_or(0, |f| f.cards.len().saturating_sub(2)),
                        )
                    }
                    KeyCode::Char('a') => {
                        view.automatic = true;
                        view.follow(&snapshot);
                    }
                    KeyCode::Char('p') if !view.help => {
                        view.details = true;
                        view.next_pool(&snapshot);
                    }
                    KeyCode::Char(' ') => {
                        view.paused = !view.paused;
                        tx.send_modify(|c| c.paused = view.paused);
                    }
                    KeyCode::Char('r') => tx.send_modify(|c| c.refresh = c.refresh.wrapping_add(1)),
                    _ => dirty = false,
                }
            }
            _ => (),
        }
    }
    worker.abort();
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[tokio::test(start_paused = true)]
    async fn immediate_then_one_second_pause_refresh_and_resume() {
        let (control, rx) = watch::channel(Control::default());
        let (tx, mut frames) = watch::channel(Snapshot::default());
        let worker = tokio::spawn(sampler(None, rx, tx));
        let started = time::Instant::now();
        frames.changed().await.unwrap();
        assert_eq!(started.elapsed(), Duration::ZERO);
        time::advance(Duration::from_millis(999)).await;
        assert!(!frames.has_changed().unwrap());
        frames.changed().await.unwrap();
        assert_eq!(started.elapsed(), Duration::from_secs(1));
        control.send_modify(|c| c.paused = true);
        tokio::task::yield_now().await;
        time::advance(Duration::from_secs(5)).await;
        tokio::task::yield_now().await;
        assert!(!frames.has_changed().unwrap());
        control.send_modify(|c| c.refresh += 1);
        frames.changed().await.unwrap();
        control.send_modify(|c| c.paused = false);
        frames.changed().await.unwrap();
        drop(control);
        worker.await.unwrap();
    }
}
