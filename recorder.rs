// SPDX-License-Identifier: GPL-3.0-only
// Copyright (c) 2026 L7Tray contributors

// All hooks and recording state are owned by the tray message thread.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Step {
    ms: u32,
    kind: u32,
    x: i32,
    y: i32,
}
const LIMIT: u32 = 60000;
const MAX: usize = 6000;
const REC_MSG: u32 = WM_APP + 21;
static mut MODE: u8 = 0; // 0 idle, 1 armed, 2 recording, 3 finishing
static mut INDICATOR: HWND = null_mut();
static mut KEYHOOK: HHOOK = null_mut();
static mut POINTER: bool = true;
static mut REC_SIDE: usize = 0;
static mut LAST_MOVE: u32 = 0;
static ABORT: AtomicBool = AtomicBool::new(false);
thread_local! {
 static CLIPS:RefCell<[Vec<Step>;2]>=RefCell::new([Vec::new(),Vec::new()]);
 static DRAFT:RefCell<Vec<Step>>=RefCell::new(Vec::new());
 static EPOCH:RefCell<Option<Instant>>=RefCell::new(None);
}
fn clip(side: usize) -> bool {
    CLIPS.with(|c| !c.borrow()[side].is_empty())
}
fn elapsed() -> u32 {
    EPOCH.with(|e| e.borrow().map_or(0, |i| i.elapsed().as_millis() as u32))
}
fn path_for(side: usize) -> std::path::PathBuf {
    file().with_file_name(format!("L7Tray-side{}.macro", side + 1))
}
fn encode(data: &[Step]) -> Vec<u8> {
    let mut out = b"L7R1".to_vec();
    for s in data {
        for v in [s.ms, s.kind, s.x as u32, s.y as u32] {
            out.extend_from_slice(&v.to_le_bytes());
        }
    }
    out
}
fn decode(data: &[u8]) -> Option<Vec<Step>> {
    if !data.starts_with(b"L7R1") || data.len() % 16 != 4 || data.len() > MAX * 16 + 4 {
        return None;
    }
    let mut prev = 0;
    let mut steps = Vec::new();
    for b in data[4..].chunks_exact(16) {
        let at = |i: usize| u32::from_le_bytes(b[i..i + 4].try_into().unwrap());
        let s = Step {
            ms: at(0),
            kind: at(4),
            x: at(8) as i32,
            y: at(12) as i32,
        };
        if s.ms < prev
            || s.ms > LIMIT
            || s.kind > 11
            || (s.kind < 2 && (!(1..=254).contains(&s.x) || !(0..=1).contains(&s.y)))
        {
            return None;
        }
        prev = s.ms;
        steps.push(s);
    }
    Some(steps)
}
fn load_clips() {
    for side in 0..2 {
        let p = path_for(side);
        if std::fs::metadata(&p).is_ok_and(|m| m.len() <= MAX as u64 * 16 + 4) {
            if let Some(v) = std::fs::read(p).ok().and_then(|b| decode(&b)) {
                CLIPS.with(|c| c.borrow_mut()[side] = v)
            }
        }
    }
}
unsafe fn commit(side: usize, v: Vec<Step>) -> bool {
    let p = path_for(side);
    let tmp = p.with_extension("macro.tmp");
    let result = if v.is_empty() {
        std::fs::remove_file(&p).is_ok() || !p.exists()
    } else {
        std::fs::write(&tmp, encode(&v))
            .and_then(|_| std::fs::rename(&tmp, &p))
            .is_ok()
    };
    if result {
        CLIPS.with(|c| c.borrow_mut()[side] = v);
        sync_hook(MAIN);
    } else {
        let _ = std::fs::remove_file(tmp);
        warn(EDITOR, "录制保存失败，原有设置已保留。")
    }
    result
}
fn summary(v: &[Step]) -> String {
    let keys = v.iter().filter(|s| s.kind == 0).count();
    let clicks = v.iter().filter(|s| matches!(s.kind, 2 | 4 | 6)).count();
    let ms = v.last().map_or(0, |s| s.ms);
    format!(
        "{:.1} 秒   ·   {} 次按键   ·   {} 次点击",
        ms as f64 / 1000.,
        keys,
        clicks
    )
}
fn side_name(i: usize) -> &'static str {
    if i == 0 {
        "后侧键"
    } else {
        "前侧键"
    }
}
unsafe fn end_request(cancel: bool) {
    if MODE == 1 || MODE == 2 {
        MODE = 3;
        PostMessageW(MAIN, REC_MSG, if cancel { 2 } else { 1 }, 0);
    }
}
unsafe fn add_step(kind: u32, x: i32, y: i32) {
    if MODE != 2 {
        return;
    }
    let ms = elapsed();
    if ms > LIMIT {
        end_request(false);
        return;
    }
    let full = DRAFT.with(|d| {
        let mut d = d.borrow_mut();
        d.push(Step { kind, x, y, ms });
        d.len() >= MAX
    });
    if full {
        end_request(false)
    }
}
unsafe extern "system" fn key_event(code: i32, a: usize, b: isize) -> isize {
    if code == 0 && MODE == 2 {
        let k = &*(b as *const KBDLLHOOKSTRUCT);
        if k.flags & LLKHF_INJECTED == 0 && k.vkCode != 27 && k.vkCode != 119 {
            let up = matches!(a as u32, WM_KEYUP | WM_SYSKEYUP);
            if (1..=254).contains(&k.vkCode) {
                add_step(
                    up as u32,
                    k.vkCode as i32,
                    (k.flags & LLKHF_EXTENDED != 0) as i32,
                );
            }
        }
    }
    CallNextHookEx(null_mut(), code, a, b)
}
unsafe fn mouse_event(msg: u32, p: &MSLLHOOKSTRUCT) -> bool {
    if p.flags & 1 != 0 {
        return false;
    }
    if matches!(msg, WM_XBUTTONDOWN | WM_XBUTTONUP) {
        let side = (p.mouseData >> 16) as usize;
        if side == REC_SIDE + 1 && msg == WM_XBUTTONUP {
            if MODE == 1 {
                PostMessageW(MAIN, REC_MSG, 0, 0);
            } else if MODE == 2 {
                end_request(false)
            }
        }
        return true;
    }
    if MODE == 2 {
        let x = p.pt.x;
        let y = p.pt.y;
        if POINTER && (msg != WM_MOUSEMOVE || elapsed().saturating_sub(LAST_MOVE) >= 16) {
            LAST_MOVE = elapsed();
            add_step(10, x, y)
        }
        match msg {
            WM_LBUTTONDOWN => add_step(2, 0, 0),
            WM_LBUTTONUP => add_step(3, 0, 0),
            WM_RBUTTONDOWN => add_step(4, 0, 0),
            WM_RBUTTONUP => add_step(5, 0, 0),
            WM_MBUTTONDOWN => add_step(6, 0, 0),
            WM_MBUTTONUP => add_step(7, 0, 0),
            WM_MOUSEWHEEL | WM_MOUSEHWHEEL => add_step(
                if msg == WM_MOUSEWHEEL { 8 } else { 9 },
                (p.mouseData as i32) >> 16,
                0,
            ),
            _ => {}
        }
    }
    false
}
unsafe fn banner() {
    let seconds = elapsed() / 1000;
    let side = side_name(REC_SIDE);
    let s = if MODE == 1 {
        format!("准备录制   ·   按{side}或 F8 开始   /   Esc 取消")
    } else {
        format!(
            "●  录制中  {:02}:{:02}    按{side}或 F8 停止   /   Esc 取消",
            seconds / 60,
            seconds % 60
        )
    };
    SetWindowTextW(INDICATOR, w(&s).as_ptr());
}
unsafe fn arm(h: HWND) {
    if MODE != 0 || PLAY.load(Ordering::Relaxed) {
        note(h, "请先结束当前回放", true);
        return;
    }
    REC_SIDE = SIDE;
    let tip=format!("将录制到{}。切到目标窗口后，按该侧键或 F8 开始，再按一次结束。Esc 取消。\n\n最多录 60 秒，包含键盘按键、鼠标点击、滚轮、间隔{}。请勿输入密码或其他敏感内容。确认保存后才会写入本机。",side_name(SIDE),if POINTER{"和鼠标轨迹"}else{""});
    if MessageBoxW(
        h,
        w(&tip).as_ptr(),
        w("准备录制侧键宏").as_ptr(),
        MB_OKCANCEL | MB_ICONINFORMATION,
    ) != IDOK
    {
        return;
    }
    if RegisterHotKey(MAIN, 721, MOD_NOREPEAT, 119) == 0
        || RegisterHotKey(MAIN, 722, MOD_NOREPEAT, 27) == 0
    {
        UnregisterHotKey(MAIN, 721);
        warn(h, "F8 或 Esc 被占用，暂时无法开始录制。");
        return;
    }
    MODE = 1;
    sync_hook(MAIN);
    DRAFT.with(|d| d.borrow_mut().clear());
    let class = w("L7Recording");
    let inst = GetModuleHandleW(null());
    let mut wc: WNDCLASSW = zeroed();
    wc.lpfnWndProc = Some(indicator_proc);
    wc.hInstance = inst;
    wc.hIcon = app_icon(false);
    wc.lpszClassName = class.as_ptr();
    RegisterClassW(&wc);
    INDICATOR = CreateWindowExW(
        WS_EX_TOPMOST | WS_EX_NOACTIVATE | WS_EX_TOOLWINDOW,
        class.as_ptr(),
        null(),
        WS_POPUP,
        (GetSystemMetrics(SM_CXSCREEN) - sc(470)) / 2,
        sc(12),
        sc(470),
        sc(44),
        null_mut(),
        null_mut(),
        inst,
        null(),
    );
    if HOOK.is_null() || INDICATOR.is_null() {
        cleanup_recording();
        warn(h, "录制提示或鼠标监听不可用，未开始录制。");
        return;
    }
    EPOCH.with(|c| *c.borrow_mut() = Some(Instant::now()));
    banner();
    ShowWindow(INDICATOR, SW_SHOWNOACTIVATE);
    SetTimer(MAIN, 71, 250, None);
    ShowWindow(h, SW_HIDE);
}
unsafe extern "system" fn indicator_proc(h: HWND, m: u32, a: usize, b: isize) -> isize {
    match m {
        WM_CLOSE => {
            end_request(true);
            0
        }
        WM_PAINT => {
            let mut ps = zeroed();
            let dc = BeginPaint(h, &mut ps);
            SetBkMode(dc, TRANSPARENT as _);
            let mut buf = [0u16; 128];
            let n = GetWindowTextW(h, buf.as_mut_ptr(), 128);
            block(
                dc,
                0,
                0,
                470,
                44,
                0,
                if MODE == 1 { 0x124b43 } else { 0x9e2443 },
            );
            text(
                dc,
                &String::from_utf16_lossy(&buf[..n as usize]),
                0,
                0,
                470,
                44,
                15,
                WHITE,
                true,
                true,
            );
            EndPaint(h, &ps);
            0
        }
        _ => DefWindowProcW(h, m, a, b),
    }
}
unsafe fn cleanup_recording() {
    MODE = 0;
    KillTimer(MAIN, 71);
    UnregisterHotKey(MAIN, 721);
    UnregisterHotKey(MAIN, 722);
    if !KEYHOOK.is_null() {
        UnhookWindowsHookEx(KEYHOOK);
        KEYHOOK = null_mut()
    }
    if !INDICATOR.is_null() {
        DestroyWindow(INDICATOR);
        INDICATOR = null_mut()
    }
    sync_hook(MAIN);
}
unsafe fn recording_cmd(op: usize) {
    if op == 0 {
        if MODE != 1 {
            return;
        }
        KEYHOOK = SetWindowsHookExW(WH_KEYBOARD_LL, Some(key_event), GetModuleHandleW(null()), 0);
        if KEYHOOK.is_null() {
            end_request(true);
            return;
        }
        MODE = 2;
        LAST_MOVE = 0;
        EPOCH.with(|c| *c.borrow_mut() = Some(Instant::now()));
        banner();
        InvalidateRect(INDICATOR, null(), 0);
        UpdateWindow(INDICATOR);
        return;
    }
    if MODE == 0 {
        return;
    }
    cleanup_recording();
    let mut data = DRAFT.with(|v| std::mem::take(&mut *v.borrow_mut()));
    let h = EDITOR;
    if h.is_null() {
        return;
    }
    ShowWindow(h, SW_RESTORE);
    SetForegroundWindow(h);
    if op == 2 {
        note(h, "已取消，原有宏不变", false);
        return;
    }
    if data.is_empty() {
        note(h, "没有录到操作，原有宏不变", true);
        return;
    }
    let first = data[0].ms;
    for s in &mut data {
        s.ms -= first
    }
    let prompt = format!(
        "{}\n\n保存到{}？按一次回放一次，再按可中止。下一步可以命名并选择文件夹。原有宏文件和手动步骤均保留。",
        summary(&data),
        side_name(REC_SIDE)
    );
    if MessageBoxW(
        h,
        w(&prompt).as_ptr(),
        w("保存录制").as_ptr(),
        MB_YESNO | MB_ICONQUESTION,
    ) == IDYES
    {
        save_named(h, REC_SIDE, data);
    } else {
        note(h, "未保存，原有宏不变", false)
    }
}
fn event_input(s: Step, screen: (i32, i32, i32, i32)) -> INPUT {
    let mut i: INPUT = unsafe { zeroed() };
    if s.kind < 2 {
        i.r#type = INPUT_KEYBOARD;
        i.Anonymous.ki.wVk = s.x as u16;
        i.Anonymous.ki.dwFlags = if s.kind == 1 { KEYEVENTF_KEYUP } else { 0 }
            | if s.y == 1 { KEYEVENTF_EXTENDEDKEY } else { 0 };
    } else {
        i.r#type = INPUT_MOUSE;
        i.Anonymous.mi.dwFlags = match s.kind {
            2 => MOUSEEVENTF_LEFTDOWN,
            3 => MOUSEEVENTF_LEFTUP,
            4 => MOUSEEVENTF_RIGHTDOWN,
            5 => MOUSEEVENTF_RIGHTUP,
            6 => MOUSEEVENTF_MIDDLEDOWN,
            7 => MOUSEEVENTF_MIDDLEUP,
            8 | 9 => {
                i.Anonymous.mi.mouseData = s.x as u32;
                if s.kind == 8 {
                    MOUSEEVENTF_WHEEL
                } else {
                    MOUSEEVENTF_HWHEEL
                }
            }
            11 => {
                i.Anonymous.mi.dx = s.x;
                i.Anonymous.mi.dy = s.y;
                MOUSEEVENTF_MOVE
            }
            _ => {
                let norm = |x: i32, start: i32, span: i32| {
                    (((x as i64 - start as i64) * 65535) / (span - 1).max(1) as i64).clamp(0, 65535)
                        as i32
                };
                i.Anonymous.mi.dx = norm(s.x, screen.0, screen.2);
                i.Anonymous.mi.dy = norm(s.y, screen.1, screen.3);
                MOUSEEVENTF_MOVE | MOUSEEVENTF_ABSOLUTE | MOUSEEVENTF_VIRTUALDESK
            }
        };
    }
    i
}
fn track_held(held: &mut Vec<Step>, s: Step) {
    if s.kind >= 8 {
        return;
    }
    held.retain(|v| v.kind / 2 != s.kind / 2 || (s.kind < 2 && v.x != s.x));
    if s.kind % 2 == 0 {
        held.push(s)
    }
}
unsafe fn replay(steps: Vec<Step>) {
    let screen = (
        GetSystemMetrics(SM_XVIRTUALSCREEN),
        GetSystemMetrics(SM_YVIRTUALSCREEN),
        GetSystemMetrics(SM_CXVIRTUALSCREEN),
        GetSystemMetrics(SM_CYVIRTUALSCREEN),
    );
    run_steps(steps, |s| {
        SendInput(1, &event_input(s, screen), size_of::<INPUT>() as _) == 1
    });
    PLAY.store(false, Ordering::Relaxed);
}
unsafe fn run_steps(steps: Vec<Step>, mut emit: impl FnMut(Step) -> bool) {
    let start = Instant::now();
    let mut held = Vec::new();

    'run: for s in steps {
        loop {
            if ABORT.load(Ordering::Relaxed) {
                break 'run;
            }
            let wait = s.ms.saturating_sub(start.elapsed().as_millis() as u32);
            if wait == 0 {
                break;
            }
            Sleep(wait.min(10));
        }
        if !emit(s) {
            break;
        }
        track_held(&mut held, s);
    }
    for mut s in held.into_iter().rev() {
        s.kind += 1;
        emit(s);
    }
}
unsafe fn recorder_draw(dc: HDC) {
    for (id, x, s) in [(50, 304, "后侧键"), (51, 396, "前侧键")] {
        button(dc, id, s, x, 85, 85, 36, SIDE == id as usize - 50);
    }
    block(dc, 493, 85, 121, 36, 9, touch(54, 0x472332));
    block(dc, 506, 99, 9, 9, 5, 0xff6486);
    text(
        dc,
        if clip(SIDE) {
            "新增录制"
        } else {
            "录制操作"
        },
        517,
        85,
        92,
        36,
        14,
        0xff95ac,
        true,
        true,
    );
    block(dc, 624, 85, 132, 36, 9, touch(55, 0x1d2632));
    text(
        dc,
        if POINTER {
            "鼠标轨迹  开"
        } else {
            "鼠标轨迹  关"
        },
        624,
        85,
        132,
        36,
        13,
        if POINTER { MINT } else { SOFT },
        true,
        true,
    );
}
unsafe fn recorded_draw(dc: HDC) {
    block(dc, 304, 137, 452, 142, 12, 0x19242c);
    text(dc, &bound(SIDE), 322, 149, 290, 36, 19, WHITE, true, false);
    let s = CLIPS.with(|c| summary(&c.borrow()[SIDE]));
    text(dc, &s, 322, 184, 410, 28, 14, MINT, false, false);
    text(
        dc,
        &format!("按一次{}回放，再按一次停止。", side_name(SIDE)),
        322,
        222,
        412,
        36,
        14,
        SOFT,
        false,
        false,
    );
    text(
        dc,
        "在宏库中切换录制，解除绑定后恢复手动步骤。",
        305,
        298,
        450,
        38,
        14,
        SOFT,
        false,
        false,
    );
    button(dc, 56, "解除绑定，恢复手动设置", 304, 351, 452, 45, false);
}
#[test]
fn recording_codec() {
    let events = vec![
        Step {
            ms: 0,
            kind: 0,
            x: 65,
            y: 0,
        },
        Step {
            ms: 35,
            kind: 1,
            x: 65,
            y: 0,
        },
        Step {
            ms: 400,
            kind: 10,
            x: -876,
            y: 458,
        },
        Step {
            ms: 900,
            kind: 8,
            x: -120,
            y: 0,
        },
    ];
    assert_eq!(decode(&encode(&events)), Some(events.clone()));
    assert!(decode(&encode(&events)[..26]).is_none());
    let mut held = vec![];
    track_held(&mut held, events[0]);
    track_held(&mut held, events[0]);
    assert_eq!(held.len(), 1);
    track_held(&mut held, events[1]);
    assert!(held.is_empty());
    unsafe {
        let i = event_input(events[1], (0, 0, 100, 100));
        assert_eq!(i.Anonymous.ki.dwFlags, KEYEVENTF_KEYUP);
        let i = event_input(events[3], (0, 0, 100, 100));
        assert_eq!(i.Anonymous.mi.mouseData as i32, -120);
    }
}

