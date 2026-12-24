// SPDX-License-Identifier: GPL-3.0-only
// Copyright (c) 2026 L7Tray contributors

// Profile zero on the L7 Air 1K: 77..79 are Bluetooth, 79..81 are 2.4 GHz.
const RADIO_SLEEP: u8 = 79;
const HOLD_TIMER: usize = 82;
static mut STANDBY: Option<[u8; 2]> = None;

static mut HOLD: bool = false;
static mut ANSWER: i32 = 0;
static HOLD_BUSY: AtomicBool = AtomicBool::new(false);
static TRANSFER: std::sync::Mutex<()> = std::sync::Mutex::new(());
fn preference() -> PathBuf {
    file().with_file_name("L7Tray-keep-awake.txt")
}
unsafe fn sync_hold(h: HWND, enable: bool) -> bool {
    if enable && SetTimer(h, HOLD_TIMER, 30000, None) == 0 {
        return false;
    }
    if !enable {
        KillTimer(h, HOLD_TIMER);
    }
    ANSWER = 0;
    HOLD = enable;
    true
}
unsafe fn heartbeat(h: HWND) {
    if !HOLD || HOLD_BUSY.swap(true, Ordering::Relaxed) {
        return;
    }
    let hwnd = h as usize;
    std::thread::spawn(move || {
        let ok = if let Ok(_guard) = TRANSFER.try_lock() {
            packet(5, 2, RADIO_SLEEP, 0).is_some()
        } else {
            HOLD_BUSY.store(false, Ordering::Relaxed);
            return;
        };
        PostMessageW(hwnd as _, WM_APP + 22, ok as usize, 0);
        HOLD_BUSY.store(false, Ordering::Relaxed);
    });
}
unsafe fn read_times() -> Option<[u8; 2]> {
    let p = packet(5, 2, RADIO_SLEEP, 0)?;
    Some([p[8], p[9]])
}
fn checked_minutes(a: u32, b: u32) -> Result<[u8; 2], &'static str> {
    if !(1..=254).contains(&a) || !(1..=254).contains(&b) {
        return Err("请填写 1 至 254 的整数分钟数。");
    }
    if b < a {
        return Err("二级睡眠时间不能早于一级。");
    }
    Ok([a as u8, b as u8])
}
fn factory_choices([a, b]: [u8; 2]) -> bool {
    matches!(a, 1 | 2 | 3 | 5 | 10 | 15) && matches!(b, 1 | 2 | 3 | 5 | 10 | 15 | 30)
}
unsafe fn save_times(before: [u8; 2], after: [u8; 2]) -> Result<(), &'static str> {
    let _guard = TRANSFER.lock().map_err(|_| "设备忙，请重试")?;
    let cfg = config().ok_or("设备没有响应，请唤醒鼠标再试。")?;
    let r = packet(5, 14, 72, 0).ok_or("无法读取原配置，未写入。")?;
    let mut tail = [0; 14];
    tail.copy_from_slice(&r[8..22]);
    if tail[7..9] != before || read_times() != Some(before) {
        return Err("配置已改变，请先刷新后再保存。");
    }
    if before == after {
        return Ok(());
    }
    tail[7..9].copy_from_slice(&after);
    if packet(1, 0, 0, 0).is_none() {
        return Err("未能进入设置模式，未写入待机时间。");
    }
    let _ = packet(6, 2, RADIO_SLEEP, u16::from_le_bytes(after));
    let _ = packet(2, 0, 0, 0);
    Sleep(200);
    if read_times() != Some(after)
        || packet(5, 14, 72, 0).is_none_or(|q| q[8..22] != tail)
        || config() != Some(cfg)
    {
        return Err("未能核实保存结果，请刷新后检查鼠标设置。");
    }
    Ok(())
}
#[test]
fn sleep_logic() {
    assert_eq!(checked_minutes(7, 20).unwrap(), [7, 20]);
    assert!(!factory_choices([7, 20]));
    assert!(factory_choices([3, 10]));
    assert!(checked_minutes(10, 3).is_err());
    assert!(checked_minutes(0, 0).is_err());
    assert!(checked_minutes(256, 500).is_err());
    assert_eq!(u16::from_le_bytes([7, 30]), 0x1e07);
}

