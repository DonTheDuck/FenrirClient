//! Fenrir's account switcher (the title's top-left button): the accounts the Fenrir Launcher holds,
//! switching to one, and signing another in.
//!
//! The launcher keeps the Microsoft sign-ins (its keychain); the game asks it through its command
//! line, the same way it renews a session for a running game: `account list`, `account session`
//! (a read-once session file) and `account sign-in`. The launcher that started the game says where
//! it is (`HORIZON_LAUNCHER_EXE`). No token passes through this code except inside the session
//! file the launcher writes.
use super::*;
use std::io::BufRead;
use std::process::{Command, Stdio};
use std::sync::mpsc::{Sender, channel};

/// What a request to the launcher brought back.
pub(super) enum AccountEvent {
    /// The accounts; `true`: what the screen says stays (it just said who plays now).
    List(Result<Vec<AccountEntry>, String>, bool),
    /// A sign-in's Microsoft page and code.
    Code { link: String, code: String },
    /// Signed in, or switched: the account list again.
    Done(Result<String, String>),
}

fn launcher() -> Result<std::path::PathBuf, String> {
    std::env::var_os("HORIZON_LAUNCHER_EXE")
        .map(std::path::PathBuf::from)
        .filter(|p| p.is_file())
        .ok_or_else(|| {
            lang::get_or(
                "horizon.fenrir.accounts.no_launcher",
                "Start Fenrir from the Fenrir Launcher to switch accounts.",
            )
        })
}

fn command(args: &[&str]) -> Result<Command, String> {
    let mut cmd = Command::new(launcher()?);
    cmd.arg("--json")
        .args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        // CREATE_NO_WINDOW: no console flashes up.
        cmd.creation_flags(0x0800_0000);
    }
    Ok(cmd)
}

/// Runs the launcher and reads its whole answer as JSON.
fn ask(args: &[&str]) -> Result<serde_json::Value, String> {
    let out = command(args)?.output().map_err(|e| e.to_string())?;
    if !out.status.success() {
        let err = String::from_utf8_lossy(&out.stderr);
        let err = err.trim().trim_start_matches("error: ");
        return Err(if err.is_empty() {
            "The launcher couldn't do that.".into()
        } else {
            err.to_owned()
        });
    }
    serde_json::from_slice(&out.stdout).map_err(|e| e.to_string())
}

fn list() -> Result<Vec<AccountEntry>, String> {
    let current = crate::auth::current().map(|s| s.uuid);
    let answer = ask(&["account", "list"])?;
    let accounts = answer
        .get("accounts")
        .and_then(|a| a.as_array())
        .cloned()
        .unwrap_or_default();
    Ok(accounts
        .iter()
        .filter_map(|a| {
            let uuid = a.get("uuid")?.as_str()?.to_owned();
            Some(AccountEntry {
                name: a.get("name")?.as_str()?.to_owned(),
                current: current.is_some_and(|c| crate::auth::parse_uuid(&uuid) == Some(c)),
                uuid,
            })
        })
        .collect())
}

/// Plays as `uuid` from now on: the launcher renews its session and hands it over in a file.
fn switch(uuid: &str) -> Result<String, String> {
    let answer = ask(&["account", "session", uuid])?;
    let Some(file) = answer.get("session_file").and_then(|f| f.as_str()) else {
        let why = answer
            .pointer("/authentication/message")
            .and_then(|m| m.as_str())
            .unwrap_or("This account needs signing in again in the launcher.");
        return Err(why.to_owned());
    };
    let session = crate::auth::AuthSession::load(std::path::Path::new(file))?;
    let name = session.name.clone();
    crate::auth::set_current(session);
    crate::auth::prepare_chat_keys(true);
    // The launcher plays as it next time too.
    let _ = ask(&["account", "select", uuid]);
    Ok(name)
}

/// Signs another account in: the code comes first, then the end.
fn add(send: &Sender<AccountEvent>) -> Result<String, String> {
    let mut child = command(&["account", "sign-in"])?
        .spawn()
        .map_err(|e| e.to_string())?;
    let stdout = child.stdout.take().ok_or("no answer from the launcher")?;
    let mut name = None;
    for line in std::io::BufReader::new(stdout).lines() {
        let Ok(line) = line else { break };
        let Ok(v) = serde_json::from_str::<serde_json::Value>(&line) else {
            continue;
        };
        if let (Some(link), Some(code)) = (
            v.get("link").and_then(|l| l.as_str()),
            v.get("code").and_then(|c| c.as_str()),
        ) {
            let _ = send.send(AccountEvent::Code {
                link: link.to_owned(),
                code: code.to_owned(),
            });
        }
        if let Some(n) = v.get("name").and_then(|n| n.as_str()) {
            name = Some(n.to_owned());
        }
    }
    let mut err = String::new();
    if let Some(mut stderr) = child.stderr.take() {
        let _ = std::io::Read::read_to_string(&mut stderr, &mut err);
    }
    let status = child.wait().map_err(|e| e.to_string())?;
    match name {
        Some(name) if status.success() => Ok(name),
        _ => Err(err
            .lines()
            .rev()
            .find(|l| !l.trim().is_empty())
            .map(|l| l.trim().trim_start_matches("error: ").to_owned())
            .unwrap_or_else(|| "The sign-in didn't finish.".into())),
    }
}

