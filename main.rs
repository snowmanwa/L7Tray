// SPDX-License-Identifier: GPL-3.0-only
// Copyright (c) 2026 L7Tray contributors

#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
use std::{
    mem::*,
    ptr::*,
    sync::atomic::{AtomicBool, Ordering},
};
use windows_sys::Win32::{
    Devices::{DeviceAndDriverInstallation::*, HumanInterfaceDevice::*},
    Foundation::*,
    Storage::FileSystem::*,
    System::{LibraryLoader::*, Registry::*, Threading::*, IO::*},
    UI::{Shell::*, WindowsAndMessaging::*},
};
fn w(s: &str) -> Vec<u16> {
    s.encode_utf16().chain([0]).collect()
}
unsafe fn packet(cmd: u8, len: u8, off: u8, value: u16) -> Option<[u8; 512]> {
    static BUS: std::sync::Mutex<()> = std::sync::Mutex::new(());
    let _guard = BUS.lock().ok()?;
    let mut guid = zeroed();
    HidD_GetHidGuid(&mut guid);
    let mut paths = [0u16; 16384];
    if CM_Get_Device_Interface_ListW(&guid, null(), paths.as_mut_ptr(), paths.len() as _, 0) != 0 {
        return None;
    }
    for path in paths.split(|x| *x == 0).take_while(|p| !p.is_empty()) {
        if !String::from_utf16_lossy(path)
            .to_ascii_lowercase()
            .contains("hid#vid_320f&pid_226f&mi_01&col02#")
        {
            continue;
        }
        let h = CreateFileW(
            path.as_ptr(),
            GENERIC_READ | GENERIC_WRITE,
            3,
            null(),
            OPEN_EXISTING,
            FILE_FLAG_OVERLAPPED,
            null_mut(),
        );
        if h == INVALID_HANDLE_VALUE {
            eprintln!("{}", GetLastError());
            continue;
        }
        let mut pp = 0;
        let mut c: HIDP_CAPS = zeroed();
        if HidD_GetPreparsedData(h, &mut pp) != 0 {
            HidP_GetCaps(pp, &mut c);
            HidD_FreePreparsedData(pp);
        }
        let result = if c.UsagePage == 0xff1c
            && c.Usage == 0x92
            && c.InputReportByteLength >= 10
            && c.OutputReportByteLength >= 32
        {
            let ev = CreateEventW(null(), 1, 0, null());
            let mut result = None;
            if !ev.is_null() {
                let mut buf = [0u8; 512];

                let sum = cmd as u16 + len as u16 + off as u16 + (value & 255) + (value >> 8);
                let head = [
                    4,
                    sum as u8,
                    (sum >> 8) as u8,
                    cmd,
                    len,
                    off,
                    0,
                    0,
                    value as u8,
                    (value >> 8) as u8,
                ];
                buf[..10].copy_from_slice(&head);
                for i in 0..10 {
                    let mut ov: OVERLAPPED = zeroed();
                    ov.hEvent = ev;
                    ResetEvent(ev);
                    let mut n = 0;
                    let ok = if i == 0 {
                        WriteFile(
                            h,
                            buf.as_ptr(),
                            c.OutputReportByteLength.min(512) as _,
                            &mut n,
                            &mut ov,
                        )
                    } else {
                        buf.fill(0);
                        ReadFile(
                            h,
                            buf.as_mut_ptr(),
                            c.InputReportByteLength.min(512) as _,
                            &mut n,
                            &mut ov,
                        )
                    };
                    if ok == 0 && GetLastError() != ERROR_IO_PENDING {
                        break;
                    }
                    if WaitForSingleObject(ev, 1200) != 0 {
                        CancelIoEx(h, &ov);
                        GetOverlappedResult(h, &ov, &mut n, 1);
                        break;
                    }
                    if GetOverlappedResult(h, &ov, &mut n, 1) == 0 {
                        break;
                    }
                    if i > 0 && n >= 8 + len as u32 && buf[..7] == head[..7] && buf[7] == 0 {
                        result = Some(buf);
                        break;
                    }
                }
                CloseHandle(ev);
            }
            result
        } else {
            None
        };
        CloseHandle(h);
        return result;
    }
    None
}

static BUSY: AtomicBool = AtomicBool::new(false);
static mut LEVEL: i32 = -1;
static mut TASK: u32 = 0;
static mut ADDED: bool = false;
const RUN: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";
const APP: &str = "L7Tray";

