//! Ravenclaw's Ping Equalizer (MIT, `THIRD_PARTY_NOTICES.md`), ported: this client's packets wait
//! on their way out and on their way in, so its ping reads higher, to even a match out.
//!
//! `/pingequalizer` (or `/pe`) `add <ms>` adds a fixed delay; `total <ms>` keeps the whole ping at a
//! target, measuring the ping under the delay with its own ping requests; `off`; `status`. Each change
//! is said in public chat, as the mod does, and a server can turn it off
//! (`ravenclawspingequalizer:control`) or ask how it is set (`…:state_query`). It starts off on every
//! server.
//!
//! The delay is split in two, half on the way out (the writer thread, `queued_writer`) and the rest
//! on the way in (`receive_play`'s delay line). Only play packets wait; a disconnection doesn't.
use std::collections::BTreeMap;
use std::sync::Mutex;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, Instant};

/// `PingEqualizerState`'s limits.
const BASE_PING_MAX_AGE_MS: i64 = 1500;
const PING_REQUEST_COOLDOWN_MS: i64 = 1000;
const DELAY_UPDATE_MIN_INTERVAL_MS: i64 = 150;
const DELAY_HYSTERESIS_MS: i64 = 2;
const DELAY_QUANTUM_MS: i64 = 2;
const BASE_PING_ALPHA: f64 = 0.07;
const BASE_PING_MAX_STEP_MS: f64 = 25.0;
const BASE_FILTER_WINDOW: usize = 5;
pub const MAX_ADDED_PING_MS: i32 = 400;

/// The channels the mod's server side speaks on.
pub const CHANNEL_CONTROL: &str = "ravenclawspingequalizer:control";
pub const CHANNEL_STATE_QUERY: &str = "ravenclawspingequalizer:state_query";
pub const CHANNEL_STATE_RESPONSE: &str = "ravenclawspingequalizer:state_response";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mode {
    Off,
    Add,
    Total,
}
impl Mode {
    /// `Mode.name().toLowerCase()`, as the state response carries it.
    pub fn name(self) -> &'static str {
        match self {
            Mode::Off => "off",
            Mode::Add => "add",
            Mode::Total => "total",
        }
    }
}

#[derive(Clone, Copy, Default)]
struct Pending {
    out_ms: i64,
}

struct State {
    mode: Mode,
    add_amount: i32,
    total_target: i32,
    server_enabled: bool,
    current_delay_ms: i64,
    precise_delay: f64,
    last_delay_update_ms: i64,
    last_valid_base: i32,
    smoothed_base: f64,
    last_base_sample_ms: i64,
    last_ping_request_ms: i64,
    awaiting_base: bool,
    window: [i32; BASE_FILTER_WINDOW],
    window_count: usize,
    window_index: usize,
    pending: BTreeMap<i64, Pending>,
}
impl State {
    const fn new() -> Self {
        Self {
            mode: Mode::Off,
            add_amount: 0,
            total_target: 0,
            server_enabled: true,
            current_delay_ms: 0,
            precise_delay: 0.0,
            last_delay_update_ms: 0,
            last_valid_base: -1,
            smoothed_base: -1.0,
            last_base_sample_ms: 0,
            last_ping_request_ms: 0,
            awaiting_base: false,
            window: [0; BASE_FILTER_WINDOW],
            window_count: 0,
            window_index: 0,
            pending: BTreeMap::new(),
        }
    }
}

static STATE: Mutex<State> = Mutex::new(State::new());
/// The delay's halves the network threads read, in ms (0 while off).
static OUT_MS: AtomicU64 = AtomicU64::new(0);
static IN_MS: AtomicU64 = AtomicU64::new(0);

fn state() -> std::sync::MutexGuard<'static, State> {
    STATE.lock().unwrap_or_else(std::sync::PoisonError::into_inner)
}

