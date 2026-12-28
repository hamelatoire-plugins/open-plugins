//! The tape transport: a delay line whose read head slows to a halt, which drops the pitch
//! with it, and spins back up to live (ADR 0001).
//!
//! The write head always records the live input at the sample rate. The read head plays it
//! back at `speed`, a fraction of the sample rate: at 1 it stays on the live sample (zero
//! delay, bit for bit), below 1 it falls behind and the delay grows, which is what makes the
//! pitch fall. Once the speed is too low to hear, the head is put back on the live sample, so
//! a spin-up starts from the input and not from the old tape.

/// The stop time's range, in seconds.
pub const MIN_STOP_S: f32 = 0.2;
pub const MAX_STOP_S: f32 = 4.0;
/// The spin-up time's range, in seconds.
pub const MIN_SPIN_S: f32 = 0.1;
pub const MAX_SPIN_S: f32 = 2.0;
/// The most channels the engine holds; a mono input uses the first.
pub const MAX_CHANNELS: usize = 2;

/// Below this speed the tape is too slow to hear, so the output is silent and the head is put
/// back on the live sample.
const SILENT_SPEED: f64 = 0.05;
/// Above this speed the tape plays at full level.
const FULL_SPEED: f64 = 0.3;
/// How far the read head may lag the write head while the tape is still audible, in seconds.
/// The buffer holds this plus a margin, so a stop never reads past what was recorded.
const MAX_LAG_S: f64 = MAX_STOP_S as f64;
/// A lag this small while running is treated as zero, so a finished spin-up is bit exact.
const SNAP_SAMPLES: f64 = 0.05;

/// What the editor and the host set, read once per sample.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Settings {
    /// True while the tape is stopping or stopped (the footswitch is on).
    pub stopped: bool,
    /// Seconds for the transport to come to a halt.
    pub stop_s: f32,
    /// Seconds for it to spin back up to speed.
    pub spin_s: f32,
    /// 0 is a linear brake; 1 holds the speed up for longer and then drops it quickly, as a
    /// heavy reel does.
    pub curve: f32,
    /// Linear output gain. Exactly 1 leaves the sound alone.
    pub output_gain: f32,
}

impl Default for Settings {
    fn default() -> Self {
        Self { stopped: false, stop_s: 1.5, spin_s: 0.6, curve: 0.3, output_gain: 1.0 }
    }
}

pub struct TapeTransport {
    sample_rate: f64,
    buffers: [Vec<f32>; MAX_CHANNELS],
    len: u64,
    /// The absolute index of the sample being recorded this frame.
    head: u64,
    /// The absolute read position: the sample played back, in samples. `head - read` is the lag.
    read: f64,
    /// 0 when the tape runs, 1 when it has stopped; slews over the stop or spin time.
    phase: f64,
    /// The speed this frame, as a fraction of the sample rate.
    speed: f64,
}

impl TapeTransport {
    /// Allocates the tape. Call from `activate`, never from `process`.
    pub fn new(sample_rate: f64) -> Self {
        let len = ((MAX_LAG_S + 0.5) * sample_rate).ceil() as usize;
        let mut transport = Self {
            sample_rate,
            buffers: std::array::from_fn(|_| vec![0.0; len]),
            len: len as u64,
            head: len as u64,
            read: len as f64,
            phase: 0.0,
            speed: 1.0,
        };
        transport.reset();
        transport
    }

    /// Silences the tape and puts both heads on the live input.
    pub fn reset(&mut self) {
        for buffer in &mut self.buffers {
            buffer.fill(0.0);
        }
        self.read = self.head as f64;
        self.phase = 0.0;
        self.speed = 1.0;
    }

    /// The transport's speed this frame, from 0 (stopped) to 1 (running).
    pub fn speed(&self) -> f64 {
        self.speed
    }

    /// The tape's phase: 0 running, 1 stopped.
    pub fn phase(&self) -> f64 {
        self.phase
    }

