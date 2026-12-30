//! The built-in rooms, halls and plates, worked out here rather than recorded (ADR 0014). Off the
//! audio thread.
//!
//! **A room** is a box. Its first echoes come from the mirror images of the source in its walls, each
//! as late, as quiet and as dull as its path makes it. They get denser until they can't be told apart,
//! and from there on they're noise with the same energy, fading at the room's reverb time for each
//! frequency. **A plate** is the same in two dimensions, with a twist: in a thin sheet of steel, high
//! frequencies travel faster than low ones, so every echo is a short falling chirp.
//!
//! There's no direct sound in any of them. That's what Mix's dry sound is, and a second one a little
//! later would thin it out.

use crate::frames;
use convolution::ir::Ir;
use realfft::num_complex::Complex32;
use realfft::RealFftPlanner;
use std::f32::consts::{FRAC_PI_2, PI};

/// What the saved path starts with when it's a built-in room's and not a file's. Saved in sessions,
/// so it never changes.
const PREFIX: &str = "built-in:";
/// The rate they're worked out at. The loader resamples them, as it does a file.
const RATE: f32 = 48_000.0;
/// The speed of sound in air, in metres per second.
const SPEED: f32 = 343.0;
/// ln(1000), the 60 dB of a reverb time.
const LN_60_DB: f32 = 6.907_755;

/// How many smaller echoes a wall scatters one into.
const GRAINS: usize = 24;

/// A built-in room, hall or plate.
pub struct Room {
    /// Saved in sessions, so it never changes.
    pub id: &'static str,
    pub name: &'static str,
    pub kind: Kind,
    /// The reverb time at 125 Hz, 1 kHz and 8 kHz, in seconds.
    seconds: [f32; 3],
    /// Where the highs start to be missing from the start, in Hz.
    bright_hz: f32,
    seed: u32,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Kind {
    /// Its length, width and height in metres.
    Room([f32; 3]),
    Hall([f32; 3]),
    /// Its length and width in metres.
    Plate([f32; 2]),
}

impl Kind {
    /// The heading it's under in the menu.
    pub fn heading(self) -> &'static str {
        match self {
            Kind::Room(_) => "Rooms",
            Kind::Hall(_) => "Halls",
            Kind::Plate(_) => "Plates",
        }
    }
}

/// Every built-in room, in the menu's order. An id and what it sounds like are saved in sessions, so
/// a released one is never changed: add another instead.
pub const ROOMS: [Room; 8] = [
    Room {
        id: "wooden-room",
        name: "Wooden room",
        kind: Kind::Room([6.2, 4.9, 2.9]),
        seconds: [0.45, 0.38, 0.28],
        bright_hz: 7_000.0,
        seed: 1,
    },
    Room {
        id: "live-room",
        name: "Live room",
        kind: Kind::Room([11.3, 8.4, 5.1]),
        seconds: [0.9, 0.85, 0.55],
        bright_hz: 9_000.0,
        seed: 2,
    },
    Room {
        id: "echo-chamber",
        name: "Echo chamber",
        kind: Kind::Room([6.8, 4.3, 3.4]),
        seconds: [1.9, 1.7, 0.9],
        bright_hz: 10_000.0,
        seed: 3,
    },
    Room {
        id: "small-hall",
        name: "Small hall",
        kind: Kind::Hall([21.0, 13.6, 8.2]),
        seconds: [1.5, 1.35, 0.8],
        bright_hz: 6_000.0,
        seed: 4,
    },
    Room {
        id: "concert-hall",
        name: "Concert hall",
        kind: Kind::Hall([44.0, 23.5, 17.8]),
        seconds: [2.6, 2.2, 1.1],
        bright_hz: 6_000.0,
        seed: 5,
    },
    Room {
        id: "cathedral",
        name: "Cathedral",
        kind: Kind::Hall([92.0, 31.0, 27.0]),
        seconds: [7.0, 5.8, 1.7],
        bright_hz: 4_500.0,
        seed: 6,
    },
    Room {
        id: "bright-plate",
        name: "Bright plate",
        kind: Kind::Plate([2.0, 1.0]),
        seconds: [2.8, 2.3, 1.4],
        bright_hz: 14_000.0,
        seed: 7,
    },
    Room { id: "dark-plate", name: "Dark plate", kind: Kind::Plate([2.0, 1.0]), seconds: [2.0, 1.4, 0.6], bright_hz: 6_000.0, seed: 8 },
];

