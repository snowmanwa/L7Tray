// SPDX-License-Identifier: GPL-3.0-only
// Copyright (c) 2026 L7Tray contributors

// Project icon over a radial grid.
fn hero_pixel(px: f32, py: f32) -> u32 {
    let u = px - 137.;
    let v = py - 158.;
    let r = u.hypot(v);
    let glow = (-r * r / 15000.).exp();
    let mut col = [16. + glow * 4., 20. + glow * 67., 28. + glow * 56.];
    if (r - 115.).abs() < 0.55 || (r - 94.).abs() < 0.45 || (r - 132.).abs() < 0.45 {
        col[1] += 14.;
        col[2] += 14.;
    }
    if ((u + 160.).rem_euclid(14.) - 7.).abs() < 0.75
        && ((v + 160.).rem_euclid(14.) - 7.).abs() < 0.75
    {
        col[1] += 28.;
        col[2] += 28.;
    }
    if (119.0..123.).contains(&r) && ((u.atan2(v) * 19.1).rem_euclid(1.) < 0.11) {
        col[1] += 45.;
        col[2] += 40.;
    }

    // 256 x 256 BGRA, bilinear sampling.
    let img = include_bytes!("L7Air.bgra");
    let sx = 127.5 + u * 1.04;
    let sy = 127.5 + v * 1.04;
    if (0.0..255.).contains(&sx) && (0.0..255.).contains(&sy) {
        let i = (sy as usize * 256 + sx as usize) * 4;
        let dx = sx.fract();
        let dy = sy.fract();
        let sample = |ch: usize| {
            let p = i + ch;
            let at = |j: usize| img[j] as f32 * (1. - dx) + img[j + 4] as f32 * dx;
            at(p) * (1. - dy) + at(p + 256 * 4) * dy
        };
        let a = sample(3) / 255.;
        for c in 0..3 {
            col[c] = col[c] * (1. - a) + sample(2 - c) * a;
        }
    }
    ((col[0] as u32) << 16) | ((col[1] as u32) << 8) | col[2] as u32
}
use std::time::Instant;
const W: i32 = 784;
const H: i32 = 510;
const MINT: u32 = 0x60f5ca;
const WHITE: u32 = 0xf0f5fa;
const SOFT: u32 = 0x9aa9bc;
const EDGE: u32 = 0x2a3340;
const PANEL: u32 = 0x10141c;
const FIELD: u32 = 0x0c1017;
static mut SCALE: f32 = 1.;
static mut PAGE: i32 = 0;
static mut SIDE: usize = 0;
static mut HOVER: i32 = 0;
static mut DOWN: i32 = 0;
static mut SWITCH: f32 = 0.;
static mut FEEDBACK: f32 = 0.;
static mut FADE: f32 = 1.;
static mut POS: f32 = 0.;
static mut TAB: f32 = 0.;
static mut STARTS: bool = false;
static mut FIELD_BRUSH: HBRUSH = null_mut();
static mut FONT: HFONT = null_mut();
thread_local! {
 static HERO:RefCell<Vec<u32>>=RefCell::new(Vec::new());
 static NOTE:RefCell<(String,bool)>=RefCell::new((String::new(),false));
 static CLOCK:RefCell<Option<Instant>>=RefCell::new(None);
}
fn sc(a: i32) -> i32 {
    unsafe { (a as f32 * SCALE).round() as i32 }
}
fn rgb(c: u32) -> u32 {
    (c & 255) << 16 | (c & 0xff00) | (c >> 16)
}
fn blend(a: u32, b: u32, k: f32) -> u32 {
    let mut c = 0;
    for i in [0, 8, 16] {
        let x = ((a >> i) & 255u32) as f32;
        let y = ((b >> i) & 255u32) as f32;
        c |= ((x + (y - x) * k) as u32) << i
    }
    c
}
unsafe fn font(px: i32, bold: bool) -> HFONT {
    CreateFontW(
        -sc(px),
        0,
        0,
        0,
        if bold { 650 } else { 400 },
        0,
        0,
        0,
        1,
        0,
        0,
        5,
        0,
        w("Microsoft YaHei UI").as_ptr(),
    )
}
unsafe fn text(
    dc: HDC,
    s: &str,
    x: i32,
    y: i32,
    width: i32,
    height: i32,
    px: i32,
    color: u32,
    bold: bool,
    center: bool,
) {
    let f = font(px, bold);
    let old = SelectObject(dc, f);
    SetTextColor(dc, rgb(color));
    DrawTextW(
        dc,
        w(s).as_ptr(),
        -1,
        &mut RECT {
            left: sc(x),
            top: sc(y),
            right: sc(x + width),
            bottom: sc(y + height),
        },
        DT_SINGLELINE
            | DT_END_ELLIPSIS
            | DT_NOPREFIX
            | DT_VCENTER
            | if center { DT_CENTER } else { 0 },
    );
    SelectObject(dc, old);
    DeleteObject(f);
}
unsafe fn block(dc: HDC, x: i32, y: i32, width: i32, height: i32, r: i32, c: u32) {
    let b = CreateSolidBrush(rgb(c));
    let old = SelectObject(dc, b);
    let pen = SelectObject(dc, GetStockObject(NULL_PEN));
    RoundRect(
        dc,
        sc(x),
        sc(y),
        sc(x + width) + 1,
        sc(y + height) + 1,
        sc(r * 2),
        sc(r * 2),
    );
    SelectObject(dc, pen);
    SelectObject(dc, old);
    DeleteObject(b);
}
unsafe fn touch(id: i32, c: u32) -> u32 {
    if DOWN == id {
        blend(c, 0xffffff, 0.20)
    } else if HOVER == id {
        blend(c, 0xffffff, 0.12 * FADE)
    } else {
        c
    }
}
unsafe fn button(dc: HDC, id: i32, s: &str, x: i32, y: i32, width: i32, height: i32, accent: bool) {
    let c = if accent { MINT } else { 0x232c39 };
    block(dc, x, y, width, height, 9, touch(id, c));
    text(
        dc,
        s,
        x,
        y,
        width,
        height,
        15,
        if accent { 0x062820 } else { WHITE },
        true,
        true,
    )
}
unsafe fn draw(dc: HDC, h: HWND) {
    let Some((slot, d)) = TARGET else { return };
    let n = stages(&d);
    let active = d[12] as usize;
    SetBkMode(dc, TRANSPARENT as _);
    block(dc, 0, 0, W, H, 0, 0x0c1017);
    block(dc, 0, 63, 274, 388, 0, PANEL);
    let width = sc(274);
    let height = sc(316);
    HERO.with(|a| {
        let mut a = a.borrow_mut();
        if a.is_empty() {
            a.reserve((width * height) as usize);
            for y in 0..height {
                for x in 0..width {
                    a.push(hero_pixel(x as f32 / SCALE, y as f32 / SCALE))
                }
            }
        }
        let mut info: BITMAPINFO = zeroed();
        info.bmiHeader.biSize = size_of::<BITMAPINFOHEADER>() as _;
        info.bmiHeader.biWidth = width;
        info.bmiHeader.biHeight = -height;
        info.bmiHeader.biPlanes = 1;
        info.bmiHeader.biBitCount = 32;
        SetDIBitsToDevice(
            dc,
            0,
            sc(63),
            width as _,
            height as _,
            0,
            0,
            0,
            height as _,
            a.as_ptr().cast(),
            &info,
            DIB_RGB_COLORS,
        );
    });
    for i in 0..3 {
        let x = 25 + i * 9;
        let mut pts = [
            POINT {
                x: sc(x + 7),
                y: sc(22),
            },
            POINT {
                x: sc(x + 13),
                y: sc(22),
            },
            POINT {
                x: sc(x + 6),
                y: sc(41),
            },
            POINT {
                x: sc(x),
                y: sc(41),
            },
        ];
        let b = CreateSolidBrush(rgb(MINT));
        let old = SelectObject(dc, b);
        let p = SelectObject(dc, GetStockObject(NULL_PEN));
        Polygon(dc, pts.as_mut_ptr(), 4);
        SelectObject(dc, old);
        SelectObject(dc, p);
        DeleteObject(b);
    }
    text(dc, "L7 AIR", 68, 10, 97, 42, 23, WHITE, true, false);
    text(dc, "机械师", 161, 14, 90, 36, 14, SOFT, false, false);
    for (i, s) in ["DPI 设置", "侧键宏", "宏库"].iter().enumerate() {
        let x = 282 + i as i32 * 97;
        text(
            dc,
            s,
            x,
            0,
            100,
            62,
            16,
            if PAGE == i as i32 {
                MINT
            } else {
                touch(60 + i as i32, SOFT)
            },
            true,
            true,
        );
    }
    block(dc, 0, 62, W, 1, 0, EDGE);
    block(dc, 274, 63, 1, 387, 0, EDGE);
    block(dc, 301 + (TAB * 97.) as i32, 60, 62, 3, 2, MINT);
    let level = LEVEL;
    let bat = if level < 0 {
        "--".into()
    } else {
        format!("{}%", level & 127)
    };
    let bc = if level >= 0 && level < 15 {
        0xff9678
    } else {
        MINT
    };
    block(dc, 590, 25, 24, 13, 3, bc);
    block(dc, 592, 27, 20, 9, 2, FIELD);
    block(dc, 615, 29, 2, 5, 1, bc);
    if level >= 0 {
        block(dc, 593, 28, ((level & 127) * 18 / 100).max(1), 7, 1, bc);
    }
    text(dc, &bat, 624, 14, 54, 34, 14, WHITE, true, false);
    block(dc, 678, 20, 1, 23, 0, EDGE);
    for (id, x, s) in [(3, 692, "−"), (2, 735, "×")] {
        block(dc, x, 13, 36, 36, 8, touch(id, FIELD));
        text(dc, s, x, 11, 36, 36, 21, SOFT, false, true);
    }
    text(
        dc,
        &if n[active] == 0 {
            "— DPI".to_string()
        } else {
            format!("{} DPI", n[active])
        },
        0,
        365,
        274,
        46,
        30,
        WHITE,
        true,
        true,
    );
    text(
        dc,
        &if n[active] == 0 {
            "请唤醒鼠标后刷新".to_string()
        } else {
            format!("正在使用   /   第 {} 档", active + 1)
        },
        0,
        410,
        274,
        25,
        14,
        MINT,
        false,
        true,
    );
    block(dc, 0, 450, W, 1, 0, EDGE);
    let status = if level < 0 {
        "暂无电量读数"
    } else if level >= 128 {
        "正在充电"
    } else {
        "2.4 GHz  无线连接"
    };
    block(dc, 26, 477, 8, 8, 4, if level >= 0 { MINT } else { SOFT });
    text(dc, status, 45, 461, 188, 38, 13, SOFT, false, false);
    text(
        dc,
        "刷新",
        213,
        461,
        55,
        38,
        13,
        touch(80, SOFT),
        false,
        true,
    );
    text(dc, "登录时启动", 610, 461, 98, 38, 14, SOFT, false, true);
    block(
        dc,
        716,
        470,
        40,
        22,
        11,
        touch(81, if STARTS { MINT } else { EDGE }),
    );
    block(
        dc,
        719 + (SWITCH * 18.).round() as i32,
        473,
        16,
        16,
        8,
        if STARTS { 0x10372e } else { WHITE },
    );
    if PAGE == 0 {
        text(dc, "灵敏度档位", 304, 70, 245, 43, 21, WHITE, true, false);
        text(
            dc,
            "选择档位后编辑或启用",
            565,
            72,
            190,
            40,
            13,
            SOFT,
            false,
            true,
        );
        for i in 0..5 {
            let x = 304 + i as i32 * 92;
            let sel = i == slot;
            let hue = if sel { MINT } else { SOFT };
            block(dc, x, 118, 84, 70, 11, if sel { MINT } else { EDGE });
            block(
                dc,
                x + 1,
                119,
                82,
                68,
                10,
                touch(20 + i as i32, if sel { 0x14332f } else { 0x161d27 }),
            );
            text(
                dc,
                &format!("0{}", i + 1),
                x + 11,
                121,
                40,
                23,
                13,
                hue,
                true,
                false,
            );
            if active == i {
                block(dc, x + 63, 132, 7, 7, 4, MINT);
            }
            text(
                dc,
                &n[i].to_string(),
                x,
                143,
                72,
                40,
                20,
                if sel { MINT } else { WHITE },
                true,
                true,
            );
        }
        block(dc, 305 + (POS * 92.) as i32, 194, 82, 3, 2, MINT);
        text(
            dc,
            &format!("第 {} 档  /  DPI", slot + 1),
            305,
            202,
            185,
            28,
            15,
            WHITE,
            true,
            false,
        );
        text(
            dc,
            "100 – 26000    ·    步长 50",
            559,
            202,
            200,
            28,
            13,
            SOFT,
            false,
            true,
        );
        block(
            dc,
            304,
            235,
            452,
            62,
            11,
            if GetFocus() == GetDlgItem(h, 10) {
                0x479681
            } else {
                EDGE
            },
        );
        block(dc, 305, 236, 450, 60, 10, FIELD);
        for (i, x, s) in [(31, 314, "−"), (32, 704, "+")] {
            block(dc, x, 245, 42, 42, 8, touch(i, 0x202a36));
            text(dc, s, x, 242, 42, 45, 23, WHITE, false, true)
        }
        button(
            dc,
            4,
            if active == slot {
                "当前使用中"
            } else {
                "启用该档位"
            },
            304,
            310,
            184,
            46,
            false,
        );
        button(dc, 1, "保存到鼠标", 500, 310, 256, 46, true);
        text(dc, "回报率", 304, 373, 78, 38, 15, WHITE, true, false);
        if stages(&d)[0] > 0 && (d[RATE_OFFSET] as usize) < RATES.len() {
            for (i, hz) in RATES.iter().enumerate() {
                button(
                    dc,
                    40 + i as i32,
                    &format!("{hz} Hz"),
                    RATE_X + i as i32 * 96,
                    RATE_Y,
                    88,
                    38,
                    d[RATE_OFFSET] as usize == i,
                );
            }
        } else {
            text(
                dc,
                "暂不可用，请刷新设备",
                RATE_X,
                RATE_Y,
                370,
                38,
                14,
                SOFT,
                false,
                true,
            );
        }
    } else {
        if PAGE == 2 {
            library_draw(dc)
        } else {
            macro_draw(dc);
        }
    }
    NOTE.with(|r| {
        let r = r.borrow();
        text(
            dc,
            &r.0,
            304,
            415 + ((1. - FEEDBACK) * 7.) as i32,
            452,
            32,
            13,
            if r.1 { 0xff987b } else { MINT },
            false,
            false,
        );
    });
}