unsafe fn startup(change: Option<bool>) -> bool {
    let mut key = null_mut();
    if RegOpenKeyExW(
        HKEY_CURRENT_USER,
        w(RUN).as_ptr(),
        0,
        KEY_QUERY_VALUE | KEY_SET_VALUE,
        &mut key,
    ) != 0
    {
        return false;
    }
    let name = w(APP);
    let val = w(&format!(
        "\"{}\"",
        std::env::current_exe().unwrap().display()
    ));
    let ok = match change {
        None => {
            RegQueryValueExW(
                key,
                name.as_ptr(),
                null(),
                null_mut(),
                null_mut(),
                null_mut(),
            ) == 0
        }
        Some(true) => {
            RegSetValueExW(
                key,
                name.as_ptr(),
                0,
                REG_SZ,
                val.as_ptr().cast(),
                (val.len() * 2) as _,
            ) == 0
        }
        Some(false) => RegDeleteValueW(key, name.as_ptr()) == 0,
    };
    RegCloseKey(key);
    ok
}
unsafe fn icon(v: i32) -> HICON {
    let mut data = [0u32; 1024];
    let color = if v < 0 {
        0xffbcc6d2
    } else if v >= 128 {
        0xff77f0b6
    } else if v <= 20 {
        0xffff997d
    } else {
        0xff7fe3ff
    };
    // Seven rows of five pixels per digit.
    let glyphs = [
        [14, 27, 27, 27, 27, 27, 14],
        [4, 12, 28, 12, 12, 12, 30],
        [30, 3, 3, 14, 24, 24, 31],
        [30, 3, 3, 14, 3, 3, 30],
        [6, 14, 22, 22, 31, 6, 6],
        [31, 24, 24, 30, 3, 3, 30],
        [14, 24, 24, 30, 27, 27, 14],
        [31, 3, 6, 6, 12, 12, 12],
        [14, 27, 27, 14, 27, 27, 14],
        [14, 27, 27, 15, 3, 3, 14],
        [0, 0, 0, 31, 0, 0, 0],
    ];
    let s = if v < 0 {
        "--".into()
    } else {
        (v & 127).to_string()
    };
    for y in 0..32 {
        for x in 0..32 {
            let xx = x.min(31 - x);
            let yy = y.min(31 - y);
            if xx + yy < 3 {
                continue;
            }
            let col = ((x as f32 / 32.0) * (6 * s.len() + 1) as f32) as usize;
            let digit = col.saturating_sub(1) / 6;
            let dx = col.saturating_sub(1) % 6;
            let ink = col > 0
                && digit < s.len()
                && dx < 5
                && (2..30).contains(&y)
                && glyphs[(s.as_bytes()[digit].wrapping_sub(48) as usize).min(10)][(y - 2) / 4]
                    & (16 >> dx)
                    != 0;
            data[(31 - y) * 32 + x] = if ink { 0xff102236 } else { color };
        }
    }
    let mut bmi: BITMAPINFO = zeroed();
    bmi.bmiHeader.biSize = size_of::<BITMAPINFOHEADER>() as _;
    bmi.bmiHeader.biWidth = 32;
    bmi.bmiHeader.biHeight = 32;
    bmi.bmiHeader.biPlanes = 1;
    bmi.bmiHeader.biBitCount = 32;
    let mut bits = null_mut();
    let color = CreateDIBSection(null_mut(), &bmi, DIB_RGB_COLORS, &mut bits, null_mut(), 0);
    if color.is_null() {
        return null_mut();
    }
    copy_nonoverlapping(data.as_ptr(), bits.cast::<u32>(), 1024);
    let mask = CreateBitmap(32, 32, 1, 1, [0u8; 128].as_ptr().cast());
    let icon = CreateIconIndirect(&ICONINFO {
        fIcon: 1,
        xHotspot: 0,
        yHotspot: 0,
        hbmMask: mask,
        hbmColor: color,
    });
    DeleteObject(mask);
    DeleteObject(color);
    icon
}
unsafe fn label() -> String {
    let v = LEVEL;
    if v < 0 {
        "L7 Air 1K  ·  暂无读数".into()
    } else {
        format!(
            "L7 Air 1K  ·  {}%{}",
            v & 127,
            if v >= 128 { "  正在充电" } else { "" }
        )
    }
}
unsafe fn tray(h: HWND, remove: bool) {
    let mut d: NOTIFYICONDATAW = zeroed();
    d.cbSize = size_of_val(&d) as _;
    d.hWnd = h;
    d.uID = 7;
    if remove {
        Shell_NotifyIconW(NIM_DELETE, &d);
        return;
    }
    d.uFlags = NIF_MESSAGE | NIF_TIP | NIF_ICON;
    d.uCallbackMessage = WM_APP + 1;
    d.hIcon = icon(LEVEL);
    let t = w(&label());
    d.szTip[..t.len()].copy_from_slice(&t);
    ADDED =
        (ADDED && Shell_NotifyIconW(NIM_MODIFY, &d) != 0) || Shell_NotifyIconW(NIM_ADD, &d) != 0;
    DestroyIcon(d.hIcon);
}
unsafe fn refresh(h: HWND) {
    if BUSY.swap(true, Ordering::Relaxed) {
        return;
    }
    let id = h as usize;
    std::thread::spawn(move || {
        let level = battery().unwrap_or(-1);
        PostMessageW(id as _, WM_APP + 2, 0, level as _);
        BUSY.store(false, Ordering::Relaxed);
    });
}
unsafe fn warn(h: HWND, s: &str) {
    MessageBoxW(
        h,
        w(s).as_ptr(),
        w("机械师 L7 Air").as_ptr(),
        MB_ICONWARNING,
    );
}
unsafe fn menu(h: HWND) {
    let m = CreatePopupMenu();
    let add = |m: HMENU, id: usize, s: &str, flags: u32| {
        AppendMenuW(m, flags, id, w(s).as_ptr());
    };
    add(m, 1, &format!("{}     刷新", label()), 0);
    add(m, 0, "", MF_SEPARATOR);
    let prev = config();
    if let Some(d) = prev {
        let dpi = CreatePopupMenu();
        let stages = stages(&d);
        for (i, n) in stages.iter().enumerate() {
            add(
                dpi,
                500 + i,
                &format!("第 {} 档     {n} DPI", i + 1),
                if i == d[12] as usize { MF_CHECKED } else { 0 },
            );
        }
        add(
            m,
            dpi as _,
            &format!("鼠标 DPI     {}", stages[d[12] as usize]),
            MF_POPUP,
        );
        add(m, 600, "设置", 0);
    } else {
        add(m, 0, "DPI 档位暂不可用", MF_GRAYED);
    }
    let times = if prev.is_some() { read_times() } else { None };
    power_menu(m, times);
    add(m, 0, "", MF_SEPARATOR);
    macro_menu(m);
    add(m, 0, "", MF_SEPARATOR);
    add(
        m,
        3,
        "登录 Windows 时启动",
        if startup(None) { MF_CHECKED } else { 0 },
    );
    add(m, 4, "退出托盘", 0);
    let mut pt = zeroed();
    GetCursorPos(&mut pt);
    SetForegroundWindow(h);
    let choice = TrackPopupMenu(
        m,
        TPM_RETURNCMD | TPM_RIGHTBUTTON | TPM_BOTTOMALIGN | TPM_RIGHTALIGN,
        pt.x,
        pt.y,
        0,
        h,
        null(),
    );
    DestroyMenu(m);
    PostMessageW(h, WM_NULL, 0, 0);
    match choice {
        1 => refresh(h),
        801..=827 => power_choice(h, choice, times),
        500..=504 => {
            if !prev.is_some_and(|d| save((choice - 500) as usize, d, None)) {
                warn(h, "未能确认 DPI 已切换，请刷新后检查。")
            }
        }
        600 => {
            if let Some(d) = prev {
                editor(d[12] as usize, d)
            }
        }
        700..=701 => {
            if let Some(d) = prev {
                editor(d[12] as usize, d);
                SIDE = (choice - 700) as usize;
                command(EDITOR, 61);
            }
        }
        200..=399 => edit(h, choice),
        3 => {
            if !startup(Some(!startup(None))) {
                warn(h, "无法更改启动项。")
            }
        }
        4 => {
            DestroyWindow(h);
        }
        _ => {}
    }
}