/// Whether a saved path is a built-in room's.
pub fn is_built_in(path: &str) -> bool {
    path.starts_with(PREFIX)
}

/// The built-in room a saved path names, or `None` for a file, or a room this version doesn't have.
pub fn find(path: &str) -> Option<&'static Room> {
    let id = path.strip_prefix(PREFIX)?;
    ROOMS.iter().find(|r| r.id == id)
}

/// The path of the built-in room `direction` places after `path`'s, going round at the ends.
pub fn neighbour(path: &str, direction: isize) -> String {
    let at = find(path).and_then(|room| ROOMS.iter().position(|r| r.id == room.id)).unwrap_or(0);
    ROOMS[(at as isize + direction).rem_euclid(ROOMS.len() as isize) as usize].path()
}

/// Repeatable random numbers.
struct Random(u32);

impl Random {
    fn new(seed: u32) -> Self {
        Self(seed.wrapping_mul(747_796_405).wrapping_add(2_891_336_453) | 1)
    }

    /// From -1 to 1, evenly.
    fn even(&mut self) -> f32 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 17;
        self.0 ^= self.0 << 5;
        self.0 as f32 / u32::MAX as f32 * 2.0 - 1.0
    }

    /// Close to a normal distribution, with a variance of 1.
    fn normal(&mut self) -> f32 {
        // Each has a variance of 1/3.
        (0..6).map(|_| self.even()).sum::<f32>() * 0.5f32.sqrt()
    }
}

/// How far a crossfade from the echoes to the noise is, as an angle: 0 before `from`, a right angle
/// after `to`. The cosine and the sine of it are the two gains, so the energy stays the same.
fn crossfade(x: f32, from: f32, to: f32) -> f32 {
    ((x - from) / (to - from)).clamp(0.0, 1.0) * FRAC_PI_2
}

impl Room {
    /// What a session saves for it.
    pub fn path(&self) -> String {
        format!("{PREFIX}{}", self.id)
    }

    /// Its size in words, for the hover text.
    pub fn describe(&self) -> String {
        match self.kind {
            Kind::Room([l, w, h]) | Kind::Hall([l, w, h]) => {
                format!("A box of {l:.0} by {w:.0} by {h:.0} metres that rings for {:.1} s", self.seconds[1])
            }
            Kind::Plate([l, w]) => format!("A steel plate of {l:.0} by {w:.0} metres that rings for {:.1} s", self.seconds[1]),
        }
    }

    /// The reverb time at a frequency, in seconds, on a line between the three through octaves.
    fn seconds_at(&self, hz: f32) -> f32 {
        let octaves = (hz.max(1.0) / 125.0).log2() / 3.0;
        let [low, mid, high] = self.seconds;
        // Past 8 kHz the air takes more and more.
        match octaves {
            o if o <= 0.0 => low,
            o if o <= 1.0 => low * (mid / low).powf(o),
            o => mid * (high / mid).powf(o - 1.0),
        }
    }

    /// Its response, in stereo, with an energy of 1.
    pub fn response(&self) -> Ir {
        // Until the longest of it is 65 dB down.
        let len = (self.seconds[0].max(self.seconds[1]) * 1.1 * RATE) as usize;
        let mut channels = match self.kind {
            Kind::Room(size) | Kind::Hall(size) => self.room(size, len),
            Kind::Plate(size) => self.plate(size, len),
        };
        let fade = len / 10;
        for c in &mut channels {
            for (i, v) in c[len - fade..].iter_mut().enumerate() {
                *v *= 0.5 + 0.5 * (PI * i as f32 / fade as f32).cos();
            }
        }
        let energy = channels.iter().map(|c| c.iter().map(|v| v * v).sum::<f32>()).fold(0.0, f32::max);
        let gain = 1.0 / energy.sqrt();
        channels.iter_mut().flatten().for_each(|v| *v *= gain);
        Ir { channels, sample_rate: RATE }
    }

