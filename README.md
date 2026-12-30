# PauseList

Close selected apps while a game or another Windows app runs. When it exits, PauseList reopens only the apps it closed. Built in Rust with native Win32 controls. No WebView or background update service.

[Download PauseList-Setup.exe for Windows x64](https://github.com/erebusperhaps/PauseList/releases/latest/download/PauseList-Setup.exe)

![Example app rules](docs/rules.png)

## Create a rule

1. Choose **Add a new profile** and select a trigger under **If this app is open**.
2. Select the apps to close. Save the rule and turn on **Start watching**.
3. Enable or disable individual rules from the home screen. If two active rules share a target, it stays closed until both finish.

![Editing a rule](docs/editor.png)

Normal close requests can leave an app running in the tray. Check the activity log for results. Force close is opt-in per app and can lose unsaved work. Protected or elevated processes may refuse to close. Reopening an app cannot guarantee recovery of documents or window state.

## Install and update

Run the setup file to install for your Windows account in %LOCALAPPDATA%\Programs\PauseList. Find PauseList in Start. Settings and logs live separately in %LOCALAPPDATA%\PauseList. Logs can contain local paths, so review them before sharing.

For updates, open **Settings > About > Get updates**, download the latest PauseList-Setup.exe, exit PauseList and run setup again. The installer uses a stable app ID and keeps your settings. The installer is unsigned.

## Build

Use Windows x64, stable Rust MSVC, Visual Studio C++ Build Tools, the Windows SDK and Inno Setup 6. Run from PowerShell with ISCC.exe on PATH or pass its path with -Iscc.

    cargo test --locked
    .\build.ps1

For releases, publish target/installer/PauseList-Setup.exe as the sole binary asset. Keep the filename and installer AppId unchanged so the download link and upgrades continue to work.

## License

The source is MIT licensed. The bundled Cal Sans font is distributed under the SIL Open Font License. Include assets/OFL.txt with redistributed binaries.


## Optional tray regression test

Use an x64 Visual Studio Developer PowerShell in the project directory. The test creates disposable windows that exit after 30 seconds. Use a fresh directory and wait for the previous run to exit before repeating.

    New-Item -ItemType Directory -Force target/tray-test
    cl /nologo src/fixtures/fixture.cpp user32.lib /Fo:target/tray-test/fixture.obj /Fe:target/tray-test/fixture.exe /link /subsystem:windows
    foreach ($name in 'Trigger22','Hidden22','Visible22','Tray22','NoWindow22') { Copy-Item target/tray-test/fixture.exe "target/tray-test/$name.exe" }
    $old = $env:LOCALAPPDATA
    try {
        $env:LOCALAPPDATA = (Resolve-Path target/tray-test).Path
        cargo test --locked isolated_tray_scenario -- --ignored --nocapture
    } finally {
        $env:LOCALAPPDATA = $old
    }

