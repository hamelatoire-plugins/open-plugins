; The Windows installer wizard of every plugin. build.ps1 passes the values this needs.

#if !Defined(AppVersion) || !Defined(BundleName) || !Defined(BundleDir) || !Defined(PluginRoot) || !Defined(Repo) || !Defined(Title) || !Defined(AppGuid)
  #error Build this with scripts/plugin_installers.py, which passes every value.
#endif

[Setup]
; Never change the AppId. Windows uses it to find the installed copy to upgrade or uninstall.
AppId={{{#AppGuid}}
AppName={#Title}
AppVersion={#AppVersion}
AppPublisher=hamelatoire
AppPublisherURL=https://github.com/hamelatoire-plugins/{#Repo}
AppSupportURL=https://github.com/hamelatoire-plugins/{#Repo}/issues
VersionInfoVersion={#AppVersion}
; The plugins go to the shared VST3 and CLAP folders. This folder only holds the uninstaller
; and the licence.
DefaultDirName={autopf}\{#Title}
DisableDirPage=yes
DisableProgramGroupPage=yes
; Common Files is only writable by administrators.
PrivilegesRequired=admin
; The plugin is built for x86_64. Windows on Arm runs it under emulation in an x64 host.
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
UninstallDisplayName={#Title}
; A host with the plugin loaded locks the file. Restart Manager only looks at .exe, .dll and .chm
; by default, so include the bundles: the wizard then offers to close the host first.
#ifexist AddBackslash(PluginRoot) + "aax\CMakeLists.txt"
CloseApplicationsFilter=*.vst3,*.clap,*.aaxplugin,*.exe,*.dll
#else
CloseApplicationsFilter=*.vst3,*.clap,*.exe,*.dll
#endif
OutputBaseFilename={#Repo}-{#AppVersion}-windows-setup
Compression=lzma2
SolidCompression=yes
WizardStyle=modern

[Types]
; A single custom type, so the components page is just one checkbox per plugin format.
Name: "custom"; Description: "Custom"; Flags: iscustom

[Components]
Name: "vst3"; Description: "VST3 plugin (Common Files\VST3)"; Types: custom
Name: "clap"; Description: "CLAP plugin (Common Files\CLAP)"; Types: custom
; Only a plugin with an aax/ folder can have a signed AAX plugin here, and CI builds none. It loads
; the CLAP, so it installs the CLAP too.
#ifexist AddBackslash(BundleDir) + BundleName + ".aaxplugin\Contents\x64\" + BundleName + ".aaxplugin"
  #define WithAax
Name: "aax"; Description: "AAX plugin for Pro Tools (Common Files\Avid\Audio\Plug-Ins, with the CLAP)"; Types: custom
#endif

[InstallDelete]
; Remove an older copy of the VST3 and AAX bundles first, so no stale files are left inside them.
Type: filesandordirs; Name: "{commoncf64}\VST3\{#BundleName}.vst3"; Components: vst3
#ifdef WithAax
Type: filesandordirs; Name: "{commoncf64}\Avid\Audio\Plug-Ins\{#BundleName}.aaxplugin"; Components: aax
#endif

[Files]
Source: "{#BundleDir}\{#BundleName}.vst3\*"; DestDir: "{commoncf64}\VST3\{#BundleName}.vst3"; Components: vst3; Flags: ignoreversion recursesubdirs createallsubdirs
#ifdef WithAax
Source: "{#BundleDir}\{#BundleName}.clap"; DestDir: "{commoncf64}\CLAP"; Components: clap or aax; Flags: ignoreversion
Source: "{#BundleDir}\{#BundleName}.aaxplugin\*"; DestDir: "{commoncf64}\Avid\Audio\Plug-Ins\{#BundleName}.aaxplugin"; Components: aax; Flags: ignoreversion recursesubdirs createallsubdirs
#else
Source: "{#BundleDir}\{#BundleName}.clap"; DestDir: "{commoncf64}\CLAP"; Components: clap; Flags: ignoreversion
#endif
Source: "{#PluginRoot}\COPYING"; DestDir: "{app}"; Flags: ignoreversion

[Code]
function NextButtonClick(CurPageID: Integer): Boolean;
begin
  Result := True;
  if (CurPageID = wpSelectComponents) and (WizardSelectedComponents(False) = '') then
  begin
    MsgBox('Choose at least one plugin format to install.', mbError, MB_OK);
    Result := False;
  end;
end;