    /// Two channels of noise with a variance of 1, the same in the lows and unalike above, as two
    /// microphones a hand's breadth apart hear a room.
    fn noise(&self, len: usize) -> Vec<Vec<f32>> {
        let mut random = Random::new(self.seed);
        let shared: Vec<f32> = (0..len).map(|_| random.normal()).collect();
        // The two sides of a first-order crossover have energies that add up to 1 at every frequency.
        let step = 1.0 - (-2.0 * PI * 250.0 / RATE).exp();
        (0..2)
            .map(|_| {
                let (mut low, mut own_low) = (0.0, 0.0);
                let mix = |shared: &f32| {
                    let own = random.normal();
                    low += step * (shared - low);
                    own_low += step * (own - own_low);
                    low + own - own_low
                };
                shared.iter().map(mix).collect()
            })
            .collect()
    }

    /// The gain for the highs that are missing from the start, and for what's too low to be heard.
    fn tone(&self, hz: f32) -> f32 {
        let low = (hz / 35.0).powi(2);
        low / (1.0 + low) / (1.0 + (hz / self.bright_hz).powi(2)).sqrt()
    }

    fn room(&self, [length, width, height]: [f32; 3], len: usize) -> Vec<Vec<f32>> {
        let volume = length * width * height;
        let walls = 2.0 * (length * width + length * height + width * height);
        // The echoes merge at about the square root of the volume, in milliseconds.
        let merge = volume.sqrt() / 1000.0;
        let (from, to) = (0.15 * merge, 2.0 * merge);
        // Walls scatter: each one an echo meets spreads it over this much more time, in seconds.
        let scatter = 0.08 * 4.0 * volume / walls / SPEED;
        // What a wall leaves of an echo, for the reverb time in the mids and the mean path between walls.
        let kept = (-LN_60_DB * 4.0 * volume / walls / (SPEED * self.seconds[1])).exp();

        let source = [0.31 * length, 0.44 * width, (0.4 * height).min(1.6)];
        let listener = [0.67 * length, 0.53 * width, (0.45 * height).min(1.8)];
        let direct = distance(source, listener) / SPEED;
        let reach = SPEED * (direct + to);
        let mut random = Random::new(self.seed ^ 0x5bd1_e995);
        // The echoes by how many walls they met, so that each lot is as dull as it should be.
        let mut by_walls = vec![[vec![0.0f32; len], vec![0.0f32; len]]; 1];
        let images = |size: f32| {
            let most = (reach / (2.0 * size)).ceil() as i32 + 1;
            (-most..=most).flat_map(|n| [(n, false), (n, true)])
        };
        // Where the image is along one side of the room, and how many times each wall of the two is between.
        let place = |(n, mirrored): (i32, bool), size: f32, at: f32| {
            let position = 2.0 * n as f32 * size + if mirrored { -at } else { at };
            (position, (n - mirrored as i32).unsigned_abs(), n.unsigned_abs())
        };
        for x in images(length) {
            for y in images(width) {
                for z in images(height) {
                    let ((px, x0, x1), (py, y0, y1), (pz, floor, ceiling)) =
                        (place(x, length, source[0]), place(y, width, source[1]), place(z, height, source[2]));
                    let met = (x0 + x1 + y0 + y1 + floor + ceiling) as usize;
                    // Walls are never quite flat. Without this, a perfect box rings like a tin.
                    let uneven = 0.12 * met as f32;
                    let image = [px + uneven * random.even(), py + uneven * random.even(), pz + uneven * random.even()];
                    if met == 0 || distance(image, listener) > reach {
                        continue;
                    }
                    if by_walls.len() <= met {
                        by_walls.resize(met + 1, [vec![0.0; len], vec![0.0; len]]);
                    }
                    // The seats or the carpet take half of what meets them.
                    let strength = kept.powi(met as i32) * 0.5f32.powi(floor as i32);
                    // A third of the energy stays in the echo, and the rest is scattered after it.
                    let mut grains = [(0.0, (1.0f32 / 3.0).sqrt()); GRAINS + 1];
                    for grain in &mut grains[1..] {
                        let late = 0.5 + 0.5 * random.even();
                        *grain = (scatter * met as f32 * late, random.normal() * (2.0f32 / 3.0 / GRAINS as f32).sqrt());
                    }
                    for (side, out) in [-1.0f32, 1.0].into_iter().zip(&mut by_walls[met]) {
                        // Two microphones 20 cm apart, each turned 55 degrees out.
                        let mic = [listener[0], listener[1] + 0.1 * side, listener[2]];
                        let path = distance(image, mic).max(0.5);
                        let (sin, cos) = 55f32.to_radians().sin_cos();
                        let facing = (side * sin * (image[1] - mic[1]) - cos * (image[0] - mic[0])) / path;
                        let gain = strength / path * (0.5 + 0.5 * facing);
                        for (late, share) in grains {
                            let seconds = path / SPEED - direct + late;
                            add_click(out, seconds * RATE, gain * share * crossfade(seconds, from, to).cos());
                        }
                    }
                }
            }
        }

        // The dullest have met the most walls, and go through the filter the most times.
        let step = 1.0 - (-2.0 * PI * self.wall_hz() / RATE).exp();
        let mut channels = vec![vec![0.0f32; len]; 2];
        for lot in by_walls.iter().rev() {
            for (channel, echoes) in channels.iter_mut().zip(lot) {
                let mut low = 0.0;
                for (v, e) in channel.iter_mut().zip(echoes) {
                    *v += e;
                    low += step * (*v - low);
                    *v = low;
                }
            }
        }
        // The energy of all those images in one sample, had they gone on, a third of it for the
        // microphones' pattern. `SPEED * SPEED` of their number and of their quietness cancel out.
        let level = (4.0 * PI * SPEED / volume / 3.0 / RATE).sqrt();
        let size = 1024;
        let hz: Vec<f32> = frames::frequencies(RATE, size).collect();
        let rates: Vec<f32> = hz.iter().map(|&hz| LN_60_DB / self.seconds_at(hz)).collect();
        let tones: Vec<f32> = hz.iter().map(|&hz| self.tone(hz) * level).collect();
        for (channel, noise) in channels.iter_mut().zip(self.noise(len)) {
            let late = frames::shape(&noise, RATE, size, |seconds, gains| {
                for ((g, rate), tone) in gains.iter_mut().zip(&rates).zip(&tones) {
                    *g = tone * (-rate * (seconds.max(0.0) + direct)).exp();
                }
            });
            for (i, (v, late)) in channel.iter_mut().zip(late).enumerate() {
                *v += late * crossfade(i as f32 / RATE, from, to).sin();
            }
        }
        channels
    }

