//! Which clock messages are due, and on which sample. MIDI clock is 24 ticks per quarter note.
//!
//! Tick `n` falls `n` ticks into the song, on the first sample at or after it, so the ticks stay
//! even whatever the block size. The messages come out in time order, and nothing here allocates.

/// Ticks per quarter note.
pub const TICKS_PER_BEAT: f64 = 24.0;
/// A song position counts in sixteenths, of six ticks each.
const TICKS_PER_SIXTEENTH: i64 = 6;
/// The furthest song position MIDI can say, in sixteenths: 14 bits.
const LAST_POSITION: i64 = (1 << 14) - 1;
/// How far, in beats, the position may be from where the last stretch ended before it counts as a
/// jump. A tempo that ramps inside a long block lands a little off; a loop moves much further.
pub const JUMP_BEATS: f64 = 1.0 / 32.0;
/// Allows for rounding when deciding which sample a tick lands on.
const SAMPLE_EPSILON: f64 = 1e-6;

/// A MIDI message that a clock is made of.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Message {
    Tick,
    /// Play from the song's start.
    Start,
    /// Play from the last song position.
    Continue,
    Stop,
    /// Go to this many sixteenths from the song's start.
    Position(u16),
}

impl Message {
    /// The MIDI bytes, and how many of them count.
    pub fn bytes(self) -> ([u8; 3], usize) {
        match self {
            Message::Tick => ([0xf8, 0, 0], 1),
            Message::Start => ([0xfa, 0, 0], 1),
            Message::Continue => ([0xfb, 0, 0], 1),
            Message::Stop => ([0xfc, 0, 0], 1),
            Message::Position(sixteenths) => ([0xf2, (sixteenths & 0x7f) as u8, (sixteenths >> 7 & 0x7f) as u8], 3),
        }
    }
}

/// A stretch of samples in a block, and where it is in the song.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Stretch {
    pub offset: u32,
    pub len: u32,
    /// The song position of its first sample, in quarter notes.
    pub beat: f64,
    pub samples_per_beat: f64,
}

#[derive(Debug, Clone, Copy, PartialEq)]
struct Running {
    /// Where the last stretch ended, in beats.
    expected_beat: f64,
    /// The next tick to send. Each is taken from here once, so rounding at a block's edge can
    /// neither repeat one nor lose one.
    next_tick: i64,
    /// Whether the Start or Continue that goes before `next_tick` is still to be sent.
    begins: bool,
}

#[derive(Debug, Clone, Default)]
pub struct Clock {
    running: Option<Running>,
}

impl Clock {
    /// Stops the devices that follow, if they were started.
    pub fn stop(&mut self, timing: u32, mut send: impl FnMut(u32, Message)) {
        if self.running.take().is_some_and(|r| !r.begins) {
            send(timing, Message::Stop);
        }
    }