unsafe extern "system" fn proc(h: HWND, m: u32, a: usize, b: isize) -> isize {
    match m {
        WM_CREATE => {
            load_mac();
            load_clips();
            library_load();
            sync_hook(h);
            tray(h, false);
            refresh(h);
            active();
            SetTimer(h, 1, 60000, None);
            if std::fs::read_to_string(preference()).as_deref().ok() == Some("1") {
                sync_hold(h, true);
            }
        }
        WM_TIMER if a == HOLD_TIMER => heartbeat(h),
        x if x == WM_APP + 22 => {
            if HOLD {
                ANSWER = if a == 1 { 1 } else { -1 };
            }
        }
        x if x == REC_MSG => recording_cmd(a),
        WM_HOTKEY if MODE != 0 => {
            if a == 722 {
                end_request(true)
            } else if a == 721 {
                if MODE == 1 {
                    recording_cmd(0)
                } else if MODE == 2 {
                    end_request(false)
                }
            }
        }
        WM_TIMER if a == 71 => {
            if MODE == 1 || MODE == 2 {
                if elapsed() >= LIMIT {
                    end_request(MODE == 1)
                } else {
                    banner();
                    InvalidateRect(INDICATOR, null(), 0);
                }
            }
        }
        x if x == WM_APP + 3 => play(a),
        WM_TIMER => {
            if active() {
                refresh(h)
            }
        }
        WM_DESTROY => {
            if MODE != 0 {
                cleanup_recording()
            }
            tray(h, true);
            PostQuitMessage(0)
        }
        x if x == WM_APP + 1 => {
            if MODE != 0 {
                if b as u32 == WM_LBUTTONUP {
                    end_request(MODE == 1)
                }
                return 0;
            }
            if b as u32 == WM_LBUTTONUP {
                if let Some(d) = config() {
                    editor(d[12] as usize, d)
                } else {
                    editor(0, [0; 72]);
                }
            } else if b as u32 == WM_RBUTTONUP {
                menu(h)
            }
        }
        x if x == WM_APP + 2 => {
            let (state, send) = alert(b as i32, LOW);
            LOW = state;
            if send {
                notify_low(h, b as i32)
            }
            if LEVEL != b as i32 || !ADDED {
                LEVEL = b as i32;
                if !EDITOR.is_null() {
                    InvalidateRect(EDITOR, null(), 0);
                }
                tray(h, false);
            }
        }
        x if x == TASK && x != 0 => {
            ADDED = false;
            tray(h, false);
        }
        _ => return DefWindowProcW(h, m, a, b),
    }
    0
}
fn main() {
    unsafe {
        SetProcessDPIAware();
        let class = w("MachenikeL7TrayV1");
        let prev = FindWindowW(class.as_ptr(), null());
        if !prev.is_null() {
            PostMessageW(prev, WM_APP + 1, 0, WM_LBUTTONUP as _);
            return;
        }
        TASK = RegisterWindowMessageW(w("TaskbarCreated").as_ptr());
        let mut wc: WNDCLASSW = zeroed();
        wc.lpfnWndProc = Some(proc);
        wc.hInstance = GetModuleHandleW(null());
        wc.hIcon = app_icon(false);
        wc.lpszClassName = class.as_ptr();
        if RegisterClassW(&wc) == 0 {
            return;
        }
        let h = CreateWindowExW(
            WS_EX_TOOLWINDOW,
            class.as_ptr(),
            w(APP).as_ptr(),
            WS_POPUP,
            0,
            0,
            0,
            0,
            null_mut(),
            null_mut(),
            wc.hInstance,
            null(),
        );
        if h.is_null() {
            return;
        }
        set_app_icons(h);
        if std::env::args().any(|s| s == "--panel" || s == "--macros" || s == "--library") {
            {
                let d = config().unwrap_or([0; 72]);
                editor(d[12] as usize, d);
                if std::env::args().any(|s| s == "--macros" || s == "--library") {
                    command(
                        EDITOR,
                        if std::env::args().any(|s| s == "--library") {
                            62
                        } else {
                            61
                        },
                    );
                }
            }
        }
        let mut msg = zeroed();
        while GetMessageW(&mut msg, null_mut(), 0, 0) > 0 {
            if !MINI.is_null() && GetForegroundWindow() == MINI {
                if msg.message == WM_KEYDOWN && matches!(msg.wParam, 13 | 27) {
                    SendMessageW(
                        MINI,
                        WM_COMMAND,
                        if msg.wParam == 27 || GetFocus() == GetDlgItem(MINI, 2) {
                            2
                        } else {
                            1
                        },
                        0,
                    );
                    continue;
                }
                if IsDialogMessageW(MINI, &msg) != 0 {
                    continue;
                }
            }
            if !EDITOR.is_null()
                && GetForegroundWindow() == EDITOR
                && msg.message == WM_KEYDOWN
                && matches!(msg.wParam, 13 | 27)
            {
                if msg.lParam & (1 << 30) == 0 {
                    let id = match msg.wParam {
                        27 => 2,
                        _ => 1,
                    };
                    SendMessageW(EDITOR, WM_COMMAND, id, 0);
                }
                continue;
            }
            if !EDITOR.is_null() && IsDialogMessageW(EDITOR, &msg) != 0 {
                continue;
            }
            TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
    }
}

use std::cell::RefCell;
use windows_sys::Win32::UI::Input::KeyboardAndMouse::*;
thread_local! {
 static MAC:RefCell<[Vec<usize>;2]>=RefCell::new([vec![],vec![]]);
}
static mut HOOK: HHOOK = null_mut();
static mut MAIN: HWND = null_mut();
static PLAY: AtomicBool = AtomicBool::new(false);
const ACTIONS: &[(&str, &[u16])] = &[
    ("等待 100 毫秒", &[]),
    ("等待 500 毫秒", &[]),
    ("复制", &[17, 67]),
    ("粘贴", &[17, 86]),
    ("剪切", &[17, 88]),
    ("全选", &[17, 65]),
    ("撤销", &[17, 90]),
    ("保存", &[17, 83]),
    ("关闭标签页", &[17, 87]),
    ("恢复标签页", &[17, 16, 84]),
    ("切换窗口", &[18, 9]),
    ("回车", &[13]),
    ("空格", &[32]),
    ("Esc", &[27]),
    ("Tab", &[9]),
    ("退格", &[8]),
    ("鼠标左击", &[]),
    ("鼠标右击", &[]),
];
fn actions() -> Vec<(String, Vec<u16>)> {
    let mut out: Vec<_> = ACTIONS
        .iter()
        .map(|(s, k)| (s.to_string(), k.to_vec()))
        .collect();
    for k in (65..=90).chain(48..=57) {
        out.push(((k as u8 as char).to_string(), vec![k]));
    }
    out
}
unsafe extern "system" fn hook(code: i32, a: usize, b: isize) -> isize {
    if code == 0 && MODE != 0 {
        if mouse_event(a as u32, &*(b as *const MSLLHOOKSTRUCT)) {
            return 1;
        }
    } else if code == 0 && matches!(a as u32, WM_XBUTTONDOWN | WM_XBUTTONUP) {
        let p = &*(b as *const MSLLHOOKSTRUCT);
        let side = (p.mouseData >> 16) as usize;
        if p.flags & 1 == 0
            && (1..=2).contains(&side)
            && (clip(side - 1) || MAC.with(|m| !m.borrow()[side - 1].is_empty()))
        {
            if a as u32 == WM_XBUTTONDOWN {
                PostMessageW(MAIN, WM_APP + 3, side - 1, 0);
            }
            return 1;
        }
    }
    CallNextHookEx(null_mut(), code, a, b)
}
unsafe fn sync_hook(h: HWND) {
    MAIN = h;
    if MODE != 0 || clip(0) || clip(1) || MAC.with(|m| m.borrow().iter().any(|v| !v.is_empty())) {
        if HOOK.is_null() {
            HOOK = SetWindowsHookExW(WH_MOUSE_LL, Some(hook), GetModuleHandleW(null()), 0);
            if HOOK.is_null() {
                warn(h, "侧键宏未能启用。")
            }
        }
    } else if !HOOK.is_null() {
        UnhookWindowsHookEx(HOOK);
        HOOK = null_mut();
    }
}
fn file() -> std::path::PathBuf {
    std::path::PathBuf::from(std::env::var_os("LOCALAPPDATA").unwrap_or_default())
        .join("L7Tray-macros.txt")
}
fn load_mac() {
    if let Ok(s) = std::fs::read_to_string(file()) {
        let n = actions().len();
        MAC.with(|m| {
            for (v, line) in m.borrow_mut().iter_mut().zip(s.lines()) {
                *v = line
                    .split_whitespace()
                    .filter_map(|s| s.parse::<usize>().ok())
                    .filter(|x| *x < n)
                    .take(16)
                    .collect()
            }
        })
    }
}
unsafe fn edit(h: HWND, c: i32) {
    let side = (c as usize - 200) / 100;
    let op = c as usize % 100;
    let s = MAC.with(|m| {
        let mut arr = m.borrow_mut();
        let v = &mut arr[side];
        match op {
            90 => v.clear(),
            91 => {
                v.pop();
            }
            x if x < actions().len() && v.len() < 16 => v.push(x),
            _ => {}
        }
        arr.iter()
            .map(|v| {
                v.iter()
                    .map(|x| x.to_string())
                    .collect::<Vec<_>>()
                    .join(" ")
            })
            .collect::<Vec<_>>()
            .join("\n")
            + "\n"
    });
    if std::fs::write(file(), s).is_err() {
        warn(h, "侧键设置未能保存。")
    }
    sync_hook(h)
}
unsafe fn play(side: usize) {
    if side >= 2 || MODE != 0 {
        return;
    }
    if PLAY.swap(true, Ordering::Relaxed) {
        ABORT.store(true, Ordering::Relaxed);
        return;
    }
    ABORT.store(false, Ordering::Relaxed);
    if clip(side) {
        let data = CLIPS.with(|c| c.borrow()[side].clone());
        std::thread::spawn(move || replay(data));
        return;
    }
    let steps = MAC.with(|m| m.borrow()[side].clone());
    std::thread::spawn(move || {
        let all = actions();
        for op in steps {
            if ABORT.load(Ordering::Relaxed) {
                break;
            }
            if op < 2 {
                Sleep(if op == 0 { 100 } else { 500 });
                continue;
            }
            let mut input: Vec<INPUT> = Vec::new();
            if op == 16 || op == 17 {
                for flag in if op == 16 {
                    [MOUSEEVENTF_LEFTDOWN, MOUSEEVENTF_LEFTUP]
                } else {
                    [MOUSEEVENTF_RIGHTDOWN, MOUSEEVENTF_RIGHTUP]
                } {
                    let mut i: INPUT = zeroed();
                    i.r#type = INPUT_MOUSE;
                    i.Anonymous.mi.dwFlags = flag;
                    input.push(i);
                }
            } else {
                let keys = &all[op].1;
                for (j, k) in keys.iter().chain(keys.iter().rev()).enumerate() {
                    let mut i: INPUT = zeroed();
                    i.r#type = INPUT_KEYBOARD;
                    i.Anonymous.ki.wVk = *k;
                    if j >= keys.len() {
                        i.Anonymous.ki.dwFlags = KEYEVENTF_KEYUP
                    }
                    input.push(i);
                }
            }
            SendInput(input.len() as _, input.as_ptr(), size_of::<INPUT>() as _);
            Sleep(35);
        }
        PLAY.store(false, Ordering::Relaxed);
    });
}
unsafe fn macro_menu(m: HMENU) {
    let add = |m: HMENU, id: usize, s: &str, f: u32| {
        AppendMenuW(m, f, id, w(s).as_ptr());
    };
    let all = actions();
    for side in 0..2 {
        let sub = CreatePopupMenu();
        let base = 200 + side * 100;
        let v = MAC.with(|m| m.borrow()[side].clone());
        let name = if side == 0 { "后侧键" } else { "前侧键" };
        if clip(side) {
            add(m, 700 + side, &format!("{name}     录制宏…"), 0);
            continue;
        }
        let caption = match v.len() {
            0 => "默认".into(),
            1 => all[v[0]].0.clone(),
            n => format!("宏 · {n} 步"),
        };
        add(m, sub as _, &format!("{name}     {caption}"), MF_POPUP);
        for (i, &x) in v.iter().enumerate() {
            add(sub, 0, &format!("{:02}    {}", i + 1, all[x].0), MF_GRAYED);
        }
        if !v.is_empty() {
            add(sub, base + 91, "撤回最后一步", 0);
            add(sub, base + 90, "清空宏，恢复默认侧键", 0);
            add(sub, 0, "", MF_SEPARATOR);
        }
        if v.len() < 16 {
            for (title, range) in [
                ("添加快捷键", 2..11),
                ("添加字母", 18..44),
                ("添加数字", 44..54),
                ("添加按键或点击", 11..18),
                ("添加等待", 0..2),
            ] {
                let group = CreatePopupMenu();
                add(sub, group as _, title, MF_POPUP);
                for i in range {
                    add(group, base + i, &all[i].0, 0);
                }
            }
        }
    }
}

unsafe fn battery() -> Option<i32> {
    let _guard = TRANSFER.lock().ok()?;
    let b = packet(26, 2, 0, 0)?;
    (b[8] <= 100 && b[9] <= 2).then_some(b[8] as i32 + if b[9] > 0 { 128 } else { 0 })
}
unsafe fn config() -> Option<[u8; 72]> {
    let caps = packet(3, 34, 0, 0)?;
    if caps[17..20] != [0x95, 0x33, 50] {
        return None;
    }
    let mut d = [0; 72];
    for i in [0, 24, 48] {
        let r = packet(5, 24, i as u8, 0)?;
        d[i..i + 24].copy_from_slice(&r[8..32]);
    }
    if d[0] != 0 || d[12] >= 5 {
        return None;
    }
    if stages(&d)
        .iter()
        .enumerate()
        .any(|(i, &v)| d[14 + 9 * i] != 1 || v < 100 || v > 26000)
    {
        return None;
    }
    Some(d)
}

fn stages(d: &[u8; 72]) -> [u16; 5] {
    std::array::from_fn(|i| {
        let j = 16 + 9 * i;
        u16::from_le_bytes([d[j], d[j + 1]]).saturating_mul(50)
    })
}
// Profile zero stores the polling rate index immediately before the active DPI slot.
const RATE_OFFSET: usize = 11;
const RATES: [u16; 4] = [125, 250, 500, 1000];

fn rate_change(mut d: [u8; 72], index: usize) -> Option<[u8; 72]> {
    if d[RATE_OFFSET] as usize >= RATES.len() || index >= RATES.len() || stages(&d)[0] == 0 {
        return None;
    }
    d[RATE_OFFSET] = index as u8;
    Some(d)
}

unsafe fn set_rate(d: [u8; 72], index: usize) -> Result<[u8; 72], &'static str> {
    let expected = rate_change(d, index).ok_or("回报率不可用，请刷新设备")?;
    let _guard = TRANSFER.lock().map_err(|_| "设备忙，请重试")?;
    if config() != Some(d)
        || packet(5, 1, RATE_OFFSET as u8, 0).is_none_or(|r| r[8] != d[RATE_OFFSET])
    {
        return Err("配置已变化或设备无响应，请唤醒鼠标后刷新");
    }
    if expected == d {
        return Ok(d);
    }
    if packet(1, 0, 0, 0).is_none() {
        return Err("无法进入设置模式，未修改回报率");
    }
    let _ = packet(6, 1, RATE_OFFSET as u8, index as u16);
    let _ = packet(2, 0, 0, 0);
    Sleep(200);
    if config() != Some(expected) {
        return Err("无法核实回报率，请唤醒鼠标后刷新");
    }
    Ok(expected)
}