    /// The frequency from which a wall takes the highs of an echo.
    fn wall_hz(&self) -> f32 {
        self.bright_hz * 1.6
    }

    fn plate(&self, [length, width]: [f32; 2], len: usize) -> Vec<Vec<f32>> {
        // For half a millimetre of steel: how a bending wave's speed grows with frequency.
        let stiffness = 0.866f32;
        // How fast the sound at a frequency travels, in metres per second.
        let speed = |hz: f32| 2.0 * stiffness * (2.0 * PI * hz.max(1.0)).sqrt();
        // The echoes from this near are worked out, and turn into noise by its end, in metres.
        let reach = 5.0f32;
        let (from, to) = (0.2 * reach, reach);
        let area = length * width;
        let driver = [0.42 * length, 0.55 * width];
        let pickups = [[0.17 * length, 0.37 * width], [0.79 * length, 0.31 * width]];

        let size = 16_384;
        let ifft = RealFftPlanner::<f32>::new().plan_fft_inverse(size);
        let mut random = Random::new(self.seed ^ 0x5bd1_e995);
        // The edges' unevenness is the same for both pickups.
        let most = (reach / length.min(width)) as i32 + 2;
        let mut images = Vec::new();
        for nx in -most..=most {
            for ny in -most..=most {
                for (mx, my) in [(1.0, 1.0), (1.0, -1.0), (-1.0, 1.0), (-1.0, -1.0)] {
                    let mut place = |n: i32, mirror: f32, size: f32, at: f32| {
                        2.0 * n as f32 * size + mirror * at + if n == 0 && mirror > 0.0 { 0.0 } else { 0.03 * random.even() }
                    };
                    let image = [place(nx, mx, length, driver[0]), place(ny, my, width, driver[1])];
                    // A held edge turns a wave over.
                    images.push((image, mx * my));
                }
            }
        }
        let frame = 512;
        let hz: Vec<f32> = frames::frequencies(RATE, frame).collect();
        // The energy of all those images in one sample, had they gone on.
        let level = (2.0 * PI / area / RATE).sqrt();
        let noise = self.noise(len);
        pickups
            .iter()
            .zip(noise)
            .map(|(pickup, noise)| {
                let mut spectrum = vec![Complex32::default(); size / 2 + 1];
                for (image, sign) in &images {
                    let path = (image[0] - pickup[0]).hypot(image[1] - pickup[1]);
                    if path >= reach {
                        continue;
                    }
                    let weight = sign * crossfade(path, from, to).cos() / path.max(0.1).sqrt();
                    for (bin, s) in spectrum.iter_mut().enumerate().skip(1) {
                        let hz = bin as f32 * RATE / size as f32;
                        let speed = speed(hz);
                        let fade = (-LN_60_DB * path / speed / self.seconds_at(hz)).exp();
                        let gain = weight * fade * self.tone(hz) / speed.sqrt();
                        *s += Complex32::from_polar(gain / size as f32, -path * (2.0 * PI * hz).sqrt() / stiffness);
                    }
                }
                spectrum[size / 2].im = 0.0;
                let mut early = ifft.make_output_vec();
                let _ = ifft.process(&mut spectrum, &mut early);
                let mut out = frames::shape(&noise, RATE, frame, |seconds, gains| {
                    let seconds = seconds.max(0.0);
                    for (g, &hz) in gains.iter_mut().zip(&hz) {
                        let grown = crossfade(seconds * speed(hz), from, to).sin();
                        *g = level * grown * self.tone(hz) * (-LN_60_DB * seconds / self.seconds_at(hz)).exp();
                    }
                });
                for (o, e) in out.iter_mut().zip(early) {
                    *o += e;
                }
                out
            })
            .collect()
    }
}