    /// Processes one frame. `input` and `output` hold one sample per channel.
    pub fn process(&mut self, settings: &Settings, input: &[f32], output: &mut [f32]) {
        let channels = input.len().min(MAX_CHANNELS).min(output.len());

        // Record the live input first, so the read head can reach this frame's sample.
        let slot = (self.head % self.len) as usize;
        for c in 0..channels {
            let x = input[c];
            self.buffers[c][slot] = if x.is_finite() { x } else { 0.0 };
        }

        self.advance_phase(settings);
        let shape = 1.0 - self.phase.powf(1.0 + 2.0 * settings.curve as f64);
        let lag = self.head as f64 - self.read;
        let spinning = !settings.stopped;
        // While spinning up, the read head is pulled back to the live sample, so the tape
        // catches up with the input instead of staying delayed by the stop.
        let catch_up = if spinning { 4.0 / (settings.spin_s as f64 * self.sample_rate) } else { 0.0 };
        let mut speed = shape + catch_up * lag;

        if spinning && self.phase == 0.0 && lag.abs() < SNAP_SAMPLES {
            self.read = self.head as f64;
            speed = 1.0;
        }
        if speed < SILENT_SPEED {
            self.read = self.head as f64;
        }
        self.speed = speed;

        let lag = self.head as f64 - self.read;
        if lag < 0.0 {
            self.read = self.head as f64;
        }
        let floor = self.head.saturating_sub(self.len - 4);
        if (self.read as u64) < floor {
            self.read = floor as f64;
        }

        let gain = fade(speed) * settings.output_gain as f64;
        let lag = self.head as f64 - self.read;
        for c in 0..channels {
            let value = if lag == 0.0 { self.buffers[c][slot] as f64 } else { self.interpolate(c, self.read) };
            let sample = (value * gain) as f32;
            output[c] = if sample.abs() < 1.0e-30 { 0.0 } else { sample };
        }
        for extra in output.iter_mut().skip(channels) {
            *extra = 0.0;
        }

        self.read += speed;
        self.head += 1;
    }

    fn advance_phase(&mut self, settings: &Settings) {
        let target = if settings.stopped { 1.0 } else { 0.0 };
        if self.phase == target {
            return;
        }
        let time = if target > self.phase { settings.stop_s } else { settings.spin_s };
        let step = 1.0 / (time as f64 * self.sample_rate);
        if target > self.phase {
            self.phase = (self.phase + step).min(1.0);
        } else {
            self.phase = (self.phase - step).max(0.0);
        }
    }

    /// Four-point Lagrange interpolation at `position`, using only samples already recorded.
    /// Callers only ask for a position behind the head, so the nodes never reach past it.
    fn interpolate(&self, channel: usize, position: f64) -> f64 {
        let k = position.floor();
        let x = position - k;
        let base = k as u64;
        let nodes = [-2.0f64, -1.0, 0.0, 1.0];
        let mut sum = 0.0;
        for (i, node) in nodes.iter().enumerate() {
            let index = base.wrapping_add_signed(*node as i64);
            let y = self.buffers[channel][(index % self.len) as usize] as f64;
            let mut weight = 1.0;
            for (j, other) in nodes.iter().enumerate() {
                if i != j {
                    weight *= (x - other) / (node - other);
                }
            }
            sum += y * weight;
        }
        sum
    }
}