#[test]
fn rate_preserves_dpi() {
    let mut d = [1u8; 72];
    d[0] = 0;
    d[12] = 4;
    assert_eq!(RATES, [125, 250, 500, 1000]);
    for old in 0..4 {
        d[11] = old;
        for i in 0..4 {
            let mut expected = d;
            expected[11] = i as u8;
            assert_eq!(rate_change(d, i), Some(expected));
        }
    }
    assert_eq!(rate_change(d, 4), None);
    d[11] = 255;
    assert_eq!(rate_change(d, 1), None);
    assert_eq!(rate_change([0; 72], 1), None);
}

unsafe fn save(slot: usize, d: [u8; 72], new: Option<u16>) -> bool {
    let Ok(_guard) = TRANSFER.lock() else {
        return false;
    };
    if slot >= 5 || config() != Some(d) {
        return false;
    }
    let mut expected = d;
    let (offset, len, value) = if let Some(n) = new {
        if !(100..=26000).contains(&n) || n % 50 != 0 {
            return false;
        }
        let j = 16 + slot * 9;
        expected[j..j + 2].copy_from_slice(&(n / 50).to_le_bytes());
        (j, 2, n / 50)
    } else {
        expected[12] = slot as u8;
        (12, 1, slot as u16)
    };
    if expected == d {
        return true;
    }
    if packet(1, 0, 0, 0).is_none() {
        return false;
    }
    let _ = packet(6, len, offset as u8, value);
    let _ = packet(2, 0, 0, 0);
    Sleep(180);
    config() == Some(expected)
}
static mut EDITOR: HWND = null_mut();
static mut TARGET: Option<(usize, [u8; 72])> = None;

