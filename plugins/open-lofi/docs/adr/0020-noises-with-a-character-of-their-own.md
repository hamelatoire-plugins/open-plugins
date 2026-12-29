---
status: accepted (Duck, Record and Radio built)
---

# The noises get kinds, starting with a record, and stay synthesised

The noise is still made on the fly, as [ADR 0006](0006-noise-sources-and-follow.md) chose, and no recording ships. What it lacks is not recordings but shape. Today every click is a burst of white noise of the same length, flat to 20 kHz, on one channel only, and none ever comes back. Recordings of the real thing are what it's judged against.

**A new Kind setting** says what the noise comes from. The knobs keep their meaning, and the kind sets their character:

| Kind | Crackle and density | Hiss | Built |
| --- | --- | --- | --- |
| **Original**, the default | as today, bit for bit | as today | now |
| **Record** | dust: many tiny ticks, a few big ones, more on the dirty parts of the turn | the groove's surface noise | now |
| **Radio** | static crashes: lightning, in strokes | hiss in a receiver's narrow band, swelling slowly as reception fades | now |
| **Tape** | sparse, dull ticks | tape hiss, brighter than white | third, if it earns its place |

**Three new knobs** work in every kind, and are 0% by default:

- **Rumble:** the turntable's motor and bearing, or a tape deck's.
- **Scratches:** marks that come round once per turn, every 1.8 s at 33⅓ rpm.
- **Duck:** turns the noise down under the input, by up to 24 dB.

Hum stays as it is, but for a mix of its own in Radio.

## How the record is made

The published numbers are from the sources below. The rest were set in the prototype by measuring, and are to be judged by ear.

| Part | Method | Published | Prototype |
| --- | --- | --- | --- |
| Ticks | decaying sines with some noise in them, each with its own length, pitch and place between the channels; bigger ones are longer and duller | 20 µs to 4 ms long; about 2,000 a second on 78 rpm records, most too small to pick out [1] | 50 µs to 4 ms; 4 to 1,000 a second on average; sizes on a power law (exponent 1.25) |
| Dirt | the turn has 24 sectors, each with its own density, which changes a little every turn | listeners took noise that repeats too exactly for fake [1] | each sector moves by up to 25% a turn |
| Scratches | up to 7 marks, each at an angle of the turn; a pass is 1 to 3 ticks, sometimes with a thump | a turn is 60 ÷ 33⅓ = 1.8 s | a mark lasts 5 to 25 turns and fades in and out; each pass varies by -4 to +2 dB and ±2 ms |
| Thumps | a decaying sine that glides down | a start under 2 ms and a tail over 50 ms [1]; an example with a 70 ms decay, gliding from 60 to 20 Hz [2] | 70 ms, from 66 to 26 Hz |
| Surface | white noise through the record playback curve | 3180, 318 and 75 µs, and 7950 µs from 1976 [3] | the same |
| Rumble | low-passed noise, mostly alike on both channels, swelling a little once per turn | the arm resonates at 10 to 30 Hz [4] | 25 to 70 Hz, so it takes no headroom below what's heard |

One check on the balance: a very good LP's noise measures -46 dB flat and -61 dB A-weighted, 15 dB apart [5]. The prototype's surface and rumble together are also 15 dB apart. The levels themselves have different references, so only the difference is comparable.

The playback curve goes with the surface noise only. The ticks are shaped directly.

At the Vinyl preset's amount, the dusty setting is about 5 dB louder than today's noise, A-weighted, and its largest ticks 10 dB higher. Built in the plugin (`src/dsp/record.rs`), it measures within 1 dB of the prototype in every band, and takes 0.7% of one core at that setting and 1.6% with every knob at 100%.

Rumble and Scratches come from the same code in every kind. Turned to zero, the last scratch rings out before it stops.

**Its peaks have a ceiling.** With every knob and the amount at 100%, the prototype peaked at 4.5 dB over full scale. The plugin bends anything above 0.6 so it never passes 0.9. The dusty setting stays almost entirely below that.

## How the others are made