impl Title {
    fn accounts_job(&mut self, job: impl FnOnce(&Sender<AccountEvent>) + Send + 'static) {
        let (send, receive) = channel();
        let spawned = std::thread::Builder::new()
            .name("Fenrir accounts".into())
            .spawn(move || job(&send));
        if spawned.is_ok() {
            self.accounts_rx = Some(receive);
            self.accounts_set(|_, _, busy| *busy = true);
        }
    }
    fn accounts_set(
        &mut self,
        f: impl FnOnce(&mut String, &mut Option<(String, String)>, &mut bool),
    ) {
        if let Mode::Accounts {
            status, link, busy, ..
        } = &mut self.mode
        {
            f(status, link, busy);
        }
    }
    /// The switcher opened: the launcher's accounts.
    pub fn accounts_load(&mut self) {
        self.accounts_job(|send| {
            let _ = send.send(AccountEvent::List(list(), false));
        });
    }
    pub fn accounts_switch(&mut self, uuid: String) {
        self.accounts_set(|status, _, _| {
            *status = lang::get_or("horizon.fenrir.accounts.switching", "Switching…");
        });
        self.accounts_job(move |send| {
            let _ = send.send(AccountEvent::Done(switch(&uuid)));
        });
    }
    pub fn accounts_add(&mut self) {
        self.accounts_set(|status, _, _| {
            *status = lang::get_or("horizon.fenrir.accounts.asking", "Asking Microsoft for a code…");
        });
        self.accounts_job(|send| {
            let done = add(send);
            let _ = send.send(AccountEvent::Done(done));
        });
    }
    /// Each frame: what the launcher answered.
    pub(super) fn poll_accounts(&mut self) {
        let Some(rx) = &self.accounts_rx else { return };
        let events: Vec<AccountEvent> = rx.try_iter().collect();
        let finished = matches!(rx.try_recv(), Err(std::sync::mpsc::TryRecvError::Disconnected));
        for event in events {
            match event {
                AccountEvent::List(result, keep) => {
                    if let Mode::Accounts {
                        accounts, status, ..
                    } = &mut self.mode
                    {
                        match result {
                            Ok(list) if keep => *accounts = list,
                            Ok(list) => {
                                *status = if list.is_empty() {
                                    lang::get_or(
                                        "horizon.fenrir.accounts.empty",
                                        "No accounts yet: add one.",
                                    )
                                } else {
                                    lang::get_or(
                                        "horizon.fenrir.accounts.pick",
                                        "Pick an account to play as.",
                                    )
                                };
                                *accounts = list;
                            }
                            Err(e) => *status = e,
                        }
                    }
                }
                AccountEvent::Code { link, code } => {
                    let text = format!(
                        "{}\n{link}\n{code}",
                        lang::get_or(
                            "horizon.fenrir.accounts.code",
                            "Open this page and enter the code:"
                        )
                    );
                    self.accounts_set(|status, l, _| {
                        *status = text;
                        *l = Some((link, code));
                    });
                }
                AccountEvent::Done(result) => {
                    let text = match result {
                        Ok(name) => format!(
                            "{} {name}.",
                            lang::get_or("horizon.fenrir.accounts.now", "Now playing as")
                        ),
                        Err(e) => e,
                    };
                    self.accounts_set(|status, link, _| {
                        *status = text;
                        *link = None;
                    });
                    // The list again, with the new account or the new current one.
                    self.accounts_job(|send| {
                        let _ = send.send(AccountEvent::List(list(), true));
                    });
                    return;
                }
            }
        }
        if finished {
            self.accounts_rx = None;
            self.accounts_set(|_, _, busy| *busy = false);
        }
    }
}

// ---- The look: Fenrir's mod menu (`game/interface/fenrir_menu.rs`), the same colours and glass.

