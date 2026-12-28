---
status: proposed
---

# The noises get kinds, starting with a record, and stay synthesised

The noise is still made on the fly, as [ADR 0006](0006-noise-sources-and-follow.md) chose, and no recording ships. What it lacks is not recordings but shape. Today every click is a burst of white noise of the same length, flat to 20 kHz, on one channel only, and none ever comes back. Recordings of the real thing are what it's judged against.

**A new Kind setting** says what the noise comes from. The knobs keep their meaning, and the kind sets their character:

| Kind | Crackle and density | Hiss | Built |
| --- | --- | --- | --- |
| **Original**, the default | as today, bit for bit | as today | now |
| **Record** | dust: many tiny ticks, a few big ones, more on the dirty parts of the turn | the groove's surface noise | first |
| **Tape** | sparse, dull ticks | tape hiss, brighter than white | second |
| **Radio** | static crashes: bursts of ticks | hiss that fades slowly, as reception does | third |

**Three new knobs** work in every kind, and are 0% by default:

- **Rumble:** the turntable's motor and bearing, or a tape deck's.
- **Scratches:** marks that come round once per turn, every 1.8 s at 33⅓ rpm.
- **Duck:** turns the noise down under the input, by up to 24 dB.

Hum stays as it is.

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

At the Vinyl preset's amount, the dusty setting is about 5 dB louder than today's noise, A-weighted, and its largest ticks 10 dB higher. The prototype runs at under 1% of one core, with fixed pools of voices and no allocation.

## How the others would be made

- **Tape hiss:** a Type I cassette is replayed with 120 and 3180 µs. Hiss is 4 dB lower at 70 µs than at 120 µs [6], so most of it is above the 1.3 kHz corner of 120 µs. White noise is lifted above 1.3 kHz, then cut near 12 kHz for a cheap deck. Measured Type I tapes have 54 to 60 dBA between signal and noise [6]; Hiss at 100% goes well past that.
- **Radio:** static is white noise plus impulses from storms [7]. Crackle draws bursts of ticks 50 to 300 ms long, and the hiss swells over several seconds. No source gave numbers for either, so they are set by ear. American AM stations stop at 10.2 kHz, and stations are 9 or 10 kHz apart [8], so the whistle between two of them falls above what a cheap radio plays. It's left out.
- **Hum:** the second harmonic, 100 or 120 Hz, is usually the strongest from a supply [9]. Today's hum is strongest at 50 or 60 Hz. That suits a record or a tape, and changing it would change saved projects. Radio can have its own mix.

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

They are permanent (root ADR 0010). Projects and presets saved before them have no value for them, so they get the defaults, which change no sample. Nothing about `density`, `crackle`, `hiss`, `hum`, `mains` or `follow` changes. A kind is added to the list only when it's built, at the end.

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
- With Original the module costs what it does now.
- The noise still comes after Degrade ([ADR 0003](0003-module-chain-and-fixed-latency.md)), so a dusty sampler's crackle isn't crushed with the music.
- The Drift knob from the roadmap's step 2 moves the density, hiss and hum of every kind. It doesn't move the new knobs.
- The Noise panel is full: Kind and three knobs need a new layout, settled on screen with screenshots.

## Order of work

After the movement step has merged, each a pull request:

1. Listen to the prototype beside real records, and agree the questions below.
2. **Duck,** in every kind.
3. **Record,** with Rumble and Scratches and the new panel. Tests: Original gives the same samples as before, zero is silent, marks return after 1.8 s, peaks stay below full scale at full amount, nothing allocates, and it's the same at every block size.
4. **Tape,** then **Radio.**

The factory presets use the new noises in the roadmap's step 5.

## Questions for the owner

1. **Synthesise, or use recordings?** Recommended: synthesise, if the prototype's dusty record passes by ear. If only the ticks fail, use short recorded ticks.
2. **What is wrong with the prototype by ear?** The ticks' tone and number, the rumble's level and the scratches' strength are quick to change now.
3. **Are Record, Tape and Radio the right kinds?** Recommended: yes, in that order.
4. **May the CC0 recordings be downloaded to compare with?** Recommended: the first two and the first cassette, 43 MB, kept out of the repository.
5. **Should the Vinyl preset change?** Its description promises rumble it doesn't have. Recommended: leave it until step 5, and give the new noises presets of their own. Changing it wouldn't touch saved projects, but would change what the name loads.

## Sources

1. Moliner and Välimäki, [Realistic Gramophone Noise Synthesis Using a Diffusion Model](https://arxiv.org/abs/2206.06259), 2022.
2. De Carvalho, Avila and Biscainho, [Bayesian Restoration of Audio Degraded by Low-Frequency Pulses](https://arxiv.org/abs/2005.14181), 2020, Table I (a made-up pulse, chosen to look like a real one).
3. [RIAA equalization](https://en.wikipedia.org/wiki/RIAA_equalization).
4. [Rumble](https://en.wikipedia.org/wiki/Rumble_(noise)).
5. [Good Resolutions](https://audiomisc.co.uk/HFN/goodresolutions/page2.html), from CBS and RCA test pressings.
6. [Compact Cassette tape types and formulations](https://en.wikipedia.org/wiki/Compact_Cassette_tape_types_and_formulations).
7. [Atmospheric noise](https://en.wikipedia.org/wiki/Atmospheric_noise).
8. [AM broadcasting](https://en.wikipedia.org/wiki/AM_broadcasting).
9. [Mains hum](https://en.wikipedia.org/wiki/Mains_hum).
10. GNU's [list of licences](https://www.gnu.org/licenses/license-list.html).
