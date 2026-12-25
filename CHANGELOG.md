# L7Tray 更新日志 / Changelog

## v1.1.0 — 2026-12-25

### 新增

- **支持鼠标回报率设置**：DPI 设置页面本地读取当前配置，提供 125 Hz、250 Hz、500 Hz、1000 Hz 四档切换。
- 选择档位后写入鼠标配置并回读核对；设备休眠、无响应、配置变化或回读不一致时显示相应提示。
- 调整 DPI 设置面板布局，为回报率开关留出空间；增加回报率配置校验测试，确认修改时保留其他配置字节（包括 DPI 档位）。

### 使用说明

插入 L7 Air 1K 的 2.4 GHz 接收器，唤醒鼠标，在托盘左键打开「DPI 设置」，选择所需回报率。若设备无法核实，请先刷新。档位为设备配置值，并非实测 USB 回报率；其他型号、连接模式及固件未逐一验证。

Windows x64 便携版。源码采用 GPL-3.0-only，保留历史许可及第三方依赖声明。v1.0.0 历史版本不变。

### English

- Added device polling-rate presets: 125, 250, 500 and 1000 Hz.
- Readback verification after configuration changes, with errors for stale or unavailable device configuration.
- Updated DPI settings layout and added tests for preserving other configuration bytes.
- Polling rate is the configured preset, not a measured USB report frequency. Target: L7 Air 1K with its 2.4 GHz receiver.
