; Included from Rove.iss. All entries are scoped to the installing user.
; Deletion targets Rove-owned keys or specific values on shared keys.
; Put the executable path and %1 in separate quotes. Explorer runs the app directly.
#define OnlyArchives "System.FileExtension:="""".zip"""" OR System.FileExtension:="""".7z"""" OR System.FileExtension:="""".rar"""" OR System.FileExtension:="""".tar"""" OR System.FileExtension:="""".gz"""" OR System.FileExtension:="""".xz"""" OR System.FileExtension:="""".lz4"""" OR System.FileName:~>"""".tar.zst"""" OR System.FileName:~>"""".7z.001"""" OR System.FileName:~>"""".zip.001"""""

Root: HKCU; Subkey: "Software\Classes\Rove.Archive"; Flags: deletekey; Tasks: not associations; Check: PreviousRoveInstall
Root: HKCU; Subkey: "Software\Classes\Rove.Archive"; Flags: uninsdeletekey; Tasks: associations
Root: HKCU; Subkey: "Software\Classes\Rove.Archive"; ValueType: string; ValueName: ""; ValueData: "Rove archive"; Tasks: associations
Root: HKCU; Subkey: "Software\Classes\Rove.Archive\DefaultIcon"; ValueType: string; ValueName: ""; ValueData: """{app}\Rove.ico"",0"; Tasks: associations
Root: HKCU; Subkey: "Software\Classes\Rove.Archive\shell\open\command"; ValueType: string; ValueName: ""; ValueData: """{app}\rove-desktop.exe"" --open ""%1"""; Tasks: associations
Root: HKCU; Subkey: "Software\Rove\Capabilities"; Flags: deletekey; Tasks: not associations; Check: PreviousRoveInstall
Root: HKCU; Subkey: "Software\Rove\Capabilities"; Flags: uninsdeletekey; Tasks: associations
Root: HKCU; Subkey: "Software\Rove\Capabilities"; ValueType: string; ValueName: "ApplicationName"; ValueData: "Rove"; Tasks: associations
Root: HKCU; Subkey: "Software\Rove\Capabilities"; ValueType: string; ValueName: "ApplicationDescription"; ValueData: "Create and extract archives offline."; Tasks: associations
Root: HKCU; Subkey: "Software\Rove\Capabilities"; ValueType: string; ValueName: "ApplicationIcon"; ValueData: """{app}\Rove.ico"",0"; Tasks: associations
Root: HKCU; Subkey: "Software\Rove\Capabilities\FileAssociations"; ValueType: string; ValueName: ".zip"; ValueData: "Rove.Archive"; Tasks: associations
Root: HKCU; Subkey: "Software\Classes\.zip\OpenWithProgids"; ValueType: none; ValueName: "Rove.Archive"; Flags: deletevalue; Tasks: not associations; Check: PreviousRoveInstall
Root: HKCU; Subkey: "Software\Classes\.zip\OpenWithProgids"; ValueType: string; ValueName: "Rove.Archive"; ValueData: ""; Flags: uninsdeletevalue uninsdeletekeyifempty; Tasks: associations
Root: HKCU; Subkey: "Software\Rove\Capabilities\FileAssociations"; ValueType: string; ValueName: ".7z"; ValueData: "Rove.Archive"; Tasks: associations
Root: HKCU; Subkey: "Software\Classes\.7z\OpenWithProgids"; ValueType: none; ValueName: "Rove.Archive"; Flags: deletevalue; Tasks: not associations; Check: PreviousRoveInstall
Root: HKCU; Subkey: "Software\Classes\.7z\OpenWithProgids"; ValueType: string; ValueName: "Rove.Archive"; ValueData: ""; Flags: uninsdeletevalue uninsdeletekeyifempty; Tasks: associations
Root: HKCU; Subkey: "Software\Rove\Capabilities\FileAssociations"; ValueType: string; ValueName: ".rar"; ValueData: "Rove.Archive"; Tasks: associations
Root: HKCU; Subkey: "Software\Classes\.rar\OpenWithProgids"; ValueType: none; ValueName: "Rove.Archive"; Flags: deletevalue; Tasks: not associations; Check: PreviousRoveInstall
Root: HKCU; Subkey: "Software\Classes\.rar\OpenWithProgids"; ValueType: string; ValueName: "Rove.Archive"; ValueData: ""; Flags: uninsdeletevalue uninsdeletekeyifempty; Tasks: associations
Root: HKCU; Subkey: "Software\Rove\Capabilities\FileAssociations"; ValueType: string; ValueName: ".tar"; ValueData: "Rove.Archive"; Tasks: associations
Root: HKCU; Subkey: "Software\Classes\.tar\OpenWithProgids"; ValueType: none; ValueName: "Rove.Archive"; Flags: deletevalue; Tasks: not associations; Check: PreviousRoveInstall
Root: HKCU; Subkey: "Software\Classes\.tar\OpenWithProgids"; ValueType: string; ValueName: "Rove.Archive"; ValueData: ""; Flags: uninsdeletevalue uninsdeletekeyifempty; Tasks: associations
Root: HKCU; Subkey: "Software\Rove\Capabilities\FileAssociations"; ValueType: string; ValueName: ".gz"; ValueData: "Rove.Archive"; Tasks: associations
Root: HKCU; Subkey: "Software\Classes\.gz\OpenWithProgids"; ValueType: none; ValueName: "Rove.Archive"; Flags: deletevalue; Tasks: not associations; Check: PreviousRoveInstall
Root: HKCU; Subkey: "Software\Classes\.gz\OpenWithProgids"; ValueType: string; ValueName: "Rove.Archive"; ValueData: ""; Flags: uninsdeletevalue uninsdeletekeyifempty; Tasks: associations
Root: HKCU; Subkey: "Software\Rove\Capabilities\FileAssociations"; ValueType: string; ValueName: ".xz"; ValueData: "Rove.Archive"; Tasks: associations
Root: HKCU; Subkey: "Software\Classes\.xz\OpenWithProgids"; ValueType: none; ValueName: "Rove.Archive"; Flags: deletevalue; Tasks: not associations; Check: PreviousRoveInstall
Root: HKCU; Subkey: "Software\Classes\.xz\OpenWithProgids"; ValueType: string; ValueName: "Rove.Archive"; ValueData: ""; Flags: uninsdeletevalue uninsdeletekeyifempty; Tasks: associations
Root: HKCU; Subkey: "Software\Rove\Capabilities\FileAssociations"; ValueType: string; ValueName: ".lz4"; ValueData: "Rove.Archive"; Tasks: associations
Root: HKCU; Subkey: "Software\Classes\.lz4\OpenWithProgids"; ValueType: none; ValueName: "Rove.Archive"; Flags: deletevalue; Tasks: not associations; Check: PreviousRoveInstall
Root: HKCU; Subkey: "Software\Classes\.lz4\OpenWithProgids"; ValueType: string; ValueName: "Rove.Archive"; ValueData: ""; Flags: uninsdeletevalue uninsdeletekeyifempty; Tasks: associations
Root: HKCU; Subkey: "Software\RegisteredApplications"; ValueType: none; ValueName: "Rove"; Flags: deletevalue; Tasks: not associations; Check: PreviousRoveInstall
Root: HKCU; Subkey: "Software\RegisteredApplications"; ValueType: string; ValueName: "Rove"; ValueData: "Software\Rove\Capabilities"; Flags: uninsdeletevalue uninsdeletekeyifempty; Tasks: associations

