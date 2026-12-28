---
status: accepted (design)
---

# 0001: A spring reverb for bass, with the low end kept dry

The engine is a skeleton until the follow-up pull requests land.

## Context

Open Bass Pedalboard (ADR 0032) lists a spring reverb as a candidate and does not prototype it.
Open Reverb has no spring mode either, and its mode names must stay generic (its ADR 0004).
A spring tank is a different sound from the Schroeder/FDN and plate reverbs: a dispersive
"chirp" on transients, a metallic "drip" when the tank is struck, and a boomy low end.
On bass the boom and the dispersion both hurt: a dispersive allpass chain delays low frequencies
more than high ones, so the wet tail smears the fundamental and muddies the 40–200 Hz range.

## Decision

1. **Model.** A parametric spring model in the style of Välimäki, Parker and Abel's chain of
   dispersive allpasses with a few delay lines (JAES 2010), with a drip stage for the transient
   rattle, per channel, with two springs of different lengths for stereo. *To verify against the
   paper before the engine lands* (cited from search results, not read in full, as in ADR 0032).
2. **Controls.** Mix, Decay (RT60, 0.3 to 8 s), Tension (dispersion amount: low is a soft, dark
   tank, high is a bright, chirpy one), Drip (how much rattle), Low cut (default 180 Hz, Off to
   1 kHz), High cut, and Output. Each is a smoothed `FloatParam`; the names are generic.
3. **Bass voicing.** The dry signal is never filtered, delayed or dispersed (the same rule as
   Open Reverb's ADR 0006), so the low end of the note always passes. The **wet** signal gets a
   low cut at 180 Hz by default: the spring's boom lives below it, and the dispersion chirp is
   left to the mids and highs where it reads as spring. The low cut goes down to 20 Hz when set
   to Off, so the bass still tracks to 25 Hz with it open.
4. **Latency.** Zero. The springs are in the reverb path only, as in Open Reverb, so
   `set_latency_samples(0)` and no footswitch-dependent latency (AGENTS.md rule for the board).
5. **Mix 0 is bit-exact.** Like `every_pedal_off_is_a_bit_exact_bypass` on the board.
6. **Realtime.** All delay lines and the allpass chain are allocated in `activate`; `process`
   allocates nothing and does not lock.

## Skeleton (this change)

- Cargo workspace, `nice-plug` at the same revision as Open Reverb, xtask bundler, GPL-3.0-or-later.
- Parameters: mix, decay, tension, drip, low cut, high cut, output (saved ids are permanent from
  this release on, so they're fixed here).
- `src/spring.rs`: a placeholder wet path (low cut and high cut only, no springs yet), so the
  plugin passes audio and is testable end to end. Tests: mix 0 is bit-exact, no NaN out.
- No CI, installers, AU or site yet. Those follow Open Reverb's `build.yml`, installers and
  `site/` once the engine has a sound worth shipping; the ruleset needs the same three checks
  (`Build windows`, `Build linux`, `Build macos-universal`) before the repository accepts pull
  requests.

## Consequences

- A new plugin repo, GPL-3.0-or-later, with its own saved identities (`CLAP_ID`, VST3 class id,
  AU codes) to pick once and never change.
- The engine can be tuned on its own: a sweep of tension and drip against a recorded bass before
  the plugin is wired into the window.

## Open questions

- Two springs or one, and their lengths: a stereo spring pair sounds wider but doubles the CPU.
- Whether Drip is a separate stage or a transient-driven gain on the dispersion input.
- Whether the Tension knob should also move the decay (a tighter tank rings less), as real springs do.