Both are prototyped too, and the Radio is built (`src/dsp/radio.rs`). **Guess** means no source was found: the number was picked, not measured from a real tape or radio.

| Tape | Published | Guess |
| --- | --- | --- |
| Hiss | the replay curve's 120 and 3180 µs, so a lift above 1.3 kHz and a cut below 50 Hz; hiss 4 dB lower at 70 µs than at 120 µs [6] | the lift stops at 5 dB, where the curve alone would reach 17 dB at 10 kHz; the 12 kHz cut; each channel's level wandering by about 1 dB, 4 times a second |
| Ticks | none found | all of it: 0.2 to 20 a second, 1 to 4 ms long, 300 to 1,500 Hz |
| Rumble | none found | the record's, unchanged |

| Radio | Published | Guess |
| --- | --- | --- |
| Band | the average of the AM receivers in a 2006 study: -3 dB at 2,450 Hz and -10 dB at 4,100 Hz [8], which a 12 dB per octave low-pass fits | the 150 Hz low cut |
| Crashes | static is white noise with impulses from nearby storms [7]; most lightning flashes to the ground are 3 or 4 strokes, 40 to 50 ms apart [11] | 0.1 to 6 flashes a second; each stroke dying away in 12 ms; its rough, spiky sound; the spread of sizes |
| Hiss | none found | swells of up to 6 dB either way, a new place every 3 s |
| Hum | the second harmonic, 100 or 120 Hz, is usually the strongest from a supply [9] | how strong the others are |

The Radio's noise is the same on both channels, as from one speaker. Its hum has a mix of its own, with 100 or 120 Hz on top. Today's is strongest at 50 or 60 Hz, which stays for the other kinds, since changing it would change saved projects. Stations are 9 or 10 kHz apart [12], so the whistle between two of them falls above what these receivers play. It's left out.

Built, the Radio measures within 1 dB of the prototype in every band, over five minutes at the calm, the stormy and the fullest settings, and takes 0.6 to 0.8% of one core. It shares the record's ceiling, which only the fullest settings reach. Its swell starts from the middle after every reset. The factory Old Radio preset set to Radio is 4 dB quieter than it is today, A-weighted before its Tone, because the Radio has nothing above its band.

The old sampler gets no kind. Its dust comes from the records it sampled, so it uses Record with Follow on.

## What the prototypes measure

At an amount of 70%. "Today" is the plugin's own noise at the Cassette and Old Radio presets' settings, turned down by about 6 dB to match the new noise's A-weighted level, so that the character is compared and not the volume. Today's Old Radio is measured through that preset's Tone, which it can't do without.

| Noise | A-weighted | Peak | 200 Hz to 1 kHz | 1 to 4 kHz | 4 to 10 kHz | 10 to 20 kHz |
| --- | --- | --- | --- | --- | --- | --- |
| Record, dusty | -47 dB | -7 dBFS | -48 | -51 | -57 | -60 |
| Tape today | -43 dB | -34 dBFS | -53 | -48 | -46 | -47 |
| Tape, hiss only | -46 dB | -31 dBFS | -61 | -51 | -48 | -51 |
| Tape, worn | -43 dB | -15 dBFS | -55 | -49 | -45 | -49 |
| Radio today | -46 dB | -33 dBFS | -54 | -47 | -62 | -97 |
| Radio, calm | -46 dB | -21 dBFS | -51 | -48 | -58 | -74 |
| Radio, stormy | -39 dB | -7 dBFS | -44 | -41 | -51 | -67 |

- **The Radio does what its sources say:** its hiss is -2.7 dB at 2,450 Hz and -9.4 dB at 4,100 Hz, and its strokes come 46 ms apart (median).
- **The Tape's hiss is close to today's.** Under music, through the Cassette preset's Tone, and at the same level, every band of the mix is within 1 dB. What it adds is the ticks, the rumble and the wander, and those are all guesses.
- **At 100% on every knob** the Tape peaks at -3 dBFS and the Radio at -2 dBFS.
- Each kind runs at about 1% of one core or less.

These are measurements of the prototypes, not a listening check.