include!("dashboard.rs");
include!("recorder.rs");
include!("library.rs");
static mut LOW: bool = false;
fn alert(level: i32, already: bool) -> (bool, bool) {
    if level < 0 {
        return (already, false);
    }
    if level >= 128 || level >= 5 {
        return (false, false);
    }
    (true, !already)
}
#[test]
fn thresholds() {
    assert_eq!(alert(5, false), (false, false));
    assert_eq!(alert(4, false), (true, true));
    assert_eq!(alert(0, true), (true, false));
    assert_eq!(alert(130, false), (false, false));
    assert_eq!(alert(-1, true), (true, false));
}
#[test]
#[ignore = "requires a Windows desktop or attached device"]
fn read_only() {
    unsafe {
        println!(
            "battery {:?}, stages {:?}",
            battery(),
            config().map(|d| (stages(&d), d[12]))
        );
    }
}

use windows_sys::Win32::Graphics::Gdi::*;
unsafe fn notify_low(h: HWND, v: i32) {
    let mut d: NOTIFYICONDATAW = zeroed();
    d.cbSize = size_of_val(&d) as _;
    d.hWnd = h;
    d.uID = 7;
    d.uFlags = NIF_INFO;
    d.dwInfoFlags = NIIF_WARNING;
    let title = w("机械师 L7 Air · 鼠标电量不足");
    let msg = w(&format!("剩余电量 {}%，请给鼠标充电。", v));
    d.szInfoTitle[..title.len()].copy_from_slice(&title);
    d.szInfo[..msg.len()].copy_from_slice(&msg);
    if Shell_NotifyIconW(NIM_MODIFY, &d) == 0 {
        LOW = false
    }
}
static mut LAST: u32 = 0;
unsafe fn active() -> bool {
    let mut l: LASTINPUTINFO = zeroed();
    l.cbSize = size_of_val(&l) as _;
    if GetLastInputInfo(&mut l) == 0 {
        return true;
    }
    let changed = LAST != l.dwTime;
    LAST = l.dwTime;
    changed
}

