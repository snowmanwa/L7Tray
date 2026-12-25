# L7Tray

[简体中文](README.md) · **English**

L7Tray is a Windows tray utility for the **Machenike L7 Air 1K**. Check the battery level at a glance, right-click to switch DPI presets, or left-click to open settings and select a polling-rate preset. You can record multiple side-button macros and import selected formats from other mouse utilities.

Built with Rust and Win32, L7Tray runs as a single executable. You can close the manufacturer's software while using it.

![Five DPI presets (v1.0.0 sample screenshot)](docs/dashboard.png)

> The screenshots show sample data. L7Tray is an independent community project with no affiliation to Machenike. The public build uses its own mouse illustration.

## What's new in v1.1.0

Added 125 / 250 / 500 / 1000 Hz polling-rate presets on the DPI settings page, with device configuration readback after a change. See the [changelog](CHANGELOG.md).

## Quick start

1. Check that you have the **L7 Air 1K**, plug in the 2.4 GHz receiver, and wake the mouse. Close any other utility that might change the mouse settings.
2. Extract the [Windows x64 portable package](https://github.com/snowmanwa/L7Tray/releases/latest/download/L7Tray-Windows-x64.zip) to a folder you plan to keep, then double-click `L7Tray.exe`. If you downloaded the source code, follow the [build instructions](#build-from-source).
3. Look for the battery percentage in the Windows notification area. Expand the hidden icons if necessary. To start L7Tray automatically, right-click the icon and select **登录 Windows 时启动** (Start at sign-in).

The app uses Chinese labels. The steps below include the labels you'll see on screen.

| Task | Steps |
| --- | --- |
| Set preset 4 to 2000 DPI | Left-click the tray icon, open **DPI 设置**, select preset 4, enter 2000, and click **保存到鼠标** (Save to mouse). If another preset is active, click **启用该档位** (Activate preset). |
| Switch presets | Right-click the tray icon, open **鼠标 DPI**, and select a preset. |
| Change polling rate | Open **DPI 设置**, select 125 / 250 / 500 / 1000 Hz and wait for readback verification. |
| Set sleep timers | Right-click and open **鼠标待机** (Sleep). Choose a time for each stage or enter custom values in minutes. |
| Check the battery | Wake the mouse and click **刷新** (Refresh). L7Tray checks once a minute and skips the query when there's been no new system input. |
| Quit | Right-click and choose **退出托盘** (Exit). |

**L7Tray writes DPI, polling rate and sleep settings to the mouse.** Note the original values before making changes. The five DPI presets range from 100 to 26,000 in steps of 50. L7Tray reads the settings back after saving. The displayed DPI comes from the device configuration. L7Tray does not measure physical movement or change Windows pointer speed. Polling rate is a device configuration preset, not a measured USB report frequency. Failed readback is reported rather than shown as success.

Windows displays a notification when the battery falls below 5%. If you miss the alert, check your notification and Do Not Disturb settings.

Sleep timers apply only in 2.4 GHz mode. Enter whole minutes from 1 to 254. Stage 2 must be at least as long as stage 1. You can restore the defaults of 3 and 10 minutes. Firmware may limit or ignore custom values. The experimental **不休眠尝试** (Keep awake) option is off by default. Enabling it queries the mouse every 30 seconds, which may increase battery use without preventing sleep.

## Record side-button macros

![Side-button recording and manual editing controls with sample data](docs/macros.png)

1. Open **侧键宏** (Side-button macros), choose a side button, and click **录制操作** (Record). Enable **鼠标轨迹** (Pointer movement) only if you need to capture screen coordinates.
2. Switch to the target window. Press **F8** or the selected side button to start, then press it again to stop. Press **Esc** to cancel. Recording stops at 60 seconds or 6,000 events, whichever comes first.
3. Confirm the recording and choose a filename and folder. Open **宏库** (Macro library) to rename, switch, or assign macros. The manual editor supports up to 16 steps.

## Manage macros and reuse them across mice

![Four sample macros in the library with controls for both side buttons](docs/library.png)

**Save multiple macros and switch between them without recording again.** For example, assign Save Document to **后侧键** (rear button) and Switch Tabs to **前侧键** (front button). To change an assignment, select a button at the top of the library and click **绑定** (Assign) beside a macro. Each button runs one macro at a time. Your previous macro stays in the library.

- **Switching mice** — L7Tray listens for standard Windows Back and Forward button events. Mice from other brands that send these events may work with the same assignments. All mice share the bindings. Per-device assignments are unavailable. Other models remain unverified, and battery, DPI, polling rate, and sleep controls target only the L7 Air 1K.
- **Moving to another computer** — Copy your saved `.l7macro` files, open **宏库 → 导入文件** (Import file) on the new computer, and assign the macros again. For recorded pointer movements, you may need to reposition the target window.
- **Migrating from another utility** — Try importing an A4Tech or Bloody AMC file or a Razer Synapse XML file. Review the preview and save a new L7 macro. The original file remains unchanged. Only some actions can be converted.

**Try it in Notepad first.** Import [L7-test.amc](examples/L7-test.amc) from the library, review the preview, save it as a new file, and assign a side button. Open a blank Notepad window, switch to English input, and turn off Caps Lock. Press the button once. You should see `L7`. You can also import the [native example](examples/L7.l7macro) directly.

L7Tray uses `.l7macro` files and accepts `.macro` files with an `L7R1` header. The importer converts supported action sequences from AMC, Razer XML, AHK, PMC, Lua, and TXT/CSV files. It parses actions without executing the original script. Branches, loops, and commands that launch programs cannot be converted directly.

Macros run on the computer and stop working when you quit L7Tray. Side-button assignments may affect other mice. **Recording captures keyboard and mouse input system-wide. Avoid typing passwords while recording.** Import only trusted files. Before playback, check which window has focus and keep it in the same position if you recorded pointer movements.

## Compatibility and troubleshooting

- L7Tray targets Windows x64 and receiver interface `VID_320F&PID_226F&MI_01&Col02` with HID Usage Page / Usage `FF1C / 0092`. Devices with the same hardware ID may use different firmware. Other models, Bluetooth, and wired connections remain unverified.
- If the battery reading or DPI presets are unavailable, check the receiver and connection mode, move the mouse, and refresh. If L7Tray cannot verify a write, read the settings again before retrying.
- Macros and preferences stay on your computer. To uninstall, disable automatic startup, exit L7Tray, and delete the executable. Optionally remove `L7Tray-macros.txt`, `L7Tray-library.txt`, `L7Tray-side1.macro`, `L7Tray-side2.macro`, and `L7Tray-keep-awake.txt` from `%LOCALAPPDATA%`. Back up any macros saved elsewhere. Removing L7Tray leaves settings written to the mouse intact.

## Build from source

Install [stable Rust](https://rustup.rs/) on Windows x64 and the linker required by your toolchain. For MSVC, install Visual Studio C++ Build Tools and the Windows SDK. Open PowerShell in the project root.

```powershell
cargo test --locked -- --test-threads=1
cargo build --release --locked
Copy-Item .\target\release\L7Tray.exe .\L7Tray.exe
.\embed-icon.ps1
```

The last command embeds the icon in the executable in the project root. Default tests cover macro conversion, recorded events, file storage, sleep parameters, and battery thresholds. They skip tests that require an interactive desktop or physical device. Passing tests do not verify actual DPI or sleep timing on a particular firmware version.

## License and acknowledgments

The current main branch is licensed under the [GNU General Public License, version 3 only (GPL-3.0-only)](LICENSE). Use, modification, and commercial use are permitted; distribution of GPL-covered programs or modified versions must comply with the GPL, including its source and same-license requirements. The previously published MIT-licensed v1.0.0 retains its original license; see [NOTICE](NOTICE) for historical copyright and license notices. Third-party dependencies retain their respective licenses; see [THIRD_PARTY.txt](THIRD_PARTY.txt). [Wireless Device Battery Monitor](https://github.com/krisgfx9/Wireless-Device-Battery-Monitor) helped inform the battery query implementation.