The old sampler gets no kind. Its dust comes from the records it sampled, so it uses Record with Follow on.

## Ducking

Duck uses the follower that's there now (5 ms attack, 250 ms release, full at -12 dBFS): the noise falls by `24 dB × duck × follower`. So the noise fills the gaps and gets out of the way of the music, the opposite of Follow. At 0% the gain is exactly 1. With Follow on as well, the two gains multiply, and the noise is heard mostly as notes die away.

## Parameters

| ID | Name | Values | Default |
| --- | --- | --- | --- |
| `noise_kind` | Noise kind | `original`, `record`, `tape`, `radio` | `original` |
| `rumble` | Rumble | 0 to 100% | 0% |
| `scratches` | Scratches | 0 to 100% | 0% |
| `noise_duck` | Noise duck | 0 to 100% | 0% |

They are permanent (root ADR 0010). Projects and presets saved before them have no value for them, so they get the defaults, which change no sample. Nothing about `density`, `crackle`, `hiss`, `hum`, `mains` or `follow` changes. A kind is added to the list only when it's built, at the end, so Radio comes before Tape there.

The new parts have random sources of their own, from fixed seeds, so Original draws the same numbers as today. Changing the kind fades over 50 ms.

## Considered Options

- **Recordings:** the real thing at once, with ticks no formula gives. But a loop is recognised as one when it's short [1], and density, scratches and rumble are fixed in the recording, so the knobs would only be volumes. Stereo at 48 kHz and 16 bits is 11.5 MB a minute. Ten turns of a record, 18 s, are 3.5 MB; the same for three kinds is 10 MB, in each format and for each of the Mac's two processors. The whole Windows installer is 4.4 MB and the macOS package 18.8 MB. No CC0 recording of an LP long enough to use was found.
- **Short recorded ticks, placed by the plugin:** 200 ticks of 4 ms are about 80 KB in mono, and the knobs still work. This is the fallback if the synthesised ticks don't pass by ear: only the tick changes. The ticks would be cut from a CC0 recording.
- **A neural network trained on record noise,** as in [1]: made offline it's a recording again, and it's far too heavy to run live in an effect like this.
- **Better crackle without a Kind:** simpler, but it changes every saved project that uses the noise.
- **A module for each noise:** the window has no room, and the Lo-fi macro and Tone already treat them as one.
- **A switch for Follow, off or duck:** one control fewer, but `follow` is a saved on/off parameter, and Duck needs a depth.
- **A turn speed of 45 or 78 rpm:** cheap to add later with a parameter of its own. Four new controls are enough for one step.

### Recordings that could be used

CC0 and CC BY 4.0 are compatible with the GPL, and CC BY-SA 4.0 with version 3 only, one way [10]. Version 3 only would narrow this plugin's "or later". Non-commercial licences aren't free licences and are ruled out. CC BY needs a credit in the plugin and its packages.

