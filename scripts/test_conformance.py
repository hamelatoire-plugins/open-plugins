"""Checks that every plugin here runs the conformance test (ADR 0014)."""

import re
import unittest

from package import ROOT

CONFORMS = re.compile(r"^#\[cfg\(test\)\]\nconformance::conforms!\(\w+", re.M)

# The plugins that don't run it yet. Take one off in the pull request that adds its test. Only a
# plugin's move adds one, because a move changes no code (ADR 0006).
NOT_YET = """
open-ab-comparator
open-amp-drive
open-arpeggiator
open-auto-filter
open-auto-gain
open-auto-pitch
open-band-splitter
open-bass-overdrive
open-bass-pedalboard
open-bass-synth
open-bitcrusher
open-cabinet-simulator
open-channel-strip
open-chord-generator
open-chorus
open-clipper
open-comb-filter
open-convolution-reverb
open-correlation-meter
open-de-esser
open-delay
open-drum-synth
open-dynamic-eq
open-exciter
open-flanger
open-formant-shifter
open-freeze
open-frequency-shifter
open-gate
open-granular-delay
open-guitar-tuner
open-ir-loader
open-key-detector
open-looper
open-loudness-meter
open-multiband-compressor
open-nam-player
open-octaver
open-pad-sampler
open-parametric-eq
open-phase-alignment
open-phaser
open-pitch-shifter
open-pitch-to-midi
open-polysynth
open-reverb
open-ring-modulator
open-rotary-speaker
open-shimmer-reverb
open-spectrum-analyzer
open-spring-reverb
open-step-sequencer
open-stereo-expander
open-stereo-scope
open-stutter
open-tap-tempo-midi-clock
open-tape-stop
open-test-tone
open-tilt-eq
open-trance-gate
open-tremolo
open-utility
open-vibrato
open-vocoder
open-wah
open-wave-editor
""".split()


def problems(root, not_yet):
    """What is wrong with who runs the conformance test, one line each."""
    plugins = {m.parent.name: m.parent for m in sorted((root / "plugins").glob("*/Cargo.toml"))}
    found = [f"{repo} is in NOT_YET but isn't in plugins/" for repo in not_yet if repo not in plugins]
    for repo, folder in plugins.items():
        conforms = CONFORMS.search((folder / "src/lib.rs").read_text(encoding="utf-8"))
        if conforms and repo in not_yet:
            found.append(f"{repo} runs the conformance test: take it off NOT_YET")
        if not conforms and repo not in not_yet:
            found.append(f"{repo} needs conformance::conforms!(<its plugin type>); at the root of its src/lib.rs")
    return found


class Conformance(unittest.TestCase):
    def test_every_plugin_runs_the_conformance_test(self):
        self.assertEqual(problems(ROOT, NOT_YET), [])

    def test_a_plugin_without_it_is_named(self):
        self.assertEqual(len(problems(ROOT, NOT_YET[1:])), 1)
        self.assertIn(NOT_YET[0], problems(ROOT, NOT_YET[1:])[0])

    def test_a_listed_plugin_that_runs_it_is_named(self):
        self.assertEqual(problems(ROOT, NOT_YET + ["open-fuzz"]), ["open-fuzz runs the conformance test: take it off NOT_YET"])


if __name__ == "__main__":
    unittest.main()