const PINK: u32 = rgba(255, 110, 199, 255);
const CYAN: u32 = rgba(56, 214, 255, 255);
const WHITE: u32 = rgba(255, 255, 255, 255);
const MUTED: u32 = rgba(176, 164, 206, 255);
const DIM: u32 = rgba(112, 100, 146, 255);
const PANEL: u32 = rgba(11, 7, 26, 236);
const CARD: u32 = rgba(27, 16, 56, 232);
const CARD_HOT: u32 = rgba(40, 24, 80, 242);
const LINE: u32 = rgba(70, 44, 120, 255);
const WOLF: [&str; 8] = [
    ".X....X.", ".XX..XX.", ".XXXXXX.", "XXXXXXXX", "XX.XX.XX", ".XXXXXX.", "..XXXX..", "...XX...",
];
/// Where the switcher's pieces go.
pub(super) struct AccountsLayout {
    pub panel: [f32; 4],
    /// The rows' and buttons' left and width.
    pub x: f32,
    pub w: f32,
    pub rows_y: f32,
    pub link_y: Option<f32>,
    pub actions_y: f32,
    pub status_y: f32,
}
const ROW: f32 = 24.0;
const HEADER: f32 = 34.0;
const STATUS: f32 = 44.0;

pub(super) fn accounts_layout(w: f32, h: f32, rows: usize, link: bool) -> AccountsLayout {
    let rows = rows.clamp(1, ACCOUNT_MAX) as f32;
    let (pw, inner) = (240.0, 216.0);
    let ph = HEADER + rows * ROW + 6.0 + if link { ROW } else { 0.0 } + ROW + STATUS;
    let px = ((w - pw) / 2.0).floor();
    let py = ((h - ph) / 2.0).floor().max(6.0);
    let x = ((w - inner) / 2.0).floor();
    let rows_y = py + HEADER;
    let mut y = rows_y + rows * ROW + 6.0;
    let link_y = link.then(|| {
        let at = y;
        y += ROW;
        at
    });
    AccountsLayout {
        panel: [px, py, pw, ph],
        x,
        w: inner,
        rows_y,
        link_y,
        actions_y: y,
        status_y: y + ROW + 4.0,
    }
}

fn with_alpha(c: u32, a: f32) -> u32 {
    let alpha = ((c >> 24) as f32 * a.clamp(0.0, 1.0)).round() as u32;
    (c & 0x00FF_FFFF) | alpha << 24
}
fn rounded(batch: &mut HudBatch, atlas: &HudAtlas, [x, y, w, h]: [f32; 4], c: u32) {
    batch.fill(atlas, x + 1.0, y, w - 2.0, h, c);
    batch.fill(atlas, x, y + 1.0, 1.0, h - 2.0, c);
    batch.fill(atlas, x + w - 1.0, y + 1.0, 1.0, h - 2.0, c);
}
fn outline(batch: &mut HudBatch, atlas: &HudAtlas, [x, y, w, h]: [f32; 4], c: u32) {
    batch.fill(atlas, x + 1.0, y, w - 2.0, 1.0, c);
    batch.fill(atlas, x + 1.0, y + h - 1.0, w - 2.0, 1.0, c);
    batch.fill(atlas, x, y + 1.0, 1.0, h - 2.0, c);
    batch.fill(atlas, x + w - 1.0, y + 1.0, 1.0, h - 2.0, c);
}
fn glow(batch: &mut HudBatch, atlas: &HudAtlas, [x, y, w, h]: [f32; 4], c: u32, strength: f32) {
    for (grow, a) in [(1.0, 0.55), (2.0, 0.28), (3.0, 0.13), (4.0, 0.05)] {
        outline(
            batch,
            atlas,
            [x - grow, y - grow, w + grow * 2.0, h + grow * 2.0],
            with_alpha(c, a * strength),
        );
    }
}
fn wolf(batch: &mut HudBatch, atlas: &HudAtlas, x: f32, y: f32, scale: f32, c: u32) {
    for (j, row) in WOLF.iter().enumerate() {
        for (i, ch) in row.chars().enumerate() {
            if ch == 'X' {
                batch.fill(atlas, x + i as f32 * scale, y + j as f32 * scale, scale, scale, c);
            }
        }
    }
}
fn label(batch: &mut HudBatch, atlas: &HudAtlas, text: &str, x: f32, y: f32, c: u32) {
    batch.text_styled(atlas, &crate::text::Text::literal(text), x, y, c, false);
}
fn fit(atlas: &HudAtlas, text: &str, room: f32) -> String {
    if atlas.font.width(text) <= room {
        return text.to_owned();
    }
    let mut out = text.to_owned();
    while !out.is_empty() && atlas.font.width(&format!("{out}…")) > room {
        out.pop();
    }
    format!("{out}…")
}