| Recording | Licence | Length | Download |
| --- | --- | --- | --- |
| [Blank groove of a 78 rpm test record](https://freesound.org/s/341761/) | CC0 1.0 | 3:04, stereo | 30.9 MB |
| [Lead-ins and lead-outs of dirty records](https://freesound.org/s/156338/) | CC0 1.0 | 0:09, stereo | 1.5 MB |
| [Crackle loop](https://freesound.org/people/OwlStorm/sounds/371583/), source not stated | CC0 1.0 | 0:05, stereo | 1.9 MB |
| [Gaps of a real vinyl record, spliced](https://freesound.org/people/joedeshon/sounds/140295/) | CC BY 4.0 | 1:58, mono | 10.8 MB |
| [Run-out groove of a 78 rpm record](https://freesound.org/s/440733/) | CC BY 4.0 | 0:11, stereo | 1.8 MB |
| [Empty cassette on a portable deck](https://freesound.org/s/443338/) | CC0 1.0 | 1:03, mono | 10.6 MB |
| [Blank cassette, 1980s player](https://freesound.org/s/627279/) | CC0 1.0 | 92:32, stereo | 934 MB |
| [AM radio interference](https://freesound.org/s/46728/) | CC BY 4.0 | 1:00, stereo | 10.1 MB |

The licences are what each page showed on 28 December 2026. None has been downloaded. [One more run-out groove](https://freesound.org/people/newlocknew/sounds/800345/) is marked CC BY 4.0, but its description forbids passing the file on, so it's left out.

## Consequences

- **The main risk is the ticks.** The study behind most of these numbers found that clicks drawn at random from statistics sound like static, because their timbre changes all the time [1]. Tying length and pitch to size, and bringing marks back every turn, is the answer here. Only listening shows whether it's enough.
- The rumble needs speakers that reach 60 Hz. On small ones it's mostly missing.
- **Most of Tape's and half of Radio's numbers are guesses.** They need recordings of the real thing beside them before they're built.
- With Original the module costs what it does now.
- The noise still comes after Degrade ([ADR 0003](0003-module-chain-and-fixed-latency.md)), so a dusty sampler's crackle isn't crushed with the music.
- The Drift knob from the roadmap's step 2 moves the density, hiss and hum of every kind. It doesn't move the new knobs.
- The Noise panel is wider than the others in its row, which give up a little width. The window keeps its size. The kinds are buttons beside the module's switch. Three fill the header, so a fourth needs a menu there.
- **A kind added after a release moves the others in VST3 automation.** A project saves the choice by its ID, but VST3 automation holds it as a position from 0 to 1, and with a fourth kind Record moves from a half to a third. Record and Radio aren't released yet, so nothing has moved so far. Settle Tape before the release that has them, or accept that.

## Order of work

After the movement step has merged, each a pull request:

1. Done: the owner heard the prototypes and answered the questions below.
2. Done: **Duck,** in every kind.
3. Done: **Record,** with Rumble and Scratches and the new panel.
4. Done: **Radio.**
5. **Tape,** if it's wanted.

The factory presets after the first five use the new noises ([ADR 0010](0010-factory-presets-in-the-editor.md)).

## What the owner decided

On 28 December 2026, with the prototypes' clips to listen to:

1. **Synthesise,** with no recordings.
2. **Record is built as prototyped,** with a ceiling on its peaks. Nothing about its sound was asked to change.
3. **Record first, then Radio.** Tape only if its worn clip sounds better than today's hiss, because it measures much the same.
4. **The Vinyl preset waits for step 5.** The new noises get presets of their own there.
5. **Radio's noise is the same on both channels,** and the music stays stereo.

Still open: whether the CC0 recordings may be downloaded to compare with. Recommended: the first two and the first cassette, 43 MB, kept out of the repository.

## Sources

1. Moliner and Välimäki, [Realistic Gramophone Noise Synthesis Using a Diffusion Model](https://arxiv.org/abs/2206.06259), 2022.
2. De Carvalho, Avila and Biscainho, [Bayesian Restoration of Audio Degraded by Low-Frequency Pulses](https://arxiv.org/abs/2005.14181), 2020, Table I (a made-up pulse, chosen to look like a real one).
3. [RIAA equalization](https://en.wikipedia.org/wiki/RIAA_equalization).
4. [Rumble](https://en.wikipedia.org/wiki/Rumble_(noise)).
5. [Good Resolutions](https://audiomisc.co.uk/HFN/goodresolutions/page2.html), from CBS and RCA test pressings.
6. [Compact Cassette tape types and formulations](https://en.wikipedia.org/wiki/Compact_Cassette_tape_types_and_formulations).
7. [Atmospheric noise](https://en.wikipedia.org/wiki/Atmospheric_noise).
8. National Radio Systems Committee, [AMSTG report summary](https://www.nrscstandards.org/standards-and-guidelines/documents/references/amstg-report-summary.pdf), 2006.
9. [Mains hum](https://en.wikipedia.org/wiki/Mains_hum).
10. GNU's [list of licences](https://www.gnu.org/licenses/license-list.html).
11. [Lightning](https://en.wikipedia.org/wiki/Lightning).
12. [AM broadcasting](https://en.wikipedia.org/wiki/AM_broadcasting).