fn distance(a: [f32; 3], b: [f32; 3]) -> f32 {
    a.iter().zip(b).map(|(a, b)| (a - b) * (a - b)).sum::<f32>().sqrt()
}

/// Adds a click at `at` samples, which can be between two of them.
fn add_click(out: &mut [f32], at: f32, gain: f32) {
    const REACH: i32 = 12;
    let nearest = at.floor() as i32;
    for i in nearest - REACH + 1..=nearest + REACH {
        let d = i as f32 - at;
        let Some(v) = usize::try_from(i).ok().and_then(|i| out.get_mut(i)) else { continue };
        let sinc = if d.abs() < 1e-6 { 1.0 } else { (PI * d).sin() / (PI * d) };
        *v += gain * sinc * (0.5 + 0.5 * (PI * d / REACH as f32).cos());
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::decay::reverb_seconds;

    /// What's within about a third of an octave of `hz`.
    fn band(x: &[f32], hz: f32) -> Vec<f32> {
        let size = 4_096;
        let gains: Vec<f32> = frames::frequencies(RATE, size).map(|f| (-(f.max(1.0) / hz).log2().powi(2) * 18.0).exp()).collect();
        frames::shape(x, RATE, size, |_, g| g.copy_from_slice(&gains))
    }

    fn energy(x: &[f32]) -> f32 {
        x.iter().map(|v| v * v).sum()
    }

    /// Run with `--nocapture` to see each room's numbers.
    #[test]
    fn every_room_rings_as_long_as_it_says_at_each_frequency() {
        for room in &ROOMS {
            let start = std::time::Instant::now();
            let ir = room.response();
            let took = start.elapsed().as_secs_f32();
            let mut line = format!("{:14} {:5.2} s, made in {:.0} ms.", room.name, ir.seconds(), took * 1000.0);
            for (hz, expected) in [125.0, 1_000.0, 8_000.0].into_iter().zip(room.seconds) {
                let part = Ir { channels: ir.channels.iter().map(|c| band(c, hz)).collect(), sample_rate: RATE };
                let measured = reverb_seconds(&part);
                line += &format!(" {hz} Hz: {measured:.2} s of {expected:.2}.");
                // Few modes make up the lows of a small room, so chance has more say there.
                let tolerance = if hz < 500.0 { 0.25 } else { 0.1 };
                assert!((measured / expected - 1.0).abs() < tolerance, "{line}");
            }
            println!("{line}");
        }
    }

    #[test]
    fn every_room_is_even_wide_and_as_loud_as_the_others() {
        for room in &ROOMS {
            let ir = room.response();
            let [left, right] = &ir.channels[..] else { panic!("not stereo") };
            assert!(left.iter().chain(right).all(|v| v.is_finite()));
            let (l, r) = (energy(left), energy(right));
            let balance = 10.0 * (l / r).log10();
            let same = left.iter().zip(right).map(|(l, r)| l * r).sum::<f32>() / (l * r).sqrt();
            // The energy in each 5 ms from the start, for a hole or a jump where the echoes meet the noise.
            let slices: Vec<f32> = (0..60).map(|i| 10.0 * energy(&left[i * 240..(i + 1) * 240]).max(1e-12).log10()).collect();
            // One echo that stands out of what's around it would be heard as a click.
            let loudest = slices.iter().copied().fold(f32::MIN, f32::max);
            let highs = 10.0 * (energy(&band(left, 6_000.0)) / 6.0 / energy(&band(left, 1_000.0))).log10();
            println!("{:14} left/right {balance:+.1} dB, alike {same:+.2}, highs {highs:+.1} dB, every 5 ms: {slices:.0?}", room.name);
            assert!((l.max(r) - 1.0).abs() < 1e-3, "{}: {l} and {r}", room.name);
            assert!(balance.abs() < 2.0, "{}: {balance} dB louder on the left", room.name);
            assert!(loudest < -6.0, "{}: {loudest} dB of it is within 5 ms", room.name);
            assert!((-0.2..0.6).contains(&same), "{}: {same}", room.name);
        }
    }

    #[test]
    fn a_room_is_the_same_every_time_and_unlike_the_others() {
        let first = ROOMS[0].response();
        assert_eq!(first.channels, ROOMS[0].response().channels);
        assert_ne!(first.channels[0][..1_000], ROOMS[1].response().channels[0][..1_000]);
    }

    /// Sessions save these.
    #[test]
    fn the_saved_paths_never_change() {
        let paths: Vec<String> = ROOMS.iter().map(Room::path).collect();
        assert_eq!(
            paths,
            [
                "built-in:wooden-room",
                "built-in:live-room",
                "built-in:echo-chamber",
                "built-in:small-hall",
                "built-in:concert-hall",
                "built-in:cathedral",
                "built-in:bright-plate",
                "built-in:dark-plate"
            ]
        );
        for (i, path) in paths.iter().enumerate() {
            assert_eq!(find(path).map(|r| r.id), Some(ROOMS[i].id));
            assert_eq!(neighbour(path, 1), paths[(i + 1) % paths.len()]);
        }
        assert_eq!(neighbour(&paths[0], -1), paths[7]);
        assert!(find("/rooms/cathedral.wav").is_none() && find("built-in:no-such-room").is_none());
    }
}
