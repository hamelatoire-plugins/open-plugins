//! A tiny SoundFont made in memory, since no bank is in the repository (root ADR 0024): one looped
//! tone, "Low" at program 0, "High" an octave up at program 5, and "Kit" in the drum bank.

fn chunk(id: &[u8; 4], data: &[u8]) -> Vec<u8> {
    let mut out = id.to_vec();
    out.extend((data.len() as u32).to_le_bytes());
    out.extend(data);
    out.extend(vec![0; data.len() % 2]);
    out
}

fn list(kind: &[u8; 4], chunks: &[(&[u8; 4], Vec<u8>)]) -> Vec<u8> {
    let mut data = kind.to_vec();
    for (id, content) in chunks {
        data.extend(chunk(id, content));
    }
    chunk(b"LIST", &data)
}

fn words(values: &[u16]) -> Vec<u8> {
    values.iter().flat_map(|value| value.to_le_bytes()).collect()
}

/// A record's 20-byte name, then the rest of it.
fn named(name: &str, rest: &[u16]) -> Vec<u8> {
    let mut out = name.as_bytes().to_vec();
    out.resize(20, 0);
    out.extend(words(rest));
    out
}

/// The file's bytes.
pub fn bytes() -> Vec<u8> {
    const LENGTH: u16 = 4_800;
    const PERIOD: u16 = 100;
    let mut samples: Vec<u8> = (0..LENGTH)
        .map(|i| (9_000.0 * (std::f32::consts::TAU * f32::from(i) / f32::from(PERIOD)).sin()) as i16)
        .flat_map(i16::to_le_bytes)
        .collect();
    // The format asks for 46 silent samples after each one.
    samples.extend([0; 92]);

    // Name, program, bank, first zone, then six unused bytes twice.
    let presets = [("Low", 0, 0, 0), ("High", 5, 0, 1), ("Kit", 0, 128, 2), ("EOP", 0, 0, 3)]
        .map(|(name, program, bank, zone)| named(name, &[program, bank, zone, 0, 0, 0, 0, 0, 0]))
        .concat();
    // Generators: 51 is the coarse tune, 41 the instrument, 54 the loop and 53 the sample.
    let preset_generators = words(&[41, 0, 51, 12, 41, 0, 41, 0, 0, 0]);
    let header = |name, numbers: [u16; 10], pitch: [u8; 2], tail: [u16; 2]| [named(name, &numbers), pitch.to_vec(), words(&tail)].concat();
    let sample = header("Tone", [0, 0, LENGTH, 0, PERIOD, 0, LENGTH - PERIOD, 0, 48_000, 0], [69, 0], [0, 1]);
    let end = header("EOS", [0; 10], [0; 2], [0; 2]);

    let body = [
        b"sfbk".to_vec(),
        list(b"INFO", &[(b"ifil", words(&[2, 1])), (b"isng", b"EMU8000\0".to_vec()), (b"INAM", b"Test\0\0".to_vec())]),
        list(b"sdta", &[(b"smpl", samples)]),
        list(
            b"pdta",
            &[
                (b"phdr", presets),
                (b"pbag", words(&[0, 0, 1, 0, 3, 0, 4, 0])),
                (b"pmod", vec![0; 10]),
                (b"pgen", preset_generators),
                (b"inst", [named("Tone", &[0]), named("EOI", &[1])].concat()),
                (b"ibag", words(&[0, 0, 2, 0])),
                (b"imod", vec![0; 10]),
                (b"igen", words(&[54, 1, 53, 0, 0, 0])),
                (b"shdr", [sample, end].concat()),
            ],
        ),
    ]
    .concat();
    chunk(b"RIFF", &body)
}
