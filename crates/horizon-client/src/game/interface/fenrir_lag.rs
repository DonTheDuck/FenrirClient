//! Fenrir's FPS drop tracker (temporary, Fenrir → FPS drop tracker): every frame much slower than the
//! ones around it is written down with what the frame spent its time in (the render thread's timed
//! steps, `spans`) and what was going on (entities, particles, chunks waiting, packets waiting), in
//! `fenrir/fps-drops.txt` in the game folder. `/fenrir lag` shows the last few in chat.
use crate::game::Game;
use std::collections::VecDeque;
use std::io::Write;
use std::time::Instant;

/// A frame this slow, at least, is a drop…
const MIN_MS: f32 = 35.0;
/// …and only when it took this many times as long as usual.
const TIMES_USUAL: f32 = 2.0;
/// How many drops `/fenrir lag` keeps.
const KEPT: usize = 12;
/// The file stops growing here (it starts again each session).
const MAX_LINES: u32 = 5000;

#[derive(Default)]
pub(in crate::game) struct LagTracker {
    /// The usual frame time: an average that drops leave out.
    usual_ms: f32,
    frames: u64,
    started: Option<Instant>,
    file: Option<std::fs::File>,
    lines: u32,
    pub(in crate::game) recent: VecDeque<String>,
    pub(in crate::game) drops: u32,
}

/// Where the drops are written.
pub(in crate::game) fn lag_file() -> std::path::PathBuf {
    horizon_client::logging::game_home().join("fenrir").join("fps-drops.txt")
}

impl Game<'_> {
    /// Each frame drawn while playing: a drop is written down. `cpu`/`gpu`: the frame's CPU and
    /// GPU milliseconds when known.
    pub(in crate::game) fn fenrir_lag_frame(
        &mut self,
        ms: f32,
        cpu: Option<f32>,
        gpu: Option<f32>,
        spans: &[horizon_client::spans::Span],
    ) {
        if !self.settings.extras.pvp.fenrir.lag_tracker {
            return;
        }
        // The render thread times its steps from now on (wall time only, cheap).
        if !horizon_client::spans::recording_here() {
            horizon_client::spans::record_here(true);
        }
        let t = &mut self.fenrir.lag;
        let started = *t.started.get_or_insert_with(Instant::now);
        t.frames += 1;
        // The first seconds (loading in) and the first frames set the usual time only.
        let warm = t.frames > 120 && started.elapsed().as_secs() > 5;
        let usual = if t.usual_ms > 0.0 { t.usual_ms } else { ms };
        let drop = warm && ms >= MIN_MS && ms >= usual * TIMES_USUAL;
        if !drop {
            t.usual_ms = usual + (ms - usual) * 0.05;
            return;
        }
        t.drops += 1;
        // What the frame spent its time in: the step that took most, then the biggest steps.
        let culprit = horizon_client::spans::culprit(spans)
            .map(|(path, span_ms)| format!("{path} {span_ms:.0}ms"))
            .unwrap_or_else(|| "unknown".into());
        let mut steps = horizon_client::spans::merge(spans);
        steps.sort_by(|a, b| b.ms.total_cmp(&a.ms));
        let top: Vec<String> = steps
            .iter()
            .filter(|s| s.depth == 0 || s.ms >= 2.0)
            .take(6)
            .map(|s| format!("{} {:.1}", s.name, s.ms))
            .collect();
        let entities = self.debug_entity_count();
        let drawn = self.rendered_mobs.get();
        let particles = self.particles.len();
        let uploads = self.pending_uploads.len();
        let chunks = self.world.chunks.len();
        let backlog = if self.remote.is_some() {
            self.remote_backlog()
        } else {
            0
        };
        let f = self.settings.extras.pvp.fenrir;
        let mods = [
            (f.motion_blur, "motion blur"),
            (self.fenrir_zoom().is_some(), "zooming"),
            (f.flat_items, "2D items"),
        ]
        .iter()
        .filter(|(on, _)| *on)
        .map(|(_, n)| *n)
        .collect::<Vec<_>>()
        .join(", ");
        let t = &mut self.fenrir.lag;
        let at = started.elapsed().as_secs_f32();
        let usual = t.usual_ms;
        let short = format!(
            "{ms:.0}ms (usual {usual:.0}ms) at {}:{:02} - {culprit}",
            at as u32 / 60,
            at as u32 % 60
        );
        let line = format!(
            "[{:>7.1}s] DROP {ms:.1}ms, usual {usual:.1}ms ({:.0} fps), cpu {}, gpu {} | worst: {culprit} | steps: {} | entities {entities} (drawn {drawn}), particles {particles}, chunk uploads waiting {uploads}, chunks {chunks}, packets waiting {backlog}{}",
            at,
            1000.0 / usual.max(0.1),
            cpu.map_or("?".into(), |c| format!("{c:.1}ms")),
            gpu.map_or("?".into(), |g| format!("{g:.1}ms")),
            top.join(", "),
            if mods.is_empty() { String::new() } else { format!(" | on: {mods}") },
        );
        t.recent.push_back(short);
        while t.recent.len() > KEPT {
            t.recent.pop_front();
        }
        if t.file.is_none() && t.lines == 0 {
            let path = lag_file();
            let _ = std::fs::create_dir_all(path.parent().unwrap_or(&path));
            t.file = std::fs::File::create(&path).ok();
            if let Some(file) = &mut t.file {
                let _ = writeln!(
                    file,
                    "Fenrir FPS drops, {} build. A drop: a frame of {MIN_MS}ms or more that took {TIMES_USUAL}x the usual time.",
                    env!("CARGO_PKG_VERSION")
                );
            }
        }
        if t.lines < MAX_LINES
            && let Some(file) = &mut t.file
        {
            let _ = writeln!(file, "{line}");
            let _ = file.flush();
            t.lines += 1;
        }
    }
}
