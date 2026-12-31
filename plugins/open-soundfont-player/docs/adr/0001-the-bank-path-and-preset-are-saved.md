---
status: accepted
---

# The bank path and preset are saved

The host state stores the chosen `.sf2` path and the selected bank and program. It does not embed the bank. SoundFonts can be hundreds of megabytes, so embedding one would make saved projects unexpectedly large. When a project opens and its bank is missing, the editor reports the load error and lets the user choose the file again.

## Considered Options

- **Embed the bank in the project:** rejected because of the size of SoundFonts and the resulting project state.
- **Store only the path and selected preset:** chosen. The user's bank remains their file, and a project never copies or redistributes it.

## Consequences

- Moving a project to another computer may require choosing the bank again.
- The path and preset keys are saved identities and must not be renamed.
- No bank is included in the plugin or repository.