; File submenu
Root: HKCU; Subkey: "Software\Classes\*\shell\Rove"; Flags: deletekey; Tasks: not classic; Check: PreviousRoveInstall
Root: HKCU; Subkey: "Software\Classes\*\shell\Rove"; Flags: uninsdeletekey; Tasks: classic
Root: HKCU; Subkey: "Software\Classes\*\shell\Rove"; ValueType: string; ValueName: "MUIVerb"; ValueData: "Rove"; Tasks: classic
Root: HKCU; Subkey: "Software\Classes\*\shell\Rove"; ValueType: string; ValueName: "Icon"; ValueData: """{app}\Rove.ico"",0"; Tasks: classic
Root: HKCU; Subkey: "Software\Classes\*\shell\Rove"; ValueType: string; ValueName: "ExtendedSubCommandsKey"; ValueData: "Rove.FileCommands"; Tasks: classic
Root: HKCU; Subkey: "Software\Classes\*\shell\Rove"; ValueType: string; ValueName: "MultiSelectModel"; ValueData: "Single"; Tasks: classic
Root: HKCU; Subkey: "Software\Classes\*\shell\Rove"; ValueType: string; ValueName: "Position"; ValueData: "Top"; Tasks: classic

; Direct actions keep Rove visible near the other top-level archive tools.
Root: HKCU; Subkey: "Software\Classes\*\shell\Rove.ExtractHere"; Flags: deletekey; Tasks: not classic; Check: PreviousRoveInstall
Root: HKCU; Subkey: "Software\Classes\*\shell\Rove.ExtractHere"; Flags: uninsdeletekey; Tasks: classic
Root: HKCU; Subkey: "Software\Classes\*\shell\Rove.ExtractHere"; ValueType: string; ValueName: "MUIVerb"; ValueData: "Extract Here with Rove"; Tasks: classic
Root: HKCU; Subkey: "Software\Classes\*\shell\Rove.ExtractHere"; ValueType: string; ValueName: "Icon"; ValueData: """{app}\Rove.ico"",0"; Tasks: classic
Root: HKCU; Subkey: "Software\Classes\*\shell\Rove.ExtractHere"; ValueType: string; ValueName: "AppliesTo"; ValueData: "{#OnlyArchives}"; Tasks: classic
Root: HKCU; Subkey: "Software\Classes\*\shell\Rove.ExtractHere"; ValueType: string; ValueName: "MultiSelectModel"; ValueData: "Document"; Tasks: classic
Root: HKCU; Subkey: "Software\Classes\*\shell\Rove.ExtractHere\command"; ValueType: string; ValueName: ""; ValueData: """{app}\rove-desktop.exe"" --extract-here ""%1"""; Tasks: classic