const TIMES: [u8; 8] = [1, 2, 3, 5, 7, 10, 15, 30];
static mut MINI: HWND = null_mut();
static mut MINI_FONT: HFONT = null_mut();
unsafe fn power_menu(m: HMENU, prev: Option<[u8; 2]>) {
    let add = |menu: HMENU, id: usize, s: &str, f: u32| {
        AppendMenuW(menu, f, id, w(s).as_ptr());
    };
    let sub = CreatePopupMenu();
    let desc = if let Some(t) = prev {
        format!("鼠标待机     {} / {} 分钟", t[0], t[1])
    } else {
        "鼠标待机".into()
    };
    add(m, sub as _, &desc, MF_POPUP);
    if let Some(t) = prev {
        for i in 0..2 {
            let stage = CreatePopupMenu();
            add(
                sub,
                stage as _,
                &format!(
                    "{}级睡眠     {} 分钟",
                    if i == 0 { "一" } else { "二" },
                    t[i]
                ),
                MF_POPUP,
            );
            for (j, n) in TIMES.iter().enumerate() {
                let mut f = if *n == t[i] { MF_CHECKED } else { 0 };
                if i == 0 && *n > t[1] || i == 1 && *n < t[0] {
                    f |= MF_GRAYED
                }
                add(stage, 810 + i * 10 + j, &format!("{n} 分钟"), f)
            }
            add(stage, 801, "自定义两个时间…", 0);
        }
        add(sub, 801, "自定义时间…", 0);
        add(sub, 802, "恢复默认   3 / 10 分钟", 0);
    } else {
        add(sub, 0, "请唤醒鼠标后重新打开菜单", MF_GRAYED);
    }
    add(sub, 0, "", MF_SEPARATOR);
    add(
        sub,
        803,
        "不休眠尝试（实验）",
        if HOLD { MF_CHECKED } else { 0 },
    );
    if HOLD {
        add(
            sub,
            0,
            if ANSWER == 0 {
                "等待定时查询"
            } else if ANSWER > 0 {
                "已收到回复，不能保证不休眠"
            } else {
                "暂无回复，鼠标可能已休眠"
            },
            MF_GRAYED,
        );
    }
}
unsafe fn apply_sleep(h: HWND, prev: [u8; 2], next: [u8; 2]) -> bool {
    if prev == next {
        return true;
    }
    if !factory_choices(next) {
        let s=format!("一级 {} 分钟，二级 {} 分钟。\n\n包含原厂列表外的数值，鼠标可能忽略或限制时间。保存后会回读核对。继续吗？",next[0],next[1]);
        if MessageBoxW(
            h,
            w(&s).as_ptr(),
            w("自定义待机时间").as_ptr(),
            MB_YESNO | MB_ICONQUESTION,
        ) != IDYES
        {
            return false;
        }
    }
    match save_times(prev, next) {
        Ok(()) => true,
        Err(e) => {
            warn(h, e);
            false
        }
    }
}
unsafe fn power_choice(h: HWND, id: i32, prev: Option<[u8; 2]>) {
    if id == 803 {
        let next = !HOLD;
        if next&&MessageBoxW(h,w("原厂没有提供关闭睡眠的开关。启用后，托盘每 30 秒只读查询一次，尝试保持鼠标唤醒。可能增加耗电，不能保证生效，不会移动光标。\n\n是否开启？").as_ptr(),w("不休眠尝试").as_ptr(),MB_YESNO|MB_ICONQUESTION)!=IDYES{return}
        if !sync_hold(h, next) {
            warn(h, "无法启动定时器。");
            return;
        }
        if std::fs::write(preference(), if next { "1" } else { "0" }).is_err() {
            sync_hold(h, !next);
            warn(h, "无法保存开关状态。");
            return;
        }
        if next {
            heartbeat(h)
        }
        return;
    }
    let Some(t) = prev else { return };
    if id == 801 {
        mini(t);
        return;
    }
    let mut next = t;
    match id {
        802 => next = [3, 10],
        810..=817 => next[0] = TIMES[(id - 810) as usize],
        820..=827 => next[1] = TIMES[(id - 820) as usize],
        _ => return,
    }
    if checked_minutes(next[0] as u32, next[1] as u32).is_ok() {
        apply_sleep(h, t, next);
    }
}
unsafe fn mini(t: [u8; 2]) {
    if !MINI.is_null() {
        SetForegroundWindow(MINI);
        return;
    }
    let inst = GetModuleHandleW(null());
    let class = w("L7RadioSleep");
    let mut wc: WNDCLASSW = zeroed();
    wc.lpfnWndProc = Some(mini_proc);
    wc.hInstance = inst;
    wc.hIcon = app_icon(false);
    wc.lpszClassName = class.as_ptr();
    wc.hCursor = LoadCursorW(null_mut(), IDC_ARROW);
    wc.hbrBackground = GetSysColorBrush(COLOR_BTNFACE);
    RegisterClassW(&wc);
    let dc = GetDC(null_mut());
    let dpi = GetDeviceCaps(dc, LOGPIXELSX as i32);
    ReleaseDC(null_mut(), dc);
    let p = |v: i32| (v * dpi + 48) / 96;
    let mut pt = zeroed();
    GetCursorPos(&mut pt);
    let mut info: MONITORINFO = zeroed();
    info.cbSize = size_of_val(&info) as _;
    GetMonitorInfoW(MonitorFromPoint(pt, MONITOR_DEFAULTTONEAREST), &mut info);
    let style = WS_CAPTION | WS_SYSMENU;
    let ex = WS_EX_TOOLWINDOW | WS_EX_CONTROLPARENT;
    let mut r = RECT {
        left: 0,
        top: 0,
        right: p(320),
        bottom: p(172),
    };
    AdjustWindowRectEx(&mut r, style, 0, ex);
    let width = r.right - r.left;
    let height = r.bottom - r.top;
    let a = info.rcWork;
    let h = CreateWindowExW(
        ex,
        class.as_ptr(),
        w("L7 Air    ·    2.4 GHz 待机时间").as_ptr(),
        style,
        (pt.x - width / 2).min(a.right - width - 6).max(a.left),
        (pt.y - height - 8).min(a.bottom - height - 6).max(a.top),
        width,
        height,
        null_mut(),
        null_mut(),
        inst,
        null(),
    );
    if h.is_null() {
        warn(MAIN, "无法打开待机时间设置。");
        return;
    }
    MINI = h;
    STANDBY = Some(t);
    MINI_FONT = CreateFontW(
        -p(14),
        0,
        0,
        0,
        400,
        0,
        0,
        0,
        1,
        0,
        0,
        5,
        0,
        w("Microsoft YaHei UI").as_ptr(),
    );
    let ctl = |k: &str, s: &str, x, y, width, height, id: usize, style: u32| {
        let c = CreateWindowExW(
            0,
            w(k).as_ptr(),
            w(s).as_ptr(),
            WS_CHILD | WS_VISIBLE | style,
            p(x),
            p(y),
            p(width),
            p(height),
            h,
            id as _,
            inst,
            null(),
        );
        SendMessageW(c, WM_SETFONT, MINI_FONT as usize, 1);
        c
    };
    for i in 0..2 {
        let x = 16 + i * 150;
        ctl(
            "STATIC",
            if i == 0 {
                "一级睡眠（分钟）"
            } else {
                "二级睡眠（分钟）"
            },
            x,
            13,
            140,
            22,
            0,
            0,
        );
        let e = ctl(
            "EDIT",
            &t[i as usize].to_string(),
            x,
            40,
            137,
            30,
            11 + i as usize,
            WS_BORDER | WS_TABSTOP | ES_NUMBER as u32 | ES_CENTER as u32,
        );
        SendMessageW(e, 0xc5, 3, 0);
    }
    ctl(
        "STATIC",
        "输入 1–254 的整数，二级不得早于一级。",
        16,
        82,
        290,
        28,
        0,
        0,
    );
    ctl(
        "BUTTON",
        "保存到鼠标",
        16,
        119,
        137,
        36,
        1,
        WS_TABSTOP | BS_DEFPUSHBUTTON as u32,
    );
    ctl("BUTTON", "取消", 166, 119, 137, 36, 2, WS_TABSTOP);
    ShowWindow(h, SW_SHOW);
    SetForegroundWindow(h);
    let e = GetDlgItem(h, 11);
    SetFocus(e);
    SendMessageW(e, 0xb1, 0, -1);
}
unsafe extern "system" fn mini_proc(h: HWND, m: u32, a: usize, b: isize) -> isize {
    match m {
        WM_COMMAND if a == 1 => {
            match checked_minutes(
                GetDlgItemInt(h, 11, null_mut(), 0),
                GetDlgItemInt(h, 12, null_mut(), 0),
            ) {
                Ok(t) => {
                    if let Some(prev) = STANDBY {
                        if apply_sleep(h, prev, t) {
                            DestroyWindow(h);
                        }
                    }
                }
                Err(e) => warn(h, e),
            }
            0
        }
        WM_COMMAND if a == 2 => {
            DestroyWindow(h);
            0
        }
        WM_DESTROY => {
            DeleteObject(MINI_FONT);
            MINI = null_mut();
            STANDBY = None;
            0
        }
        _ => DefWindowProcW(h, m, a, b),
    }
}
#[test]
#[ignore = "requires a Windows desktop or attached device"]
fn tray_sleep_panel() {
    unsafe {
        let m = CreatePopupMenu();
        power_menu(m, Some([3, 10]));
        assert_eq!(GetMenuItemCount(GetSubMenu(m, 0)), 6);
        DestroyMenu(m);
        mini([3, 10]);
        let h = MINI;
        assert!(!h.is_null());
        assert_eq!(GetDlgItemInt(h, 11, null_mut(), 0), 3);
        put(h, 11, "7");
        put(h, 12, "19");
        assert_eq!(GetDlgItemInt(h, 12, null_mut(), 0), 19);
        SendMessageW(h, WM_COMMAND, 2, 0);
        assert!(MINI.is_null());
    }
}