static mut GROUP: usize = 0;
const GROUPS: [(&str, usize, usize); 4] = [
    ("常用", 0, 18),
    ("A – M", 18, 31),
    ("N – Z", 31, 44),
    ("数字", 44, 54),
];
unsafe fn macro_draw(dc: HDC) {
    let all = actions();
    let seq = MAC.with(|m| m.borrow()[SIDE].clone());

    recorder_draw(dc);
    if clip(SIDE) {
        recorded_draw(dc);
        return;
    }
    button(dc, 52, "撤回", 616, 146, 61, 36, false);
    button(dc, 53, "清空", 683, 146, 68, 36, false);
    let line = if seq.is_empty() {
        "默认功能   ·   点下方动作手动编辑".into()
    } else {
        seq.iter()
            .enumerate()
            .map(|(i, &v)| format!("{} {}", i + 1, all[v].0))
            .collect::<Vec<_>>()
            .join("   ›   ")
    };
    block(dc, 304, 133, 303, 64, 9, 0x19242c);
    text(dc, &line, 315, 135, 280, 32, 14, WHITE, false, false);
    text(
        dc,
        &format!("{} / 16 步    ·    自动保存", seq.len()),
        315,
        164,
        429,
        28,
        12,
        MINT,
        false,
        false,
    );
    for (i, (name, _, _)) in GROUPS.iter().enumerate() {
        text(
            dc,
            name,
            304 + i as i32 * 114,
            203,
            104,
            34,
            14,
            if GROUP == i {
                MINT
            } else {
                touch(90 + i as i32, SOFT)
            },
            true,
            true,
        );
    }
    let (_, lo, hi) = GROUPS[GROUP];
    for i in lo..hi {
        let j = (i - lo) as i32;
        let x = 304 + (j % 4) * 114;
        let y = 243 + (j / 4) * 34;
        block(dc, x, y, 108, 29, 6, touch(100 + i as i32, 0x1b2430));
        text(dc, &all[i].0, x, y, 108, 29, 13, WHITE, false, true);
    }
}
const RATE_X: i32 = 380;
const RATE_Y: i32 = 373;
unsafe fn hit(x: i32, y: i32) -> i32 {
    let inside = |a, b, c, d| x >= a && x < a + c && y >= b && y < b + d;
    if y < 63 {
        for (id, a, b) in [
            (60, 282, 97),
            (61, 379, 97),
            (62, 476, 97),
            (80, 581, 93),
            (3, 692, 36),
            (2, 735, 36),
        ] {
            if inside(a, 9, b, 45) {
                return id;
            }
        }
        return 0;
    }
    if PAGE == 2 && y < 450 {
        return library_hit(x, y);
    }
    if inside(602, 456, 160, 49) {
        return 81;
    }
    if inside(207, 457, 60, 47) {
        return 80;
    }
    if PAGE == 0 {
        for i in 0..5 {
            if inside(304 + i * 92, 118, 84, 70) {
                return 20 + i;
            }
        }
        if let Some((_, d)) = TARGET {
            if stages(&d)[0] > 0 && (d[RATE_OFFSET] as usize) < RATES.len() {
                for i in 0..4 {
                    if inside(RATE_X + i * 96, RATE_Y, 88, 38) {
                        return 40 + i;
                    }
                }
            }
        }
        for (id, a, b, c, d) in [
            (31, 314, 245, 42, 42),
            (32, 704, 245, 42, 42),
            (4, 304, 310, 184, 46),
            (1, 500, 310, 256, 46),
        ] {
            if inside(a, b, c, d) {
                return id;
            }
        }
    } else {
        for (id, a, c) in [(50, 304, 85), (51, 396, 85), (54, 493, 121), (55, 624, 132)] {
            if inside(a, 85, c, 36) {
                return id;
            }
        }
        if clip(SIDE) {
            return if inside(304, 351, 452, 45) { 56 } else { 0 };
        }
        if inside(616, 146, 61, 36) {
            return 52;
        }
        if inside(683, 146, 68, 36) {
            return 53;
        }
        for i in 0..4 {
            if inside(304 + i * 114, 203, 104, 34) {
                return 90 + i;
            }
        }
        let (_, lo, hi) = GROUPS[GROUP];
        for i in lo..hi {
            let j = (i - lo) as i32;
            if inside(304 + j % 4 * 114, 243 + j / 4 * 34, 108, 29) {
                return 100 + i as i32;
            }
        }
    }
    0
}
unsafe fn animate(h: HWND) {
    CLOCK.with(|c| *c.borrow_mut() = Some(Instant::now()));
    FADE = 0.;
    SetTimer(h, 8, 16, None);
    InvalidateRect(h, null(), 0);
}
unsafe fn note(h: HWND, s: &str, err: bool) {
    FEEDBACK = 0.;
    NOTE.with(|r| *r.borrow_mut() = (s.into(), err));
    animate(h);
}
unsafe fn put(h: HWND, id: i32, s: &str) {
    SetDlgItemTextW(h, id, w(s).as_ptr());
}
unsafe fn select_slot(h: HWND, slot: usize, d: [u8; 72]) {
    TARGET = Some((slot, d));
    put(h, 10, &stages(&d)[slot].to_string());
    let e = GetDlgItem(h, 10);
    SetFocus(e);
    SendMessageW(e, 0xb1, 0, -1);
    note(h, "", false);
}
unsafe fn command(h: HWND, id: i32) {
    let Some((slot, d)) = TARGET else { return };
    let e = GetDlgItem(h, 10);
    match id {
        2 => {
            DestroyWindow(h);
            return;
        }
        3 => {
            ShowWindow(h, SW_MINIMIZE);
        }
        200..=223 => library_command(h, id),
        60 | 61 | 62 => {
            if id == 60 && stages(&d)[0] == 0 {
                if let Some(new) = config() {
                    select_slot(h, new[12] as usize, new)
                } else {
                    note(h, "设备没有响应，请唤醒鼠标后重试", true);
                    return;
                }
            }
            PAGE = id - 60;
            ShowWindow(e, if PAGE == 0 { SW_SHOW } else { SW_HIDE });
            if PAGE == 0 {
                SetFocus(e);
            } else {
                SetFocus(h);
            }
            note(h, "", false);
        }
        80 => {
            refresh(MAIN);
            if let Some(new) = config() {
                select_slot(h, new[12] as usize, new);
                note(h, "已刷新设备状态", false)
            } else {
                note(h, "未读取到鼠标配置，请唤醒鼠标后重试", true)
            }
        }
        81 => {
            if startup(Some(!STARTS)) {
                STARTS = !STARTS
            } else {
                note(h, "无法更改启动项", true)
            }
        }
        40..=43 if PAGE == 0 => {
            let i = (id - 40) as usize;
            match set_rate(d, i) {
                Ok(new) => {
                    TARGET = Some((slot, new));
                    note(h, &format!("回报率已核对  ·  {} Hz", RATES[i]), false)
                }
                Err(msg) => note(h, msg, true),
            }
        }
        20..=24 => select_slot(h, (id - 20) as usize, d),
        31 | 32 => {
            let value = GetDlgItemInt(h, 10, null_mut(), 0) as i32;
            let n = if id == 31 {
                ((value - 1) / 50) * 50
            } else {
                (value / 50 + 1) * 50
            };
            put(h, 10, &n.clamp(100, 26000).to_string());
            SetFocus(e);
            note(h, "", false);
        }
        1 | 4 if PAGE == 0 => {
            let n = GetDlgItemInt(h, 10, null_mut(), 0);
            if id == 4 && slot == d[12] as usize {
                return;
            }
            if id == 1 && (!(100..=26000).contains(&n) || n % 50 != 0) {
                note(h, "请输入 100 至 26000 之间的 50 的倍数", true);
                return;
            }
            if id == 4 && n != stages(&d)[slot] as u32 {
                note(h, "请先保存修改，再启用该档位", true);
                return;
            }
            let mut new = d;
            if id == 4 {
                new[12] = slot as u8
            } else {
                let j = 16 + slot * 9;
                new[j..j + 2].copy_from_slice(&((n / 50) as u16).to_le_bytes());
            }
            if save(slot, d, if id == 1 { Some(n as u16) } else { None }) {
                select_slot(h, slot, new);
                note(
                    h,
                    if id == 4 {
                        "已切换到所选档位"
                    } else {
                        "已保存并核对鼠标配置"
                    },
                    false,
                )
            } else {
                note(h, "无法确认写入，请刷新后检查档位", true)
            }
        }
        54 => {
            arm(h);
            return;
        }
        55 => {
            POINTER = !POINTER;
            note(
                h,
                if POINTER {
                    "下次录制包含屏幕坐标，请保持窗口位置一致"
                } else {
                    "下次录制不含轨迹，点击将在当前光标位置执行"
                },
                false,
            )
        }
        56 => {
            if MessageBoxW(
                h,
                w("解除侧键绑定并恢复手动设置？宏库文件会保留。").as_ptr(),
                w("解除绑定").as_ptr(),
                MB_YESNO | MB_ICONQUESTION | MB_DEFBUTTON2,
            ) == IDYES
            {
                if commit(SIDE, Vec::new()) {
                    ASSIGNED.with(|a| a.borrow_mut()[SIDE] = PathBuf::new());
                    remember();
                    note(h, "已恢复手动设置", false)
                }
            }
        }
        50 | 51 => {
            SIDE = (id - 50) as usize;
            note(h, "", false)
        }
        90..=93 => {
            GROUP = (id - 90) as usize;
            note(h, "", false)
        }
        52 | 53 | 100..=153 => {
            let op = match id {
                52 => 91,
                53 => 90,
                _ => id - 100,
            };
            edit(MAIN, 200 + SIDE as i32 * 100 + op);
            note(h, "", false)
        }
        _ => {}
    }
    animate(h)
}
unsafe fn editor(slot: usize, d: [u8; 72]) {
    if !EDITOR.is_null() {
        ShowWindow(EDITOR, SW_RESTORE);
        SetForegroundWindow(EDITOR);
        select_slot(EDITOR, slot, d);
        command(EDITOR, if stages(&d)[0] == 0 { 62 } else { 60 });
        return;
    }
    let instance = GetModuleHandleW(null());
    let class = w("L7Studio");
    let mut wc: WNDCLASSW = zeroed();
    wc.lpfnWndProc = Some(dlg);
    wc.hInstance = instance;
    wc.hIcon = app_icon(false);
    wc.lpszClassName = class.as_ptr();
    RegisterClassW(&wc);
    let sw = GetSystemMetrics(SM_CXSCREEN);
    let sh = GetSystemMetrics(SM_CYSCREEN);
    let dc = GetDC(null_mut());
    SCALE = (GetDeviceCaps(dc, LOGPIXELSX as i32) as f32 / 96.)
        .min((sw - 20) as f32 / W as f32)
        .min((sh - 70) as f32 / H as f32)
        .max(0.75);
    ReleaseDC(null_mut(), dc);
    let h = CreateWindowExW(
        WS_EX_APPWINDOW,
        class.as_ptr(),
        w("L7 Air  ·  机械师鼠标控制台").as_ptr(),
        WS_POPUP | WS_SYSMENU | WS_MINIMIZEBOX | WS_CLIPCHILDREN,
        (sw - sc(W)) / 2,
        (sh - sc(H)) / 2,
        sc(W),
        sc(H),
        null_mut(),
        null_mut(),
        instance,
        null(),
    );
    if h.is_null() {
        return;
    }
    set_app_icons(h);
    EDITOR = h;
    STARTS = startup(None);
    SWITCH = STARTS as u8 as f32;
    PAGE = 0;
    TAB = 0.;
    POS = slot as f32;
    HOVER = 0;
    DOWN = 0;
    FIELD_BRUSH = CreateSolidBrush(rgb(FIELD));
    FONT = font(28, true);
    let e = CreateWindowExW(
        0,
        w("EDIT").as_ptr(),
        null(),
        WS_CHILD | WS_VISIBLE | WS_TABSTOP | ES_NUMBER as u32 | ES_CENTER as u32,
        sc(388),
        sc(247),
        sc(284),
        sc(40),
        h,
        10 as _,
        instance,
        null(),
    );
    SendMessageW(e, WM_SETFONT, FONT as usize, 1);
    SendMessageW(e, 0xc5, 5, 0);
    select_slot(h, slot, d);
    if stages(&d)[0] == 0 {
        command(h, 62);
    }
    ShowWindow(h, SW_SHOWNORMAL);
    SetForegroundWindow(h);
    UpdateWindow(h);
}