#[test]
fn stop_releases_pressed_inputs() {
    let seq = vec![
        Step {
            ms: 0,
            kind: 0,
            x: 17,
            y: 0,
        },
        Step {
            ms: 2,
            kind: 2,
            x: 0,
            y: 0,
        },
        Step {
            ms: 1000,
            kind: 10,
            x: 123,
            y: 44,
        },
    ];
    let mut played = Vec::new();
    unsafe {
        run_steps(seq, |s| {
            played.push(s.kind);
            if s.kind == 2 {
                ABORT.store(true, Ordering::Relaxed)
            }
            true
        });
    }
    ABORT.store(false, Ordering::Relaxed);
    assert_eq!(played, vec![0, 2, 3, 1]);
}
#[test]
fn simulated_drag() {
    unsafe {
        MODE = 2;
        POINTER = true;
        let mut m: MSLLHOOKSTRUCT = zeroed();
        m.pt.x = 44;
        m.pt.y = 122;
        mouse_event(WM_LBUTTONDOWN, &m);
        m.pt.x = 77;
        mouse_event(WM_LBUTTONUP, &m);
        MODE = 0;
        let seq = DRAFT.with(|d| std::mem::take(&mut *d.borrow_mut()));
        assert_eq!(
            seq.iter().map(|s| s.kind).collect::<Vec<_>>(),
            vec![10, 2, 10, 3]
        );
        assert_eq!(seq[2].x, 77);
        assert_eq!(decode(&encode(&seq)), Some(seq));
    }
}
