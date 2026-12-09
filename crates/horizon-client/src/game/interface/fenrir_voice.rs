//! Simple Voice Chat, built into Fenrir (Fenrir tab → Voice chat). The protocol, session and
//! audio are the `svc_client` crate (clean-room, MIT, by sparticle); this wires it to the game:
//! a session per server join, the server's `voicechat:*` payloads, push-to-talk, `/svc` and
//! `/vcgroup`, and a pump each frame. The microphone and speaker open only once a server
//! answers with voice chat, so servers without it never see the mic used.
use crate::game::Game;
use horizon_client::text::Text;
use std::time::Instant;
use svc_client::protocol as proto;
use svc_client::runtime::{state, Glue};

/// The server-to-client channels, announced so a Fabric server will send on them.
const INCOMING: [&str; 7] = [
    proto::SECRET,
    proto::STATE,
    proto::STATES,
    proto::REMOVE_STATE,
    proto::JOINED_GROUP,
    proto::ADD_GROUP,
    proto::REMOVE_GROUP,
];

fn glue() -> std::sync::MutexGuard<'static, Glue> {
    state().lock().unwrap_or_else(|e| e.into_inner())
}

/// Where voice chat keeps its settings: `<game home>/config`.
fn config_home() -> String {
    horizon_client::logging::game_home()
        .join("config")
        .to_string_lossy()
        .into_owned()
}

impl Game<'_> {
    fn fenrir_voice_on(&self) -> bool {
        self.settings.extras.pvp.fenrir.voice_chat && !self.has_singleplayer_server()
    }

    /// A new play session: a fresh voice session, and the server is asked for its secret.
    pub(in crate::game) fn fenrir_voice_joined(&mut self) {
        self.fenrir_voice_left();
        if !self.fenrir_voice_on() {
            return;
        }
        {
            let mut g = glue();
            g.world_open();
            g.cfg = Glue::load_config(&config_home());
        }
        let mut register = Vec::new();
        for (i, channel) in INCOMING.iter().enumerate() {
            if i > 0 {
                register.push(0);
            }
            register.extend_from_slice(channel.as_bytes());
        }
        self.fenrir_send("minecraft:register", register);
        let (channel, body) = Glue::handshake();
        self.fenrir_send(&channel, body);
        self.fenrir.voice_open = true;
    }

    /// The session ends: the voice socket closes with it.
    pub(in crate::game) fn fenrir_voice_left(&mut self) {
        if self.fenrir.voice_open {
            glue().world_close();
            self.fenrir.voice_open = false;
        }
    }

    /// A server's `voicechat:*` payload.
    pub(in crate::game) fn fenrir_voice_payload(&mut self, channel: &str, data: &[u8]) {
        if !self.fenrir.voice_open {
            return;
        }
        // The server's own address, for a voice server left on its default host.
        let host = self.server_address().map(|a| {
            let a = a.trim();
            match a.strip_prefix('[') {
                Some(v6) => v6.split(']').next().unwrap_or(v6).to_owned(),
                None => a.rsplit_once(':').map_or(a, |(h, _)| h).to_owned(),
            }
        });
        glue().on_net(channel, data, host.as_deref(), Instant::now());
    }

    /// A key on the keyboard: push-to-talk (V unless changed with `/svc ptt`) and mute (M).
    pub(in crate::game) fn fenrir_voice_key(&mut self, key: winit::keyboard::KeyCode, pressed: bool) {
        if !self.fenrir.voice_open {
            return;
        }
        // Typing in chat doesn't talk; a release always lets go.
        if pressed && (!self.playing() || self.command_prompt.is_some()) {
            return;
        }
        let note = glue().on_key(&format!("{key:?}"), pressed);
        if let Some(note) = note {
            Glue::save_config(&config_home(), &glue().cfg);
            self.system_message(Text::literal(format!("[voice] {note}")));
        }
    }

    /// `/svc …` and `/vcgroup …`: true when it was one, run here and not sent.
    pub(in crate::game) fn fenrir_voice_command(&mut self, command: &str) -> bool {
        let head = command.split_whitespace().next().unwrap_or("");
        if head != "svc" && head != "vcgroup" {
            return false;
        }
        if !self.fenrir_voice_on() {
            self.system_message(Text::literal(
                "[voice] Voice chat is off: turn it on in the Fenrir menu (Right Shift).",
            ));
            return true;
        }
        let (feedback, sends) = {
            let mut g = glue();
            let out = g.on_command(command);
            Glue::save_config(&config_home(), &g.cfg);
            out
        };
        if !feedback.is_empty() {
            self.system_message(Text::literal(format!("[voice] {feedback}")));
        }
        for (channel, body) in sends {
            self.fenrir_send(&channel, body);
        }
        true
    }

    /// Each frame: drive the session, open the audio once the server has voice chat, send what
    /// it queued and show its notes.
    pub(in crate::game) fn fenrir_voice_frame(&mut self) {
        if self.fenrir.voice_open && (self.remote.is_none() || !self.fenrir_voice_on()) {
            self.fenrir_voice_left();
        }
        if !self.fenrir.voice_open {
            return;
        }
        let (notes, sends) = {
            let mut g = glue();
            let mut notes = Vec::new();
            if g.session.is_some() && !self.fenrir.voice_audio {
                self.fenrir.voice_audio = true;
                notes.extend(g.start_audio());
            }
            g.on_frame(Instant::now());
            let mut sends = std::mem::take(&mut g.pending_sends);
            if std::mem::take(&mut g.reconnect_pending) {
                sends.push(Glue::handshake());
            }
            notes.append(&mut g.notes);
            (notes, sends)
        };
        for (channel, body) in sends {
            self.fenrir_send(&channel, body);
        }
        for note in notes {
            self.system_message(Text::literal(note));
        }
    }
}