/// The level the tape plays at for a speed: full above `FULL_SPEED`, silent below
/// `SILENT_SPEED`, smoothed between.
fn fade(speed: f64) -> f64 {
    let t = ((speed - SILENT_SPEED) / (FULL_SPEED - SILENT_SPEED)).clamp(0.0, 1.0);
    if t >= 1.0 {
        1.0
    } else {
        t * t * (3.0 - 2.0 * t)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SR: f64 = 48_000.0;

    fn sine(hz: f64, n: usize) -> Vec<f32> {
        (0..n).map(|i| (2.0 * std::f64::consts::PI * hz * i as f64 / SR).sin() as f32 * 0.5).collect()
    }

    fn run(transport: &mut TapeTransport, settings: &Settings, input: &[f32]) -> Vec<f32> {
        let mut out = Vec::with_capacity(input.len());
        let mut frame = [0.0f32; 2];
        for &x in input {
            transport.process(settings, &[x, x], &mut frame);
            out.push(frame[0]);
        }
        out
    }

    #[test]
    fn running_tape_is_a_bit_exact_bypass() {
        let mut transport = TapeTransport::new(SR);
        let input: Vec<f32> = (0..20_000).map(|i| ((i * 7919) % 1000) as f32 / 500.0 - 1.0).collect();
        let out = run(&mut transport, &Settings::default(), &input);
        assert_eq!(out, input);
    }

    #[test]
    fn speed_falls_to_silence_within_the_stop_time() {
        let mut transport = TapeTransport::new(SR);
        let settings = Settings { stopped: true, stop_s: 1.0, ..Settings::default() };
        let input = sine(55.0, (SR * 1.5) as usize);
        let out = run(&mut transport, &settings, &input);
        assert!(transport.speed() < SILENT_SPEED || transport.phase() == 1.0);
        let tail = &out[out.len() - 4_800..];
        assert!(tail.iter().all(|s| s.abs() < 1.0e-6), "the stopped tape should be silent");
        assert!(out.iter().all(|s| s.is_finite()));
    }

    #[test]
    fn the_pitch_falls_as_the_tape_slows() {
        let mut transport = TapeTransport::new(SR);
        let settings = Settings { stopped: true, stop_s: 2.0, curve: 0.0, ..Settings::default() };
        let input = sine(110.0, (SR * 2.0) as usize);
        let out = run(&mut transport, &settings, &input);
        // Zero crossings in the first and the second 100 ms: the second window is slower.
        let window = (SR * 0.1) as usize;
        let crossings = |s: &[f32]| s.windows(2).filter(|w| w[0] < 0.0 && w[1] >= 0.0).count();
        let early = crossings(&out[window..2 * window]);
        let later = crossings(&out[5 * window..6 * window]);
        assert!(later < early, "early {early} later {later}");
    }

    #[test]
    fn spin_up_returns_to_a_bit_exact_bypass() {
        let mut transport = TapeTransport::new(SR);
        let stopped = Settings { stopped: true, stop_s: 0.3, spin_s: 0.3, ..Settings::default() };
        let running = Settings { stopped: false, ..stopped };
        let input = sine(82.0, (SR * 0.6) as usize);
        run(&mut transport, &stopped, &input);
        run(&mut transport, &running, &input);
        let more = sine(82.0, (SR * 3.0) as usize);
        let out = run(&mut transport, &running, &more);
        assert_eq!(&out[out.len() - 1_000..], &more[more.len() - 1_000..]);
    }

    #[test]
    fn nothing_non_finite_comes_out() {
        let mut transport = TapeTransport::new(SR);
        let settings = Settings { stopped: true, stop_s: 0.2, ..Settings::default() };
        let mut input = sine(40.0, 30_000);
        input[100] = f32::NAN;
        input[200] = f32::INFINITY;
        let out = run(&mut transport, &settings, &input);
        assert!(out.iter().all(|s| s.is_finite()));
    }

    #[test]
    fn a_higher_curve_holds_the_speed_up_for_longer() {
        let half_way = |curve: f32| {
            let mut transport = TapeTransport::new(SR);
            let settings = Settings { stopped: true, stop_s: 1.0, curve, ..Settings::default() };
            run(&mut transport, &settings, &sine(110.0, (SR * 0.5) as usize));
            transport.speed()
        };
        assert!((half_way(0.0) - 0.5).abs() < 0.001, "0 is an even brake: {}", half_way(0.0));
        assert!(half_way(0.5) > 0.7 && half_way(1.0) > 0.85, "{} and {}", half_way(0.5), half_way(1.0));
    }
}