unsafe extern "system" fn dlg(h: HWND, m: u32, a: usize, b: isize) -> isize {
    let x = ((b as i16) as f32 / SCALE) as i32;
    let y = (((b >> 16) as i16) as f32 / SCALE) as i32;
    match m {
        WM_ERASEBKGND => 1,
        WM_PAINT => {
            let mut ps: PAINTSTRUCT = zeroed();
            let dc = BeginPaint(h, &mut ps);
            let buf = CreateCompatibleDC(dc);
            let bmp = CreateCompatibleBitmap(dc, sc(W), sc(H));
            let old = SelectObject(buf, bmp);
            draw(buf, h);
            BitBlt(dc, 0, 0, sc(W), sc(H), buf, 0, 0, SRCCOPY);
            SelectObject(buf, old);
            DeleteObject(bmp);
            DeleteDC(buf);
            EndPaint(h, &ps);
            0
        }
        WM_CTLCOLOREDIT => {
            SetTextColor(a as _, rgb(WHITE));
            SetBkColor(a as _, rgb(FIELD));
            FIELD_BRUSH as isize
        }
        WM_TIMER if a == 8 => {
            let t = CLOCK
                .with(|c| c.borrow().map_or(1., |v| v.elapsed().as_secs_f32() / 0.19))
                .min(1.);
            FADE = 1. - (1. - t).powi(3);
            let goal = TARGET.map_or(0., |v| v.0 as f32);
            POS += (goal - POS) * FADE;
            TAB += (PAGE as f32 - TAB) * FADE;
            SWITCH += (STARTS as u8 as f32 - SWITCH) * FADE;
            FEEDBACK += (1. - FEEDBACK) * FADE;
            if t >= 1. {
                KillTimer(h, 8);
            }
            InvalidateRect(h, null(), 0);
            0
        }
        WM_MOUSEMOVE => {
            let k = hit(x, y);
            SetCursor(LoadCursorW(
                null_mut(),
                if k > 0 { IDC_HAND } else { IDC_ARROW },
            ));
            if HOVER != k {
                HOVER = k;
                animate(h);
                let mut tm: TRACKMOUSEEVENT = zeroed();
                tm.cbSize = size_of_val(&tm) as _;
                tm.dwFlags = TME_LEAVE;
                tm.hwndTrack = h;
                TrackMouseEvent(&mut tm);
            }
            0
        }
        0x2a3 => {
            HOVER = 0;
            animate(h);
            0
        }
        WM_LBUTTONDOWN => {
            DOWN = hit(x, y);
            if DOWN == 0 && y < 62 {
                SendMessageW(h, WM_NCLBUTTONDOWN, HTCAPTION as _, 0);
            } else if DOWN > 0 {
                SetCapture(h);
                InvalidateRect(h, null(), 0);
            }
            0
        }
        WM_LBUTTONUP => {
            let id = DOWN;
            DOWN = 0;
            ReleaseCapture();
            if id != 0 && id == hit(x, y) {
                command(h, id)
            } else {
                InvalidateRect(h, null(), 0);
            }
            0
        }
        WM_COMMAND if a & 65535 == 10 => {
            if a >> 16 == EN_CHANGE as usize {
                NOTE.with(|r| r.borrow_mut().0.clear());
            }
            InvalidateRect(h, null(), 0);
            0
        }
        WM_COMMAND => {
            command(h, a as i32);
            0
        }
        WM_DESTROY => {
            KillTimer(h, 8);
            EDITOR = null_mut();
            TARGET = None;
            HERO.with(|a| *a.borrow_mut() = Vec::new());
            DeleteObject(FONT);
            DeleteObject(FIELD_BRUSH);
            0
        }
        _ => DefWindowProcW(h, m, a, b),
    }
}