/// `Util.getMillis`: a monotonic clock in ms, the time ping requests carry.
pub fn now_ms() -> i64 {
    static START: std::sync::OnceLock<Instant> = std::sync::OnceLock::new();
    START.get_or_init(Instant::now).elapsed().as_millis() as i64 + 1
}

/// How long a play packet waits on its way out now.
pub fn outbound_delay() -> Duration {
    Duration::from_millis(OUT_MS.load(Ordering::Relaxed))
}
/// How long a play packet waits on its way in now.
pub fn inbound_delay() -> Duration {
    Duration::from_millis(IN_MS.load(Ordering::Relaxed))
}

/// `syncConnectionHandlerState` and the portions the handler reads: the delay is applied only
/// while a mode is on and the server allows it.
fn publish(s: &State) {
    let on = s.mode != Mode::Off && s.server_enabled;
    let total = if on { s.current_delay_ms.max(0) } else { 0 };
    let out = total / 2;
    OUT_MS.store(out as u64, Ordering::Relaxed);
    IN_MS.store((total - out) as u64, Ordering::Relaxed);
}

fn clamp_added(v: i32) -> i32 {
    v.clamp(0, MAX_ADDED_PING_MS)
}

fn quantize(delay: f64) -> i64 {
    if delay <= 0.0 {
        return 0;
    }
    let rounded = delay.round() as i64;
    ((rounded + DELAY_QUANTUM_MS / 2) / DELAY_QUANTUM_MS * DELAY_QUANTUM_MS).max(0)
}

fn reset_measurement(s: &mut State) {
    s.pending.clear();
    s.awaiting_base = false;
    s.last_ping_request_ms = 0;
    s.last_valid_base = -1;
    s.smoothed_base = -1.0;
    s.last_base_sample_ms = 0;
    s.window_count = 0;
    s.window_index = 0;
}

fn set_off_locked(s: &mut State) {
    s.mode = Mode::Off;
    s.current_delay_ms = 0;
    s.precise_delay = 0.0;
    reset_measurement(s);
    publish(s);
}

pub fn set_off() {
    set_off_locked(&mut state());
}

/// A server's control payload.
pub fn set_server_enabled(enabled: bool) {
    let mut s = state();
    s.server_enabled = enabled;
    if enabled {
        publish(&s);
    } else {
        set_off_locked(&mut s);
    }
}

/// A new connection or the end of one: the server allows it again, and it is off.
pub fn reset_server_control() {
    let mut s = state();
    s.server_enabled = true;
    set_off_locked(&mut s);
}

pub fn server_enabled() -> bool {
    state().server_enabled
}
pub fn mode() -> Mode {
    state().mode
}
pub fn is_adding(amount: i32) -> bool {
    let s = state();
    s.mode == Mode::Add && s.add_amount == amount.max(0)
}
pub fn is_total_target(amount: i32) -> bool {
    let s = state();
    s.mode == Mode::Total && s.total_target == amount.max(0)
}

pub fn set_add(amount: i32) {
    let mut s = state();
    if !s.server_enabled {
        set_off_locked(&mut s);
        return;
    }
    s.mode = Mode::Add;
    s.add_amount = clamp_added(amount);
    s.precise_delay = f64::from(s.add_amount);
    s.current_delay_ms = quantize(s.precise_delay);
    s.last_delay_update_ms = now_ms();
    publish(&s);
}

/// `setTotalPing`, with the tab list's latency for this player (`initial`) as the first guess;
/// returns the ping request to send now.
pub fn set_total(amount: i32, initial: Option<i32>) -> Option<i64> {
    let mut s = state();
    if !s.server_enabled {
        set_off_locked(&mut s);
        return None;
    }
    let target = amount.max(0);
    let same = s.mode == Mode::Total && target == s.total_target;
    s.mode = Mode::Total;
    s.total_target = target;
    let now = now_ms();
    if !same {
        reset_measurement(&mut s);
    }
    s.last_delay_update_ms = now;
    let mut base = calibrated_base(&s);
    if let Some(latency) = initial.filter(|l| *l >= 0) {
        base = base.max(latency);
    }
    if base >= 0 {
        seed_base(&mut s, base);
        let wanted = f64::from(clamp_added((s.total_target - base).max(0)));
        if !same || wanted > s.precise_delay {
            s.precise_delay = wanted;
        }
        s.current_delay_ms = quantize(s.precise_delay);
    } else if !same {
        s.precise_delay = f64::from(clamp_added(s.total_target));
        s.current_delay_ms = quantize(s.precise_delay);
    }
    let ping = request_ping(&mut s, true);
    publish(&s);
    ping
}