Root: HKCU; Subkey: "Software\Classes\*\shell\Rove.ExtractFiles"; Flags: deletekey; Tasks: not classic; Check: PreviousRoveInstall
Root: HKCU; Subkey: "Software\Classes\*\shell\Rove.ExtractFiles"; Flags: uninsdeletekey; Tasks: classic
Root: HKCU; Subkey: "Software\Classes\*\shell\Rove.ExtractFiles"; ValueType: string; ValueName: "MUIVerb"; ValueData: "Extract files with Rove..."; Tasks: classic
Root: HKCU; Subkey: "Software\Classes\*\shell\Rove.ExtractFiles"; ValueType: string; ValueName: "Icon"; ValueData: """{app}\Rove.ico"",0"; Tasks: classic
Root: HKCU; Subkey: "Software\Classes\*\shell\Rove.ExtractFiles"; ValueType: string; ValueName: "AppliesTo"; ValueData: "{#OnlyArchives}"; Tasks: classic
Root: HKCU; Subkey: "Software\Classes\*\shell\Rove.ExtractFiles"; ValueType: string; ValueName: "MultiSelectModel"; ValueData: "Document"; Tasks: classic
Root: HKCU; Subkey: "Software\Classes\*\shell\Rove.ExtractFiles\command"; ValueType: string; ValueName: ""; ValueData: """{app}\rove-desktop.exe"" --extract ""%1"""; Tasks: classic
Root: HKCU; Subkey: "Software\Classes\Rove.FileCommands"; Flags: deletekey; Tasks: not classic; Check: PreviousRoveInstall
Root: HKCU; Subkey: "Software\Classes\Rove.FileCommands"; Flags: uninsdeletekey; Tasks: classic
Root: HKCU; Subkey: "Software\Classes\Rove.FileCommands\shell\01-open"; ValueType: string; ValueName: "MUIVerb"; ValueData: "Open with Rove"; Tasks: classic
Root: HKCU; Subkey: "Software\Classes\Rove.FileCommands\shell\01-open"; ValueType: string; ValueName: "AppliesTo"; ValueData: "{#OnlyArchives}"; Tasks: classic
Root: HKCU; Subkey: "Software\Classes\Rove.FileCommands\shell\01-open\command"; ValueType: string; ValueName: ""; ValueData: """{app}\rove-desktop.exe"" --open ""%1"""; Tasks: classic
Root: HKCU; Subkey: "Software\Classes\Rove.FileCommands\shell\02-extract"; ValueType: string; ValueName: "MUIVerb"; ValueData: "Extract files..."; Tasks: classic
Root: HKCU; Subkey: "Software\Classes\Rove.FileCommands\shell\02-extract"; ValueType: string; ValueName: "AppliesTo"; ValueData: "{#OnlyArchives}"; Tasks: classic
Root: HKCU; Subkey: "Software\Classes\Rove.FileCommands\shell\02-extract\command"; ValueType: string; ValueName: ""; ValueData: """{app}\rove-desktop.exe"" --extract ""%1"""; Tasks: classic
Root: HKCU; Subkey: "Software\Classes\Rove.FileCommands\shell\03-extract-here"; ValueType: string; ValueName: "MUIVerb"; ValueData: "Extract Here"; Tasks: classic
Root: HKCU; Subkey: "Software\Classes\Rove.FileCommands\shell\03-extract-here"; ValueType: string; ValueName: "AppliesTo"; ValueData: "{#OnlyArchives}"; Tasks: classic
Root: HKCU; Subkey: "Software\Classes\Rove.FileCommands\shell\03-extract-here\command"; ValueType: string; ValueName: ""; ValueData: """{app}\rove-desktop.exe"" --extract-here ""%1"""; Tasks: classic
Root: HKCU; Subkey: "Software\Classes\Rove.FileCommands\shell\04-extract-folder"; ValueType: string; ValueName: "MUIVerb"; ValueData: "Extract to folder"; Tasks: classic
Root: HKCU; Subkey: "Software\Classes\Rove.FileCommands\shell\04-extract-folder"; ValueType: string; ValueName: "AppliesTo"; ValueData: "{#OnlyArchives}"; Tasks: classic
Root: HKCU; Subkey: "Software\Classes\Rove.FileCommands\shell\04-extract-folder\command"; ValueType: string; ValueName: ""; ValueData: """{app}\rove-desktop.exe"" --extract-folder ""%1"""; Tasks: classic
Root: HKCU; Subkey: "Software\Classes\Rove.FileCommands\shell\05-test"; ValueType: string; ValueName: "MUIVerb"; ValueData: "Test archive"; Tasks: classic
Root: HKCU; Subkey: "Software\Classes\Rove.FileCommands\shell\05-test"; ValueType: string; ValueName: "AppliesTo"; ValueData: "{#OnlyArchives}"; Tasks: classic
Root: HKCU; Subkey: "Software\Classes\Rove.FileCommands\shell\05-test\command"; ValueType: string; ValueName: ""; ValueData: """{app}\rove-desktop.exe"" --test ""%1"""; Tasks: classic
Root: HKCU; Subkey: "Software\Classes\Rove.FileCommands\shell\06-create-zip"; ValueType: string; ValueName: "MUIVerb"; ValueData: "Compress to ZIP"; Tasks: classic
Root: HKCU; Subkey: "Software\Classes\Rove.FileCommands\shell\06-create-zip\command"; ValueType: string; ValueName: ""; ValueData: """{app}\rove-desktop.exe"" --create-zip ""%1"""; Tasks: classic
Root: HKCU; Subkey: "Software\Classes\Rove.FileCommands\shell\07-create-7z"; ValueType: string; ValueName: "MUIVerb"; ValueData: "Compress to 7z"; Tasks: classic
Root: HKCU; Subkey: "Software\Classes\Rove.FileCommands\shell\07-create-7z\command"; ValueType: string; ValueName: ""; ValueData: """{app}\rove-desktop.exe"" --create-7z ""%1"""; Tasks: classic
Root: HKCU; Subkey: "Software\Classes\Rove.FileCommands\shell\08-advanced"; ValueType: string; ValueName: "MUIVerb"; ValueData: "Compress to..."; Tasks: classic
Root: HKCU; Subkey: "Software\Classes\Rove.FileCommands\shell\08-advanced\command"; ValueType: string; ValueName: ""; ValueData: """{app}\rove-desktop.exe"" --advanced ""%1"""; Tasks: classic
Root: HKCU; Subkey: "Software\Classes\Rove.FileCommands\shell\09-convert"; ValueType: string; ValueName: "MUIVerb"; ValueData: "Convert archive..."; Tasks: classic
Root: HKCU; Subkey: "Software\Classes\Rove.FileCommands\shell\09-convert"; ValueType: string; ValueName: "AppliesTo"; ValueData: "{#OnlyArchives}"; Tasks: classic
Root: HKCU; Subkey: "Software\Classes\Rove.FileCommands\shell\09-convert\command"; ValueType: string; ValueName: ""; ValueData: """{app}\rove-desktop.exe"" --convert ""%1"""; Tasks: classic

; Folder submenu
Root: HKCU; Subkey: "Software\Classes\Directory\shell\Rove"; Flags: deletekey; Tasks: not classic; Check: PreviousRoveInstall
Root: HKCU; Subkey: "Software\Classes\Directory\shell\Rove"; Flags: uninsdeletekey; Tasks: classic
Root: HKCU; Subkey: "Software\Classes\Directory\shell\Rove"; ValueType: string; ValueName: "MUIVerb"; ValueData: "Rove"; Tasks: classic
Root: HKCU; Subkey: "Software\Classes\Directory\shell\Rove"; ValueType: string; ValueName: "Icon"; ValueData: """{app}\Rove.ico"",0"; Tasks: classic
Root: HKCU; Subkey: "Software\Classes\Directory\shell\Rove"; ValueType: string; ValueName: "ExtendedSubCommandsKey"; ValueData: "Rove.FolderCommands"; Tasks: classic
Root: HKCU; Subkey: "Software\Classes\Directory\shell\Rove"; ValueType: string; ValueName: "MultiSelectModel"; ValueData: "Single"; Tasks: classic
Root: HKCU; Subkey: "Software\Classes\Rove.FolderCommands"; Flags: deletekey; Tasks: not classic; Check: PreviousRoveInstall
Root: HKCU; Subkey: "Software\Classes\Rove.FolderCommands"; Flags: uninsdeletekey; Tasks: classic
Root: HKCU; Subkey: "Software\Classes\Rove.FolderCommands\shell\06-create-zip"; ValueType: string; ValueName: "MUIVerb"; ValueData: "Compress to ZIP"; Tasks: classic
Root: HKCU; Subkey: "Software\Classes\Rove.FolderCommands\shell\06-create-zip\command"; ValueType: string; ValueName: ""; ValueData: """{app}\rove-desktop.exe"" --create-zip ""%1"""; Tasks: classic
Root: HKCU; Subkey: "Software\Classes\Rove.FolderCommands\shell\07-create-7z"; ValueType: string; ValueName: "MUIVerb"; ValueData: "Compress to 7z"; Tasks: classic
Root: HKCU; Subkey: "Software\Classes\Rove.FolderCommands\shell\07-create-7z\command"; ValueType: string; ValueName: ""; ValueData: """{app}\rove-desktop.exe"" --create-7z ""%1"""; Tasks: classic
Root: HKCU; Subkey: "Software\Classes\Rove.FolderCommands\shell\08-advanced"; ValueType: string; ValueName: "MUIVerb"; ValueData: "Compress to..."; Tasks: classic
Root: HKCU; Subkey: "Software\Classes\Rove.FolderCommands\shell\08-advanced\command"; ValueType: string; ValueName: ""; ValueData: """{app}\rove-desktop.exe"" --advanced ""%1"""; Tasks: classic
