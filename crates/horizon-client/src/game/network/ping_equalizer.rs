//! Ravenclaw's Ping Equalizer in the game (`horizon_client::net::ping_equalizer` delays the
//! packets): its client commands, the public announcement of each change, a server's control and
//! state query, and the ping requests that measure the ping under the delay.
use crate::game::Game;
use horizon_client::net::ping_equalizer::{
    self as pe, CHANNEL_CONTROL, CHANNEL_STATE_QUERY, CHANNEL_STATE_RESPONSE, Mode,
};
use horizon_client::text::Text;
use horizon_protocol::packets::play::Serverbound as S;

/// `ChatVisiblity.SYSTEM`: only command feedback shows.
const CHAT_COMMANDS_ONLY: u8 = 1;

/// What a `/pingequalizer` command asks for.
#[derive(Debug, PartialEq, Eq)]
enum Command {
    Add(i32),
    Total(i32),
    Off,
    Status,
    Usage,
}

/// The command `command` (without its slash) is the mod's: `pingequalizer` or its `pe` alias.
fn parse(command: &str) -> Option<Command> {
    let mut words = command.split_whitespace();
    if !matches!(words.next(), Some("pingequalizer" | "pe")) {
        return None;
    }
    let amount = |w: Option<&str>| w.and_then(|w| w.parse::<i32>().ok()).filter(|v| *v >= 0);
    Some(match words.next() {
        Some("add") => amount(words.next()).map_or(Command::Usage, Command::Add),
        Some("total") => amount(words.next()).map_or(Command::Usage, Command::Total),
        Some("off") => Command::Off,
        Some("status") => Command::Status,
        _ => Command::Usage,
    })
}

/// `stripFormattingCodes`: no `§x` codes in what goes to public chat.
fn strip_formatting(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut chars = text.chars();
    while let Some(c) = chars.next() {
        if c == '§' {
            chars.next();
        } else {
            out.push(c);
        }
    }
    out
}