fn calibrated_base(s: &State) -> i32 {
    let base = if s.smoothed_base >= 0.0 {
        s.smoothed_base
    } else {
        f64::from(s.last_valid_base)
    };
    base.round() as i32
}

fn seed_base(s: &mut State, base: i32) {
    if base < 0 {
        return;
    }
    s.last_valid_base = s.last_valid_base.max(base);
    s.smoothed_base = if s.smoothed_base < 0.0 {
        f64::from(base)
    } else {
        s.smoothed_base.max(f64::from(base))
    };
    s.last_base_sample_ms = now_ms();
}

fn fresh_base(s: &State, now: i64) -> bool {
    s.last_valid_base >= 0 && now - s.last_base_sample_ms <= BASE_PING_MAX_AGE_MS
}

/// `requestPingIfNeeded`: the time a new ping request carries, recorded as sent.
fn request_ping(s: &mut State, force: bool) -> Option<i64> {
    let now = now_ms();
    if !force
        && (fresh_base(s, now)
            || s.awaiting_base && now - s.last_ping_request_ms < PING_REQUEST_COOLDOWN_MS)
    {
        return None;
    }
    // Requests whose answer never came are forgotten.
    s.pending.retain(|sent, _| now - sent < 10_000);
    // `onPingSent`: only while on.
    if s.mode != Mode::Off {
        let out_ms = s.current_delay_ms / 2;
        s.pending.insert(now, Pending { out_ms });
        s.last_ping_request_ms = now;
        s.awaiting_base = true;
    }
    Some(now)
}

/// Each client tick while connected (`updateDelay`): returns a ping request to send.
pub fn tick(connected: bool) -> Option<i64> {
    let mut s = state();
    if !s.server_enabled || s.mode == Mode::Off {
        s.current_delay_ms = 0;
        publish(&s);
        return None;
    }
    if s.mode == Mode::Add {
        s.precise_delay = f64::from(clamp_added(s.add_amount));
        s.current_delay_ms = quantize(s.precise_delay);
        publish(&s);
        return None;
    }
    if !connected {
        return None;
    }
    let now = now_ms();
    let ping = request_ping(&mut s, false);
    if fresh_base(&s, now) {
        let base = calibrated_base(&s);
        let target = if s.total_target > 0 {
            s.total_target
        } else {
            base
        };
        if target > 0 {
            let wanted = i64::from(clamp_added((target - base).max(0)));
            adjust_smoothly(&mut s, wanted);
            let quantized = quantize(s.precise_delay);
            set_current_quantized(&mut s, now, quantized);
        }
    }
    publish(&s);
    ping
}

fn adjust_smoothly(s: &mut State, target: i64) {
    let diff = target as f64 - s.precise_delay;
    let size = diff.abs();
    if size < 0.01 {
        s.precise_delay = target as f64;
        return;
    }
    let urgency = (size / 20.0).min(1.0);
    let rate = 0.3 + 0.7 * urgency;
    let step = size.min(0.5_f64.max((size * rate).min(60.0)));
    s.precise_delay += step.copysign(diff);
    if (target as f64 - s.precise_delay).abs() < 0.5 {
        s.precise_delay = target as f64;
    }
}