impl Title {
    /// The switcher's backdrop, panel and words; its buttons come after (`draw_fenrir_button`).
    pub(super) fn draw_accounts(&self, atlas: &HudAtlas, batch: &mut HudBatch, w: f32, h: f32) {
        let Mode::Accounts {
            accounts,
            status,
            link,
            ..
        } = &self.mode
        else {
            return;
        };
        crate::ui::menu_background(batch, atlas, 0.0, 0.0, w, h, false);
        batch.fill_gradient(atlas, (0.0, 0.0, w, h), rgba(6, 2, 18, 150), rgba(30, 6, 46, 170));
        let l = accounts_layout(w, h, accounts.len(), link.is_some());
        let [px, py, pw, ph] = l.panel;
        glow(batch, atlas, l.panel, PINK, 0.55);
        rounded(batch, atlas, l.panel, PANEL);
        batch.fill_gradient(atlas, (px + 1.0, py, (pw - 2.0) / 2.0, 1.0), CYAN, CYAN);
        batch.fill_gradient(atlas, (px + pw / 2.0, py, pw / 2.0 - 1.0, 1.0), PINK, PINK);
        wolf(batch, atlas, px + 10.0, py + 9.0, 1.5, CYAN);
        batch.text_styled(atlas, &crate::text::Text::literal("FENRIR"), px + 26.0, py + 8.0, WHITE, true);
        crate::ui::text_scaled(
            batch,
            atlas,
            &crate::text::Text::literal(lang::get_or("horizon.fenrir.accounts.title", "Accounts")),
            px + 26.0,
            py + 18.0,
            0.6,
            MUTED,
        );
        batch.fill(atlas, px + 8.0, py + HEADER - 6.0, pw - 16.0, 1.0, LINE);
        if accounts.is_empty() {
            let none = lang::get_or("horizon.fenrir.accounts.none_yet", "No accounts yet");
            label(batch, atlas, &none, l.x + 6.0, l.rows_y + 6.0, DIM);
        }
        // What is happening, at the foot of the panel.
        let lines: Vec<String> = status
            .split('\n')
            .flat_map(|line| wrapped(atlas, line, pw - 20.0))
            .collect();
        for (i, line) in lines.iter().take(4).enumerate() {
            let color = if link.as_ref().is_some_and(|(_, code)| line == code) {
                CYAN
            } else {
                MUTED
            };
            let lw = atlas.font.width(line);
            label(batch, atlas, line, (px + (pw - lw) / 2.0).floor(), l.status_y + i as f32 * 10.0, color);
        }
        let _ = ph;
    }
    /// A switcher button (or the title's account button) in Fenrir's look.
    pub(super) fn draw_fenrir_button(
        &self,
        atlas: &HudAtlas,
        batch: &mut HudBatch,
        b: &Button,
        hover: bool,
    ) {
        let r = [b.x, b.y, b.w, 20.0];
        let current = matches!(&self.mode, Mode::Accounts { accounts, .. }
            if b.id >= ACCOUNT_FIRST && b.id < ACCOUNT_FIRST + ACCOUNT_MAX as u8
                && accounts.get(usize::from(b.id - ACCOUNT_FIRST)).is_some_and(|a| a.current));
        let accent = match b.id {
            ACCOUNT_ADD | ACCOUNT_LINK => PINK,
            _ => CYAN,
        };
        if hover && b.enabled {
            glow(batch, atlas, r, accent, 0.7);
        }
        rounded(batch, atlas, r, if hover && b.enabled { CARD_HOT } else { CARD });
        if current {
            outline(batch, atlas, r, CYAN);
        }
        let text_c = if b.enabled || current { WHITE } else { DIM };
        let is_row = (ACCOUNT_FIRST..ACCOUNT_FIRST + ACCOUNT_MAX as u8).contains(&b.id);
        if b.id == ACCOUNT_BUTTON || is_row {
            // The wolf, then the name; a row says which one plays.
            wolf(batch, atlas, b.x + 6.0, b.y + 6.0, 1.0, if current || b.id == ACCOUNT_BUTTON { CYAN } else { DIM });
            let tag = current.then(|| lang::get_or("horizon.fenrir.accounts.playing", "Playing"));
            let tag_w = tag.as_ref().map_or(0.0, |t| atlas.font.width(t) * 0.6 + 8.0);
            let name = b.label.trim_start_matches("\u{2714} ");
            let name = fit(atlas, name, b.w - 26.0 - tag_w);
            label(batch, atlas, &name, b.x + 18.0, b.y + 6.0, text_c);
            if let Some(tag) = tag {
                crate::ui::text_scaled(
                    batch,
                    atlas,
                    &crate::text::Text::literal(&tag),
                    b.x + b.w - tag_w,
                    b.y + 7.0,
                    0.6,
                    CYAN,
                );
            }
        } else {
            let lw = atlas.font.width(&b.label);
            label(batch, atlas, &b.label, (b.x + (b.w - lw) / 2.0).floor(), b.y + 6.0, text_c);
            batch.fill(atlas, b.x + 4.0, b.y + 19.0, b.w - 8.0, 1.0, with_alpha(accent, if hover { 0.9 } else { 0.35 }));
        }
    }
}