impl Game<'_> {
    fn pe_local(&mut self, line: &str) {
        self.system_message(Text::literal(line.to_owned()));
    }

    /// A command this player sent: true when it was Ping Equalizer's, run here and not sent.
    pub(in crate::game) fn ping_equalizer_command(&mut self, command: &str) -> bool {
        if !self.settings.extras.pvp.fenrir.ping_equalizer {
            return false;
        }
        let Some(command) = parse(command) else {
            return false;
        };
        match command {
            Command::Status => {
                let status = pe::status_message();
                self.pe_local(&status);
                return true;
            }
            Command::Usage => {
                self.pe_local("Ping Equalizer: /pe add <ms> | /pe total <ms> | /pe off | /pe status");
                return true;
            }
            _ => {}
        }
        if !pe::server_enabled() {
            self.pe_local("§cPing Equalizer is disabled by this server.");
            return true;
        }
        // Every change is said in public chat: with chat on commands only, it couldn't be.
        if self.settings.chat_visibility == CHAT_COMMANDS_ONLY {
            self.pe_local(
                "§cChat is set to commands-only; mod changes must be announced publicly; command blocked.",
            );
            return true;
        }
        let off = |game: &mut Self| {
            if pe::mode() == Mode::Off {
                game.pe_local("Ping Equalizer already disabled.");
            } else {
                pe::set_off();
                game.ping_equalizer_announce("Disabled.");
            }
        };
        match command {
            Command::Add(0) | Command::Total(0) | Command::Off => off(self),
            Command::Add(ms) if pe::is_adding(ms) => {
                self.pe_local(&format!("Ping Equalizer already adding {ms}ms delay."));
            }
            Command::Add(ms) => {
                pe::set_add(ms);
                self.ping_equalizer_announce(&format!("Added {ms}ms delay."));
            }
            Command::Total(ms) if pe::is_total_target(ms) => {
                self.pe_local(&format!(
                    "Ping Equalizer already targeting {ms}ms total ping."
                ));
            }
            Command::Total(ms) => {
                let latency = self.own_latency();
                if let Some(time) = pe::set_total(ms, latency) {
                    self.send(S::PingRequest(horizon_protocol::packets::status::Ping { time }));
                }
                self.ping_equalizer_announce(&format!("Total ping set to {ms}ms."));
            }
            Command::Status | Command::Usage => {}
        }
        true
    }

    /// `notifyStateChange`: a change is said once in public chat, as `[Ping Equalizer] …`.
    fn ping_equalizer_announce(&mut self, message: &str) {
        if self.fenrir.pe_last_message == message {
            return;
        }
        self.fenrir.pe_last_message = message.to_owned();
        let line = strip_formatting(message.replace('\n', " ").trim());
        if line.is_empty() || self.remote.is_none() {
            return;
        }
        self.send_signed_chat(&format!("[Ping Equalizer] {line}"));
    }

    /// A new play session: off, and the server allows it again; the server learns the channels.
    pub(in crate::game) fn ping_equalizer_joined(&mut self) {
        self.fenrir.pe_last_message.clear();
        pe::reset_server_control();
        // With Say I use Fenrir off the server hears nothing: the client looks vanilla.
        if !self.settings.extras.pvp.fenrir.ping_equalizer || !self.settings.extras.pvp.fenrir.brand
        {
            return;
        }
        // `minecraft:register`: the channels this client takes, NUL-separated.
        let channels = [CHANNEL_CONTROL, CHANNEL_STATE_QUERY, CHANNEL_STATE_RESPONSE].join("\0");
        self.fenrir_send("minecraft:register", channels.into_bytes());
    }

    /// Each client tick while connected: the delay follows its target, measured by ping requests.
    pub(in crate::game) fn ping_equalizer_tick(&mut self) {
        if !self.settings.extras.pvp.fenrir.ping_equalizer {
            if pe::mode() != Mode::Off {
                pe::set_off();
            }
            return;
        }
        let connected = self.player.is_some();
        if let Some(time) = pe::tick(connected) {
            self.send(S::PingRequest(horizon_protocol::packets::status::Ping { time }));
        }
    }

    /// A server's `ravenclawspingequalizer:*` payload; false for any other channel.
    pub(in crate::game) fn ping_equalizer_payload(&mut self, channel: &str, data: &[u8]) -> bool {
        match channel {
            CHANNEL_CONTROL => {
                let enabled = data.first().is_some_and(|b| *b != 0);
                let was = pe::server_enabled();
                pe::set_server_enabled(enabled);
                if was != enabled {
                    self.pe_local(if enabled {
                        "Ping Equalizer enabled by server."
                    } else {
                        "§cPing Equalizer disabled by server."
                    });
                }
                true
            }
            CHANNEL_STATE_QUERY => {
                let request = read_var_int(data).unwrap_or(0);
                let (enabled, mode, delay, base, total) = pe::report();
                let mut out = Vec::new();
                super::fenrir::write_var_int(&mut out, request);
                out.push(u8::from(enabled));
                let name = mode.name().as_bytes();
                super::fenrir::write_var_int(&mut out, name.len() as i32);
                out.extend_from_slice(name);
                for v in [delay, base, total] {
                    super::fenrir::write_var_int(&mut out, v);
                }
                self.fenrir_send(CHANNEL_STATE_RESPONSE, out);
                true
            }
            _ => false,
        }
    }
}

fn read_var_int(data: &[u8]) -> Option<i32> {
    let mut value = 0u32;
    for (i, b) in data.iter().take(5).enumerate() {
        value |= u32::from(b & 0x7F) << (7 * i);
        if b & 0x80 == 0 {
            return Some(value as i32);
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn commands_are_the_mods_own() {
        assert_eq!(parse("pe add 50"), Some(Command::Add(50)));
        assert_eq!(parse("pingequalizer total 120"), Some(Command::Total(120)));
        assert_eq!(parse("pe off"), Some(Command::Off));
        assert_eq!(parse("pe add -5"), Some(Command::Usage));
        assert_eq!(parse("pet add 5"), None);
        assert_eq!(parse("tp 0 0 0"), None);
    }
}