fn set_current_quantized(s: &mut State, now: i64, value: i64) {
    let change = (value - s.current_delay_ms).abs();
    if change == 0 {
        return;
    }
    let big = change >= DELAY_QUANTUM_MS * 3;
    let worth = change >= DELAY_HYSTERESIS_MS;
    let due = now - s.last_delay_update_ms >= DELAY_UPDATE_MIN_INTERVAL_MS;
    if big || worth && due {
        s.current_delay_ms = value;
        s.last_delay_update_ms = now;
    }
}

/// A pong the network thread just read, before it waits on its way in (`handlePingResult`):
/// the ping under the delay is the round trip less the part this ping waited on its way out.
pub fn pong_arrived(time: i64) {
    let mut s = state();
    let Some(p) = s.pending.remove(&time) else {
        return;
    };
    let rtt = (now_ms() - time).max(0);
    let base = (rtt - p.out_ms).max(0) as i32;
    let Some(base) = push_base(&mut s, base) else {
        s.awaiting_base = false;
        return;
    };
    s.last_valid_base = base;
    let mut sample = f64::from(base);
    if s.smoothed_base >= 0.0 {
        sample = sample.clamp(
            s.smoothed_base - BASE_PING_MAX_STEP_MS,
            s.smoothed_base + BASE_PING_MAX_STEP_MS,
        );
    }
    s.smoothed_base = if s.smoothed_base < 0.0 {
        sample
    } else {
        s.smoothed_base * (1.0 - BASE_PING_ALPHA) + sample * BASE_PING_ALPHA
    };
    s.last_base_sample_ms = now_ms();
    s.awaiting_base = false;
}

/// `pushBaseEstimate`: the median of the last few samples.
fn push_base(s: &mut State, base: i32) -> Option<i32> {
    if base < 0 {
        return None;
    }
    s.window[s.window_index] = base;
    s.window_index = (s.window_index + 1) % BASE_FILTER_WINDOW;
    s.window_count = (s.window_count + 1).min(BASE_FILTER_WINDOW);
    let mut sorted = s.window[..s.window_count].to_vec();
    sorted.sort_unstable();
    Some(sorted[s.window_count / 2])
}

/// The numbers a server's state query gets back: (enabled, mode, delay, base, total).
pub fn report() -> (bool, Mode, i32, i32, i32) {
    let s = state();
    let base = s.last_valid_base.max(0);
    (
        s.server_enabled,
        s.mode,
        s.current_delay_ms as i32,
        base,
        base + s.current_delay_ms as i32,
    )
}

/// `getStatusMessage`.
pub fn status_message() -> String {
    let s = state();
    if !s.server_enabled {
        return "Ping Equalizer: disabled by server".into();
    }
    let mode = match s.mode {
        Mode::Off => return "Ping Equalizer: OFF".into(),
        Mode::Add => format!("ADD {}ms", s.add_amount),
        Mode::Total => format!("TOTAL {}ms", s.total_target),
    };
    if s.mode == Mode::Add {
        return format!("Ping Equalizer: {mode} | Added: {}ms", s.current_delay_ms);
    }
    if !fresh_base(&s, now_ms()) {
        return format!("Ping Equalizer: {mode} | Measuring base ping...");
    }
    let base = s.smoothed_base.round() as i32;
    let added = s.current_delay_ms as i32;
    format!(
        "Ping Equalizer: {mode} | Base: {base}ms | Added: {added}ms | Total: {}ms",
        base + added
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn delays_round_to_two_milliseconds() {
        assert_eq!(quantize(-3.0), 0);
        assert_eq!(quantize(0.0), 0);
        assert_eq!(quantize(49.0), 50);
        assert_eq!(quantize(50.4), 50);
        assert_eq!(quantize(51.0), 52);
    }

    #[test]
    fn the_base_ping_is_the_median_of_the_last_five() {
        let mut s = State::new();
        for (sample, median) in [(40, 40), (200, 200), (42, 42), (41, 42), (39, 41), (43, 42)] {
            assert_eq!(push_base(&mut s, sample), Some(median));
        }
    }
}
