; The all-in-one Windows installer. Build it with build.ps1 rather than calling iscc directly:
; build.ps1 downloads each plugin's release and writes build\plugins.iss, which this script
; includes for the per-plugin components and files.

#ifndef AppVersion
  #error Pass the version with /DAppVersion=x.y.z. build.ps1 does.
#endif
#ifndef PluginsInclude
  #define PluginsInclude "..\..\build\plugins.iss"
#endif

[Setup]
; Never change the AppId. Windows uses it to find the installed copy to upgrade or uninstall.
AppId={{D8C729D1-8721-4CC0-9869-6D0FD86DD088}
AppName=Open Plugins Bundle
AppVersion={#AppVersion}
AppPublisher=hamelatoire
AppPublisherURL=https://github.com/hamelatoire-plugins/open-plugins/tree/main/bundle
AppSupportURL=https://github.com/hamelatoire-plugins/open-plugins/issues
VersionInfoVersion={#AppVersion}
; The plugins go to the shared VST3 and CLAP folders. This folder only holds the uninstaller,
; the licence and the list of bundled versions.
DefaultDirName={autopf}\Open Plugins Bundle
DisableDirPage=yes
DisableProgramGroupPage=yes
; Common Files is only writable by administrators.
PrivilegesRequired=admin
; The plugins are built for x86_64. Windows on Arm runs them under emulation in an x64 host.
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
UninstallDisplayName=Open Plugins Bundle
; A host with a plugin loaded locks the file. Restart Manager only looks at .exe, .dll and .chm
; by default, so include the bundles: the wizard then offers to close the host first.
CloseApplicationsFilter=*.vst3,*.clap,*.exe,*.dll
OutputBaseFilename=open-plugins-bundle-{#AppVersion}-windows-setup
Compression=lzma2
SolidCompression=yes
WizardStyle=modern

[Types]
Name: "full"; Description: "Every plugin, VST3 and CLAP"
Name: "custom"; Description: "Choose plugins and formats"; Flags: iscustom

[Components]
Name: "formats"; Description: "Plugin formats"; Types: full custom
Name: "formats\vst3"; Description: "VST3 (Common Files\VST3)"; Types: full custom
Name: "formats\clap"; Description: "CLAP (Common Files\CLAP)"; Types: full custom
Name: "plugins"; Description: "Plugins"; Types: full custom

#include PluginsInclude

[Files]
Source: "..\..\COPYING"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\..\build\versions.txt"; DestDir: "{app}"; Flags: ignoreversion

[Code]
function SelectedPlugins(): Boolean;
begin
  Result := Pos('plugins\', WizardSelectedComponents(False)) > 0;
end;

function SelectedFormats(): Boolean;
begin
  Result := Pos('formats\', WizardSelectedComponents(False)) > 0;
end;

function NextButtonClick(CurPageID: Integer): Boolean;
begin
  Result := True;
  if CurPageID = wpSelectComponents then
  begin
    if not SelectedFormats() then
    begin
      MsgBox('Choose at least one plugin format to install.', mbError, MB_OK);
      Result := False;
    end
    else if not SelectedPlugins() then
    begin
      MsgBox('Choose at least one plugin to install.', mbError, MB_OK);
      Result := False;
    end;
  end;
end;
