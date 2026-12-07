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