#[test]
#[ignore = "requires a Windows desktop or attached device"]
fn panel_check() {
    unsafe {
        let mut d = [0u8; 72];
        for (i, v) in [10, 16, 24, 40, 80].iter().enumerate() {
            d[16 + 9 * i] = *v;
        }
        editor(3, d);
        for i in 0..4 {
            assert_eq!(hit(400 + i * 96, 390), 40 + i);
        }
        assert_eq!(hit(400, 330), 4);
        assert_eq!(hit(550, 330), 1);
        let h = EDITOR;
        assert!(!h.is_null());
        assert_ne!(IsWindowVisible(GetDlgItem(h, 10)), 0);
        SendMessageW(h, WM_COMMAND, 21, 0);
        assert_eq!(GetDlgItemInt(h, 10, null_mut(), 0), stages(&d)[1] as u32);
        put(h, 10, "1350");
        assert_eq!(GetDlgItemInt(h, 10, null_mut(), 0), 1350);
        command(h, 61);
        assert_eq!(IsWindowVisible(GetDlgItem(h, 10)), 0);
        command(h, 62);
        assert_eq!(hit(710, 99), 201);
        assert_eq!(hit(588, 100), 200);
        command(h, 60);
        assert_ne!(IsWindowVisible(GetDlgItem(h, 10)), 0);
        DestroyWindow(h);
    }
}

