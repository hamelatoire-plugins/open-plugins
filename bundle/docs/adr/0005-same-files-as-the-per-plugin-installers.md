---
status: accepted (built)
---

# The bundle installs the same files as the per-plugin installers

The bundle copies each plugin to the same place its own installer does, `Common Files\VST3\<Name>.vst3` and `Common Files\CLAP\<Name>.clap`, so a host finds one copy whichever installer put it there. It has its own `AppId`, so Windows lists it as one program, "Open Plugins Bundle".

## Consequences

- Installing the bundle over a plugin's own installer, or the other way round, replaces the files with the newer copy.
- Each uninstaller removes the files it installed, even if the other installer put them there too. Someone who uninstalls one after installing both should reinstall the plugin they want to keep. Inno Setup's shared-file counting would avoid this only if every per-plugin installer used it too.
- Unticking a plugin on a later install doesn't remove the copy an earlier install put there. The uninstaller does.
- Never change the `AppId` in `bundle.iss` ([ADR 0008](0008-identity-registry.md)).
