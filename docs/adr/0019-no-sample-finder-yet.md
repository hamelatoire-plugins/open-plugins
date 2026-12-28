---
status: accepted
---

# No sample finder yet

The idea: a plugin and app that scans sample folders, tags each sound by what it is, such as snare or pluck, and finds and previews it. **Don't build it yet.** A model that fits exists, but in a small trial it named about three sounds in four correctly, on hits and on loops. That's enough to suggest a tag, not to file a library by. Dragging a sample into a host looks possible on macOS and Windows with a small change to the window toolkit, and needs new code on Linux.

Two small pieces of work would settle it, under "What would change the answer". Researched on 27 December 2026.

## Models

A fit has a GPL-3.0-compatible licence for its weights as well as its code, runs on the user's computer, is small enough to ship, and has useful labels. The GNU project lists [Apache 2.0 and CC BY 4.0](https://www.gnu.org/licenses/license-list.html) as compatible with GPLv3, and Ms-PL as not.

| Model | Licence of the weights | Size | Fits? |
|---|---|---|---|
| [EfficientAT](https://github.com/fschmid56/EfficientAT) mn04, mn10 | MIT: the repository's [licence](https://github.com/fschmid56/EfficientAT/blob/main/LICENSE), whose [releases](https://github.com/fschmid56/EfficientAT/releases/tag/v0.0.1) hold the weights | 4 MB, 20 MB | **Yes, tried below** |
| [YAMNet](https://github.com/tensorflow/models/tree/master/research/audioset/yamnet) | Apache 2.0 for the [repository](https://github.com/tensorflow/models/blob/master/LICENSE). The weights are on another server, with no licence named beside the link | 15 MB | Probably. It hears only up to 7.5 kHz, and scores lower on AudioSet: 0.306 against 0.432 and 0.471, though not on identical tests |
| [PANNs](https://zenodo.org/records/3987831) | CC BY 4.0 | 3 to 427 MB | Yes, but its MobileNets are 21 to 24 MB and score lower (0.383 and 0.389) than mn10 |
| [OpenL3](https://github.com/marl/openl3#model-weights-license) | CC BY 4.0 | not checked | Licence fits. Embeddings only, no labels |
| LAION CLAP, [general](https://huggingface.co/laion/clap-htsat-unfused) and [music](https://huggingface.co/laion/larger_clap_music) | Apache 2.0 | 615 MB, 776 MB | Too big to ship. The only kind here that searches by any words |
| [Microsoft CLAP](https://huggingface.co/microsoft/msclap) | Ms-PL there, [CC BY 3.0 US on Zenodo](https://zenodo.org/records/8378278) | not checked | No, unless its authors settle which |
| [Essentia's models](https://essentia.upf.edu/models.html) | CC BY-NC-SA 4.0 | not checked | No: non-commercial |
| [wav2vec2 for hip-hop one-shots](https://huggingface.co/yojul/wav2vec2-base-one-shot-hip-hop-drums-clf) | Apache 2.0 | 378 MB | Too big. Its card reports 92% on seven drum classes after training on 17,000 sounds, but not where they came from |
| [0Shot1Shot](https://huggingface.co/CyborgPaloma/0Shot1Shot-v0.1) | Apache 2.0 | 47 MB | Doubtful. Trained on 4,500 sounds from its author's own collection, whose licences aren't given. The author puts it at about 87% |

**The labels are a poor match.** EfficientAT, YAMNet and PANNs use the labels of AudioSet, which come from [10-second YouTube clips](https://github.com/tensorflow/models/tree/master/research/audioset). [The list](https://github.com/fschmid56/EfficientAT/blob/main/metadata/class_labels_indices.csv) has snare drum, bass drum, hi-hat, cymbal, cowbell and many instruments, but no tom, pluck, pad, stab or riser, and claps only as hands clapping. So a finder needs a classifier of its own on top of the model.

**Limits of the training data.** AudioSet's [labels are CC BY 4.0](https://research.google.com/audioset/download.html), which says nothing of the videos' own rights. EfficientAT also started from [ImageNet's pictures](https://github.com/fschmid56/EfficientAT#pre-trained-models), whose terms weren't checked. Its authors license the weights as MIT, and this ADR takes that at face value. Whether training data limits a model's weights isn't settled law, and this isn't legal advice.

**Running it from Rust:** [tract](https://github.com/sonos/tract) (MIT or Apache 2.0) reads ONNX models. EfficientAT publishes PyTorch files, so they need converting. That wasn't tried.

**Simpler ways:** words in the file and folder names, and measured features such as length, decay, brightness and pitch strength. Neither needs a model.

## The trial

Small, and run once: read each figure as give or take 5 points, or 6 for loops (95% intervals). Every sound is CC0 or CC BY.

- **Drum hits:** 365 from [Freesound One-Shot Percussive Sounds](https://zenodo.org/records/3665275), in seven classes. The right answers come from the file names, so some are wrong. The set is at 16 kHz, which hides the top of hats and cymbals.
- **Instrument hits and notes:** 361 short clips from [FSDKaggle2018](https://zenodo.org/records/2552860), in 20 classes, checked by listeners.
- **Loops:** 225 from the [Freesound Loop Dataset](https://zenodo.org/records/3967852), marked by its annotators with one role: percussion, bass, chords, melody or effects.

The classifiers were trained on four fifths of each set and tested on the rest, in turn, so on only 180 to 290 sounds. No uploader was on both sides, or for the instruments, no run of neighbouring Freesound numbers.

| Right first time | Drum hits | Instruments | Loops |
|---|---|---|---|
| mn04's own labels | 48% | 66% | 50% |
| mn10's own labels | 44% | 69% | 55% |
| Measured features and a classifier | 72% | 54% | 52% |
| mn04 and a classifier | 69% | 71% | 69% |
| **mn10 and a classifier** | **78%** | **74%** | **71%** |
| The same, right in its first two guesses | 92% | 86% | 88% |
| The same, on the half it is surest of | 91% | 95% | 88% |

- **For drum hits a model adds little.** Measured features come within the margin of error of mn10. The model earns its place on instruments and loops.
- **What it confuses** is what sounds alike: hat and cymbal, clap and snare, cello and double bass, chords and melody. Kicks (90%) and drum loops (91%) are the safest, going by mn10 with the measured features added, which scored about the same.
- **Names help less than hoped.** Five obvious word lists matched exactly one role in 44% of the loops' names, and were right in 62% of those. Of all the names in the drum set, 65% have a drum word, but the set was collected by searching for such words.
- **Short sounds need care.** Padded with silence to 1 second, mn10 called every drum hit "Male speech". The table repeats each sound to fill 10 seconds, as in training. Padding with silence to 10 seconds gave the classifiers similar results, 78%, 70% and 75% for mn10.
- **Speed:** 22 to 77 ms a sound for mn10 on a busy Apple M1 with two threads, without reading the file. By that, 10,000 sounds take 4 to 13 minutes (estimate).

Not tried: synth plucks, pads and stabs, vocals, commercial sample packs, and sounds with several hits.

## Dragging a sample into a host

**Not possible with what we pin.** baseview 0.4.2 receives dragged files on all three systems but can't start a drag: its maintainers say so in [issue 348](https://github.com/RustAudio/baseview/issues/348). egui-baseview 0.9.0 has no code for either direction, and nice-plug at our pin adds none.

It could be added without replacing the toolkit: egui-baseview's `Frame::baseview_window()` gives a plugin's `ui` the native window handle.

| | What exists | What it would take |
|---|---|---|
| macOS | baseview [pull request 257](https://github.com/RustAudio/baseview/pull/257), open and in conflict with the current code. The [`drag` crate](https://github.com/crabnebula-dev/drag-rs) (Apache 2.0 or MIT) takes a window handle | Either one. Then egui has to be told the button was released, since the drag takes that event (from reading the code) |
| Windows | The same two | The same, but `DoDragDrop` handles window messages until the drop. egui-baseview holds a `RefCell` borrow while it runs `ui`, so starting a drag there risks a panic (from reading the code). The drag has to start after `ui` returns, which needs a change to egui-baseview or baseview |
| Linux | Nothing that fits: `drag` needs a GTK window, and pull request 257 covers macOS and Windows only | Writing the sending side of [XDND](https://www.freedesktop.org/wiki/Specifications/XDND/) in baseview, beside its receiving side |

By estimate, that is days for macOS and Windows and longer for Linux, plus trying each host. On 14 December 2026 someone offered baseview a small `start_drag` for macOS and Windows, in issue 348. Nothing was tried in a host here, and an AUv3's sandbox may refuse to hand over a file or to scan a folder the user didn't pick.

Without it, a finder can still preview, show the file in Finder or Explorer, and copy its path.

## Considered Options

- **Build it now, with automatic tags:** one wrong tag in four or so makes a filter hide sounds the user has. Rejected for now.
- **Build it now without a model,** on names, folders and measured features. The features did as well as mn04 on drums, but only about half of the instruments and loops came out right, and the names alone don't fill the gap. It would be little more than a file browser with a preview.
- **Ship LAION CLAP** and search by any words: the most attractive to use, but over 600 MB. A smaller model of that kind with a fitting licence would be worth trying.
- **Wait, and settle the two unknowns first:** chosen.

## What would change the answer

Build it if both hold:

1. **Tags reach 90% on uploaders the classifier never heard,** for kick, snare, clap, hat, tom and cymbal, with the answers checked by ear and at full bandwidth, and 80% for the role of a loop. The way there is mn10 with a classifier trained on thousands of CC0 and CC BY sounds instead of hundreds. The target is a judgement. That more sounds will reach it is a guess, encouraged by the 92% above.
2. **A file dragged from a plugin's window lands in a host** on macOS and Windows, with a baseview release or a small patch.

A finder that only suggests tags, shows how sure it is and lets the user correct them could start at today's accuracy. That is a different product, and the choice to want it is the owner's.

## Consequences

- No plugin, model or dependency is added. The trial's code and sounds aren't in the repository.
- If it's built, the model is EfficientAT mn10 with its MIT notice, the sounds that train the classifier are listed with their authors, and tagging runs on a background thread, never the audio thread.
- `start_drag` would also serve plugins that make files or MIDI, so it's worth following issue 348 whatever happens to the finder.