    /// Sends what is due in a stretch, starting the devices or moving them first if the song has
    /// just started or jumped. `send` takes the sample in the block, and the message.
    pub fn run(&mut self, stretch: &Stretch, mut send: impl FnMut(u32, Message)) {
        let Stretch { offset, len, beat, samples_per_beat } = *stretch;
        let samples_per_tick = samples_per_beat / TICKS_PER_BEAT;
        if self.running.is_some_and(|r| (beat - r.expected_beat).abs() > JUMP_BEATS) {
            self.stop(offset, &mut send);
        }
        let mut running = self.running.unwrap_or_else(|| {
            // A device can only be sent to a sixteenth, so it starts on the next one.
            let tick = beat * TICKS_PER_BEAT - SAMPLE_EPSILON / samples_per_tick;
            let sixteenth = ((tick / TICKS_PER_SIXTEENTH as f64).ceil() as i64).max(0);
            if sixteenth > 0 {
                send(offset, Message::Position(sixteenth.min(LAST_POSITION) as u16));
            }
            Running { expected_beat: beat, next_tick: sixteenth * TICKS_PER_SIXTEENTH, begins: true }
        });
        loop {
            let from_start = (running.next_tick as f64 - beat * TICKS_PER_BEAT) * samples_per_tick;
            let at = ((from_start - SAMPLE_EPSILON).ceil() as i64).max(0);
            if at >= len as i64 {
                break;
            }
            let timing = offset + at as u32;
            if running.begins {
                running.begins = false;
                send(timing, if running.next_tick == 0 { Message::Start } else { Message::Continue });
            }
            send(timing, Message::Tick);
            running.next_tick += 1;
        }
        running.expected_beat = beat + len as f64 / samples_per_beat;
        self.running = Some(running);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const RATE: f64 = 48_000.0;

    /// Plays from `beat` for `samples` in blocks of `block`, and returns every message with its sample.
    fn play(clock: &mut Clock, mut beat: f64, bpm: f64, block: u32, samples: u32) -> Vec<(u32, Message)> {
        let samples_per_beat = RATE * 60.0 / bpm;
        let mut sent = Vec::new();
        let mut done = 0;
        while done < samples {
            let len = block.min(samples - done);
            clock.run(&Stretch { offset: 0, len, beat, samples_per_beat }, |at, message| {
                assert!(at < len, "outside its block");
                sent.push((done + at, message));
            });
            beat += len as f64 / samples_per_beat;
            done += len;
        }
        assert!(sent.windows(2).all(|w| w[0].0 <= w[1].0), "out of order");
        sent
    }

    fn ticks(sent: &[(u32, Message)]) -> Vec<u32> {
        sent.iter().filter(|(_, m)| *m == Message::Tick).map(|(at, _)| *at).collect()
    }

    #[test]
    fn ticks_land_on_the_exact_sample_at_any_tempo_and_block_size() {
        for bpm in [30.0, 97.3, 120.0, 300.0] {
            for block in [1, 37, 512, 4_096] {
                let sent = play(&mut Clock::default(), 0.0, bpm, block, 96_000);
                assert_eq!(sent[0], (0, Message::Start));
                let period = RATE * 60.0 / bpm / 24.0;
                let expected: Vec<u32> = (0..).map(|n| (n as f64 * period - 1e-6).ceil() as u32).take_while(|at| *at < 96_000).collect();
                assert_eq!(ticks(&sent), expected, "{bpm} BPM, blocks of {block}");
                assert_eq!(sent.len(), expected.len() + 1, "only a start and ticks");
            }
        }
    }

    #[test]
    fn starting_inside_the_song_sends_the_position_and_continues_on_its_sixteenth() {
        // Beat 5.1 is past sixteenth 20, so the devices go to 21, at beat 5.25: 3600 samples later.
        let sent = play(&mut Clock::default(), 5.1, 120.0, 512, 6_000);
        assert_eq!(sent[..3], [(0, Message::Position(21)), (3_600, Message::Continue), (3_600, Message::Tick)]);
        assert_eq!(ticks(&sent), [3_600, 4_600, 5_600]);
        // Exactly on one, it continues at once.
        let sent = play(&mut Clock::default(), 5.25, 120.0, 512, 10);
        assert_eq!(sent, [(0, Message::Position(21)), (0, Message::Continue), (0, Message::Tick)]);
    }

    #[test]
    fn a_count_in_before_the_song_starts_it_on_its_first_beat() {
        let sent = play(&mut Clock::default(), -1.0, 120.0, 512, 24_010);
        assert_eq!(sent, [(24_000, Message::Start), (24_000, Message::Tick)]);
    }

    #[test]
    fn a_loop_stops_the_devices_and_moves_them() {
        let mut clock = Clock::default();
        play(&mut clock, 4.0, 120.0, 512, 24_000);
        let sent = play(&mut clock, 4.0, 120.0, 512, 1_001);
        let moved = [(0, Message::Stop), (0, Message::Position(16)), (0, Message::Continue), (0, Message::Tick), (1_000, Message::Tick)];
        assert_eq!(sent, moved);
        let sent = play(&mut clock, 0.0, 120.0, 512, 10);
        assert_eq!(sent, [(0, Message::Stop), (0, Message::Start), (0, Message::Tick)]);
    }

    #[test]
    fn stopping_sends_one_stop_and_only_after_a_start() {
        let mut sent = Vec::new();
        let mut clock = Clock::default();
        clock.stop(0, |at, m| sent.push((at, m)));
        assert!(sent.is_empty());
        // Stopped before the sixteenth it was waiting for: nothing has been started.
        play(&mut clock, 5.1, 120.0, 100, 100);
        clock.stop(0, |at, m| sent.push((at, m)));
        assert!(sent.is_empty());
        play(&mut clock, 0.0, 120.0, 100, 100);
        clock.stop(7, |at, m| sent.push((at, m)));
        clock.stop(8, |at, m| sent.push((at, m)));
        assert_eq!(sent, [(7, Message::Stop)]);
    }

    #[test]
    fn the_messages_have_the_bytes_of_the_midi_standard() {
        let bytes = |m: Message| {
            let (bytes, len) = m.bytes();
            bytes[..len].to_vec()
        };
        assert_eq!(bytes(Message::Tick), [0xf8]);
        assert_eq!(bytes(Message::Start), [0xfa]);
        assert_eq!(bytes(Message::Continue), [0xfb]);
        assert_eq!(bytes(Message::Stop), [0xfc]);
        // The low seven bits first: 300 is 2 * 128 + 44.
        assert_eq!(bytes(Message::Position(300)), [0xf2, 44, 2]);
    }
}
