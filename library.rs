// SPDX-License-Identifier: GPL-3.0-only
// Copyright (c) 2026 L7Tray contributors

use std::path::{Path, PathBuf};
use windows_sys::Win32::UI::Controls::Dialogs::*;
thread_local! {
 static LIB:RefCell<Vec<PathBuf>>=RefCell::new(Vec::new());
 static ASSIGNED:RefCell<[PathBuf;2]>=RefCell::new([PathBuf::new(),PathBuf::new()]);
}
static mut OFFSET: usize = 0;
fn index_file() -> PathBuf {
    file().with_file_name("L7Tray-library.txt")
}
fn remember() {
    let mut lines = ASSIGNED.with(|v| v.borrow().to_vec());
    LIB.with(|v| lines.extend_from_slice(&v.borrow()));
    let s = lines
        .iter()
        .map(|p| p.to_string_lossy())
        .collect::<Vec<_>>()
        .join("\n")
        + "\n";
    let dest = index_file();
    let tmp = dest.with_extension("txt.new");
    if std::fs::write(&tmp, s)
        .and_then(|_| std::fs::rename(tmp, dest))
        .is_err()
    {
        unsafe {
            warn(EDITOR, "无法保存宏库索引，录制文件仍保留在所选文件夹。")
        }
    }
}
fn library_load() {
    let s = std::fs::read_to_string(index_file()).unwrap_or_default();
    let mut lines = s.lines().map(PathBuf::from);
    for i in 0..2 {
        if let Some(p) = lines.next() {
            ASSIGNED.with(|a| a.borrow_mut()[i] = p)
        }
    }
    LIB.with(|l| *l.borrow_mut() = lines.filter(|p| p.is_absolute()).collect());
}
fn title_for(p: &Path) -> String {
    p.file_stem()
        .unwrap_or_default()
        .to_string_lossy()
        .into_owned()
}
fn bound(i: usize) -> String {
    ASSIGNED.with(|a| {
        let s = title_for(&a.borrow()[i]);
        if s.is_empty() {
            "已录制的宏".into()
        } else {
            s
        }
    })
}
fn entry(idx: usize) -> Option<PathBuf> {
    LIB.with(|v| v.borrow().get(idx).cloned())
}
fn add_to_library(p: &Path) {
    LIB.with(|l| {
        let mut v = l.borrow_mut();
        v.retain(|s| s != p);
        v.insert(0, p.to_owned());
    });
}
unsafe fn choose(h: HWND, save: bool, original: Option<&Path>) -> Option<PathBuf> {
    let mut buf = [0u16; 4096];
    let initial = original
        .map(Path::to_owned)
        .or_else(|| entry(0))
        .unwrap_or_default();
    let directory = w(&initial.parent().unwrap_or(Path::new("")).to_string_lossy());
    let default = w(if save { "l7macro" } else { "macro" });
    let filter = w(if save {
        "L7 鼠标宏 (*.l7macro)\0*.l7macro\0"
    } else {
        "支持的宏文件\0*.l7macro;*.macro;*.amc;*.xml;*.ahk;*.pmc;*.lua;*.txt;*.csv\0A4Tech / Bloody (*.amc)\0*.amc\0Razer Synapse (*.xml)\0*.xml\0简单动作序列\0*.ahk;*.pmc;*.lua;*.txt;*.csv\0L7 鼠标宏\0*.l7macro;*.macro\0"
    });
    let title = w(if !save {
        "导入宏 · L7 / AMC / 雷蛇 XML / 动作序列"
    } else if original.is_some() {
        "保存宏文件 · 选择文件夹和文件名"
    } else {
        "保存录制 · 选择文件夹并输入宏名"
    });
    if let Some(p) = original {
        let name = w(&title_for(p));
        if name.len() < buf.len() {
            buf[..name.len()].copy_from_slice(&name)
        }
    }
    let mut of: OPENFILENAMEW = zeroed();
    of.lStructSize = size_of_val(&of) as _;
    of.hwndOwner = h;
    of.lpstrTitle = title.as_ptr();
    of.lpstrFilter = filter.as_ptr();
    of.lpstrDefExt = default.as_ptr();
    of.lpstrFile = buf.as_mut_ptr();
    of.nMaxFile = buf.len() as _;
    of.lpstrInitialDir = directory.as_ptr();
    of.Flags = OFN_EXPLORER
        | OFN_NOCHANGEDIR
        | OFN_PATHMUSTEXIST
        | OFN_DONTADDTORECENT
        | if save {
            OFN_NOREADONLYRETURN
        } else {
            OFN_FILEMUSTEXIST
        };
    let ok = if save {
        GetSaveFileNameW(&mut of)
    } else {
        GetOpenFileNameW(&mut of)
    };
    if ok == 0 {
        return None;
    }
    let mut p = PathBuf::from(String::from_utf16_lossy(
        &buf[..buf.iter().position(|&v| v == 0)?],
    ));
    if save
        && !p
            .extension()
            .is_some_and(|e| e.eq_ignore_ascii_case("l7macro"))
    {
        p.as_mut_os_string().push(".l7macro")
    }
    Some(p)
}
fn read_macro(p: &Path) -> Option<Vec<Step>> {
    if std::fs::metadata(p).ok()?.len() > MAX as u64 * 16 + 4 {
        return None;
    }
    decode(&std::fs::read(p).ok()?).filter(|v| !v.is_empty())
}
fn new_macro(p: &Path, v: &[Step]) -> std::io::Result<()> {
    use std::io::Write;
    let mut f = std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(p)?;
    f.write_all(&encode(v))?;
    f.sync_all()
}
unsafe fn bind_file(side: usize, p: &Path, v: Vec<Step>) -> bool {
    if !commit(side, v) {
        return false;
    }
    ASSIGNED.with(|a| a.borrow_mut()[side] = p.to_owned());
    remember();
    true
}
unsafe fn save_named(h: HWND, side: usize, v: Vec<Step>) {
    loop {
        let Some(p) = choose(h, true, None) else {
            note(h, "已取消保存，原有宏不变", false);
            return;
        };
        if let Err(e) = new_macro(&p, &v) {
            warn(
                h,
                &format!("无法保存，请换一个名称或位置。已有文件不会被覆盖。\n{e}"),
            );
            continue;
        }
        add_to_library(&p);
        OFFSET = 0;
        if bind_file(side, &p, v) {
            note(h, "已保存到宏库，并绑定到所选侧键", false)
        } else {
            remember()
        }
        break;
    }
}
unsafe fn library_draw(dc: HDC) {
    for (id, x, s) in [(50, 304, "后侧键"), (51, 396, "前侧键")] {
        button(dc, id, s, x, 85, 85, 36, SIDE == id as usize - 50);
    }
    button(dc, 200, "导入文件", 538, 85, 103, 36, false);
    button(dc, 201, "新录制", 650, 85, 106, 36, false);
    let len = LIB.with(|l| l.borrow().len());
    if len == 0 {
        text(
            dc,
            "导入 AMC、雷蛇 XML 或 L7 宏",
            304,
            204,
            452,
            36,
            19,
            WHITE,
            true,
            true,
        );
        text(
            dc,
            "也可选择简单的 AHK、PMC、Lua、TXT 动作序列。",
            304,
            247,
            452,
            30,
            14,
            SOFT,
            false,
            true,
        );
    }
    for row in 0..4 {
        let Some(p) = entry(OFFSET + row) else { break };
        let y = 133 + row as i32 * 58;
        let on = ASSIGNED.with(|a| a.borrow()[SIDE] == p) && clip(SIDE);
        block(dc, 304, y, 452, 52, 9, if on { 0x14332f } else { 0x19212d });
        text(
            dc,
            &title_for(&p),
            315,
            y + 2,
            257,
            26,
            15,
            if on { MINT } else { WHITE },
            true,
            false,
        );
        text(
            dc,
            &p.parent().unwrap_or(Path::new("")).to_string_lossy(),
            315,
            y + 26,
            257,
            22,
            12,
            SOFT,
            false,
            false,
        );
        button(
            dc,
            210 + row as i32,
            if on { "已绑定" } else { "绑定" },
            581,
            y + 9,
            75,
            34,
            false,
        );
        button(dc, 220 + row as i32, "改名", 667, y + 9, 78, 34, false);
    }
    text(
        dc,
        &format!(
            "共 {} 个宏    ·    第 {} / {} 页",
            len,
            OFFSET / 4 + 1,
            len.max(1).div_ceil(4)
        ),
        304,
        375,
        235,
        32,
        13,
        SOFT,
        false,
        false,
    );
    button(dc, 202, "上一页", 579, 375, 84, 32, false);
    button(dc, 203, "下一页", 672, 375, 84, 32, false);
}
unsafe fn library_hit(x: i32, y: i32) -> i32 {
    let inside = |a, b, c, d| x >= a && x < a + c && y >= b && y < b + d;
    for (id, a, c) in [
        (50, 304, 85),
        (51, 396, 85),
        (200, 538, 103),
        (201, 650, 106),
    ] {
        if inside(a, 85, c, 36) {
            return id;
        }
    }
    for row in 0..4 {
        let top = 142 + row * 58;
        if inside(581, top, 75, 34) {
            return 210 + row;
        }
        if inside(667, top, 78, 34) {
            return 220 + row;
        }
    }
    if inside(579, 375, 84, 32) {
        202
    } else if inside(672, 375, 84, 32) {
        203
    } else {
        0
    }
}
unsafe fn library_command(h: HWND, id: i32) {
    note(h, "", false);
    match id {
        200 => {
            if let Some(p) = choose(h, false, None) {
                import_macro(h, p);
            }
        }
        201 => arm(h),
        202 => OFFSET = OFFSET.saturating_sub(4),
        203 => {
            if entry(OFFSET + 4).is_some() {
                OFFSET += 4
            }
        }
        210..=213 => {
            let Some(p) = entry(OFFSET + (id - 210) as usize) else {
                return;
            };
            let Some(v) = read_macro(&p) else {
                warn(h, "文件不可用，请从保存的位置重新导入。");
                return;
            };
            let msg = format!(
                "将「{}」绑定到{}？\n{}\n请只使用你信任的宏。",
                title_for(&p),
                side_name(SIDE),
                summary(&v)
            );
            if MessageBoxW(
                h,
                w(&msg).as_ptr(),
                w("绑定侧键").as_ptr(),
                MB_YESNO | MB_ICONQUESTION,
            ) == IDYES
                && bind_file(SIDE, &p, v)
            {
                note(h, "已绑定，按该侧键即可回放", false)
            }
        }
        220..=223 => {
            let idx = OFFSET + (id - 220) as usize;
            let Some(old) = entry(idx) else { return };
            if read_macro(&old).is_none() {
                warn(h, "原宏文件已移动或不可用。");
                return;
            }
            let Some(p) = choose(h, true, Some(&old)) else {
                return;
            };
            if p == old {
                return;
            }
            if p.parent() != old.parent() {
                warn(h, "改名时请保留原文件夹。");
                return;
            }
            if p.exists() || std::fs::rename(&old, &p).is_err() {
                warn(h, "无法改名，请检查名称是否重复或文件是否被占用。");
                return;
            }
            LIB.with(|l| l.borrow_mut()[idx] = p.clone());
            ASSIGNED.with(|a| {
                for n in a.borrow_mut().iter_mut() {
                    if *n == old {
                        *n = p.clone()
                    }
                }
            });
            remember();
            note(h, "宏及文件名已更新", false)
        }
        _ => {}
    }
}
#[test]
fn names_and_storage() {
    let data = [
        Step {
            ms: 0,
            kind: 2,
            x: 0,
            y: 0,
        },
        Step {
            ms: 10,
            kind: 3,
            x: 0,
            y: 0,
        },
    ];
    let base = std::env::temp_dir().join(format!("L7-{}-单元测试", std::process::id()));
    std::fs::create_dir(&base).unwrap();
    let a = base.join("测试 A.l7macro");
    let b = base.join("测试 B.l7macro");
    new_macro(&a, &data).unwrap();
    assert!(new_macro(&a, &data).is_err());
    std::fs::rename(&a, &b).unwrap();
    assert_eq!(read_macro(&b).unwrap(), data);
    assert_eq!(title_for(&b), "测试 B");
    std::fs::remove_file(b).unwrap();
    std::fs::remove_dir(base).unwrap();
}
