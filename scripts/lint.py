#!/usr/bin/env python3
"""Checks formatting and Clippy on the packages that are kept clean, as lint.yml does (ADR 0009).

    scripts/lint.py    # rustfmt, then Clippy; exit 1 if either complains

Covers xtask, every shared crate in crates/, and the plugins in LINTED_PLUGINS. A new shared crate
is covered without a change here. Runs on Python 3.10.
"""

import json
import subprocess
import sys

from affected import packages_from_metadata

# The plugins kept clean, by directory in plugins/. Add one in the pull request that cleans it up.
LINTED_PLUGINS = [
    "open-ab-comparator",
    "open-amp-drive",
    "open-arpeggiator",
    "open-auto-filter",
    "open-auto-gain",
    "open-auto-pitch",
    "open-band-splitter",
    "open-bass-di-preamp",
    "open-bass-overdrive",
    "open-bass-pedalboard",
    "open-bass-synth",
    "open-bitcrusher",
    "open-cabinet-simulator",
    "open-channel-strip",
    "open-chord-generator",
    "open-chorus",
    "open-clipper",
    "open-comb-filter",
    "open-compressor",
    "open-convolution-reverb",
    "open-correlation-meter",
    "open-de-esser",
    "open-delay",
    "open-doubler",
    "open-drum-synth",
    "open-dynamic-eq",
    "open-exciter",
    "open-flanger",
    "open-formant-shifter",
    "open-freeze",
    "open-frequency-shifter",
    "open-fuzz",
    "open-gate",
    "open-granular-delay",
    "open-guitar-tuner",
    "open-ir-loader",
    "open-key-detector",
    "open-level-rider",
    "open-limiter",
    "open-lofi",
    "open-looper",
    "open-loudness-meter",
    "open-low-end-tools",
    "open-metronome",
    "open-midi-humanizer",
    "open-multiband-compressor",
    "open-nam-player",
    "open-octaver",
    "open-oscilloscope",
    "open-pad-sampler",
    "open-parametric-eq",
    "open-phase-alignment",
    "open-phaser",
    "open-pitch-shifter",
    "open-pitch-to-midi",
    "open-polysynth",
    "open-reverb",
    "open-ring-modulator",
    "open-rotary-speaker",
    "open-saturator",
    "open-shimmer-reverb",
    "open-sidechain-ducker",
    "open-soundfont-player",
    "open-spectrum-analyzer",
    "open-spring-reverb",
    "open-step-sequencer",
    "open-stereo-expander",
    "open-stereo-scope",
    "open-stutter",
    "open-tap-tempo-midi-clock",
    "open-tape-stop",
    "open-test-tone",
    "open-tilt-eq",
    "open-trance-gate",
    "open-transient-shaper",
    "open-tremolo",
    "open-utility",
    "open-vibrato",
    "open-vocoder",
    "open-wah",
    "open-wave-editor",
]


def linted(packages, plugins):
    """The names of the packages to check, from affected.py's packages and a list of plugin directories."""
    by_directory = {directory: name for name, (directory, _) in packages.items()}
    unknown = [p for p in plugins if f"plugins/{p}" not in by_directory]
    if unknown:
        raise SystemExit(f"LINTED_PLUGINS names plugins that aren't here: {', '.join(unknown)}")
    wanted = {f"plugins/{p}" for p in plugins}
    return sorted(name for directory, name in by_directory.items()
                  if directory == "xtask" or directory.startswith("crates/") or directory in wanted)


def commands(names):
    selected = [arg for name in names for arg in ("-p", name)]
    return [
        # With -p, and without --all, rustfmt leaves path dependencies alone.
        ["cargo", "fmt", *selected, "--", "--check"],
        # Without --no-deps, Clippy also checks the workspace members these depend on.
        ["cargo", "clippy", *selected, "--all-targets", "--no-deps", "--", "-D", "warnings"],
    ]


def main():
    metadata = json.loads(subprocess.run(
        ["cargo", "metadata", "--format-version", "1", "--no-deps"],
        check=True, capture_output=True, text=True).stdout)
    names = linted(packages_from_metadata(metadata), LINTED_PLUGINS)

    failed = False
    for command in commands(names):
        print("+", " ".join(command), flush=True)
        failed |= subprocess.run(command).returncode != 0
    return 1 if failed else 0


if __name__ == "__main__":
    sys.exit(main())