unsafe fn app_icon(small: bool) -> HICON {
    let n = GetSystemMetrics(if small { SM_CXSMICON } else { SM_CXICON });
    LoadImageW(
        GetModuleHandleW(null()),
        101usize as _,
        IMAGE_ICON,
        n,
        n,
        LR_SHARED,
    ) as HICON
}
unsafe fn set_app_icons(h: HWND) {
    for (kind, small) in [(ICON_BIG, false), (ICON_SMALL, true)] {
        let icon = app_icon(small);
        if !icon.is_null() {
            SendMessageW(h, WM_SETICON, kind as usize, icon as isize);
        }
    }
}
include!("import.rs");

#[test]
#[ignore = "requires a Windows desktop or attached device"]
fn offline_library() {
    unsafe {
        editor(0, [0; 72]);
        let h = EDITOR;
        assert!(!h.is_null());
        assert_eq!(PAGE as i32, 2);
        assert_eq!(IsWindowVisible(GetDlgItem(h, 10)), 0);
        assert_eq!(hit(591, 101), 200);
        DestroyWindow(h);
    }
}
#[test]
#[ignore = "requires a Windows desktop or attached device"]
fn sleep_probe() {
    unsafe {
        println!(
            "sleep section: {:?}",
            packet(5, 14, 72, 0).map(|r| r[8..22].to_vec())
        );
        println!(
            "sleep direct: {:?}",
            packet(5, 2, 79, 0).map(|r| r[8..10].to_vec())
        );
    }
}

include!("standby.rs");
