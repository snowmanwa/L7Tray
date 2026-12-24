// SPDX-License-Identifier: GPL-3.0-only
// Copyright (c) 2026 L7Tray contributors

// Decode data only. No shell, script engine, external entities or program launches.
type Parsed<T> = Result<T, String>;
#[derive(Default)]
struct Sequence {
    time: u32,
    steps: Vec<Step>,
}
impl Sequence {
    fn wait(&mut self, n: u32) -> Parsed<()> {
        self.time = self.time.saturating_add(n);
        if self.time > LIMIT {
            return Err("总时长超过 60 秒".into());
        }
        Ok(())
    }
    fn push(&mut self, kind: u32, x: i32, y: i32) -> Parsed<()> {
        if self.steps.len() >= MAX {
            return Err("超过 6000 个动作".into());
        }
        self.steps.push(Step {
            ms: self.time,
            kind,
            x,
            y,
        });
        Ok(())
    }
    fn key(&mut self, v: i32, up: bool) -> Parsed<()> {
        if !(1..=254).contains(&v) {
            return Err("不能识别该按键".into());
        }
        self.push(
            up as u32,
            v,
            matches!(v, 33..=40 | 45 | 46 | 91 | 92 | 111 | 144 | 163 | 165) as i32,
        )
    }
    fn tap(&mut self, v: i32) -> Parsed<()> {
        self.key(v, false)?;
        self.wait(30)?;
        self.key(v, true)
    }
    fn click(&mut self, btn: u32, mode: &str) -> Parsed<()> {
        match mode {
            "down" | "d" => self.push(btn, 0, 0),
            "up" | "u" => self.push(btn + 1, 0, 0),
            "" | "click" => {
                self.push(btn, 0, 0)?;
                self.wait(30)?;
                self.push(btn + 1, 0, 0)
            }
            _ => Err("未知鼠标动作".into()),
        }
    }
    fn finish(self) -> Parsed<Vec<Step>> {
        if self.steps.is_empty() {
            return Err("没有识别出按键或鼠标动作".into());
        }
        let mut held = vec![];
        for &s in &self.steps {
            track_held(&mut held, s)
        }
        if !held.is_empty() {
            return Err("存在未松开的按键或鼠标键，请补齐释放动作".into());
        }
        Ok(self.steps)
    }
}
fn number(t: &str) -> Parsed<i32> {
    t.trim().parse::<i32>().map_err(|_| "参数应为整数".into())
}
fn positive(t: &str) -> Parsed<u32> {
    t.trim()
        .parse::<u32>()
        .map_err(|_| "时间或次数应为非负整数".into())
}
fn button_id(t: &str) -> Parsed<u32> {
    match t {
        "left" | "l" | "lbutton" | "1" => Ok(2),
        "right" | "r" | "rbutton" | "3" => Ok(4),
        "middle" | "m" | "mbutton" | "2" => Ok(6),
        _ => Err("仅支持左键、中键和右键".into()),
    }
}
fn vk(t: &str) -> Parsed<i32> {
    if t.len() == 1 && t.as_bytes()[0].is_ascii_alphanumeric() {
        return Ok(t.as_bytes()[0].to_ascii_uppercase() as i32);
    }
    if let Some(k) = t
        .strip_prefix('f')
        .and_then(|v| v.parse::<i32>().ok())
        .filter(|n| (1..=24).contains(n))
    {
        return Ok(111 + k);
    }
    Ok(match t {
        "ctrl" | "control" | "lctrl" => 162,
        "rctrl" => 163,
        "shift" | "lshift" => 160,
        "rshift" => 161,
        "alt" | "lalt" => 164,
        "ralt" => 165,
        "enter" | "return" => 13,
        "backspace" | "bs" => 8,
        "space" => 32,
        "tab" => 9,
        "esc" | "escape" => 27,
        "up" => 38,
        "down" => 40,
        "left" => 37,
        "right" => 39,
        "home" => 36,
        "end" => 35,
        "insert" | "ins" => 45,
        "delete" | "del" => 46,
        "pgup" => 33,
        "pgdn" => 34,
        "capslock" => 20,
        "win" | "lwin" => 91,
        "rwin" => 92,
        _ => {
            return Err(format!(
                "不支持键名 {}",
                t.chars().take(24).collect::<String>()
            ))
        }
    })
}
fn hid_key(n: i32) -> Parsed<i32> {
    Ok(match n {
        4..=29 => 65 + n - 4,
        30..=38 => 49 + n - 30,
        39 => 48,
        40 => 13,
        41 => 27,
        42 => 8,
        43 => 9,
        44 => 32,
        45..=56 => [189, 187, 219, 221, 220, 220, 186, 222, 192, 188, 190, 191][(n - 45) as usize],
        57 => 20,
        58..=69 => 112 + n - 58,
        70..=83 => [44, 145, 19, 45, 36, 33, 46, 35, 34, 39, 37, 40, 38, 144][(n - 70) as usize],
        84 => 111,
        85 => 106,
        86 => 109,
        87 => 107,
        88 => 13,
        89..=97 => 97 + n - 89,
        98 => 96,
        99 => 110,
        224..=231 | 264..=271 => [162, 160, 164, 91, 163, 161, 165, 92][(n % 8) as usize],
        _ => return Err(format!("未支持的 AMC 键码 {n}")),
    })
}
fn delay_ms(n: &str, unit: &str) -> Parsed<u32> {
    let a = positive(n)?;
    match unit {
        "ms" | "" | "毫秒" => Ok(a),
        "s" | "sec" | "秒" => Ok(a.saturating_mul(1000)),
        _ => Err("无法识别延时单位".into()),
    }
}
fn basic(s: &mut Sequence, parts: &[&str], amc: bool) -> Parsed<()> {
    let (op, args) = parts.split_first().ok_or("缺少命令")?;
    match *op {
        "delay" | "sleep" | "wait" if (1..=2).contains(&args.len()) => {
            s.wait(delay_ms(args[0], args.get(1).copied().unwrap_or(""))?)
        }
        "mover" | "moverelative" | "movemouserelative" | "move" | "moveto" | "mousemove"
            if args.len() == 2 =>
        {
            s.push(
                if matches!(*op, "mover" | "moverelative" | "movemouserelative") {
                    11
                } else {
                    10
                },
                number(args[0])?,
                number(args[1])?,
            )
        }
        "keydown" | "keyup" | "presskey" | "releasekey" | "key" | "pressandreleasekey"
            if args.len() == 1 || args.len() == 2 && args[1] == "1" =>
        {
            let v = if amc {
                hid_key(number(args[0])?)?
            } else {
                vk(args[0])?
            };
            if *op == "key" || *op == "pressandreleasekey" {
                s.tap(v)
            } else {
                s.key(v, matches!(*op, "keyup" | "releasekey"))
            }
        }
        "leftdown" | "leftup" | "rightdown" | "rightup" | "middledown" | "middleup"
            if args.is_empty() || args == ["1"] =>
        {
            let k = if op.starts_with("left") {
                2
            } else if op.starts_with("right") {
                4
            } else {
                6
            };
            s.push(k + op.ends_with("up") as u32, 0, 0)
        }
        "wheelup" | "wheeldown" | "wheel" | "movemousewheel" if args.len() <= 1 => {
            let n = number(args.first().copied().unwrap_or("1"))?;
            if n.unsigned_abs() > 100 {
                return Err("滚动量超出范围".into());
            }
            s.push(8, n * if *op == "wheeldown" { -120 } else { 120 }, 0)
        }
        "pressmousebutton" | "releasemousebutton" | "pressandreleasemousebutton"
            if args.len() == 1 =>
        {
            s.click(
                button_id(args[0])?,
                match *op {
                    "pressmousebutton" => "down",
                    "releasemousebutton" => "up",
                    _ => "click",
                },
            )
        }
        "click" | "mouseclick" => click_args(s, args),
        _ => Err(format!(
            "不支持的命令或参数「{}」",
            op.chars().take(32).collect::<String>()
        )),
    }
}
fn click_args(s: &mut Sequence, args: &[&str]) -> Parsed<()> {
    let mut k = 2;
    let mut mode = "click";
    let mut num = vec![];
    for &a in args {
        match a {
            "left" | "right" | "middle" | "l" | "r" | "m" => k = button_id(a)?,
            "down" | "up" | "d" | "u" => mode = a,
            _ => num.push(number(a)?),
        }
    }
    let n = match num.as_slice() {
        [] => 1,
        [count] => *count,
        [x, y] => {
            s.push(10, *x, *y)?;
            1
        }
        [x, y, count] => {
            s.push(10, *x, *y)?;
            *count
        }
        _ => return Err("无法识别点击参数".into()),
    };
    if !(0..=200).contains(&n) {
        return Err("点击次数超出范围".into());
    }
    for _ in 0..n {
        s.click(k, mode)?;
    }
    Ok(())
}
fn xml_macro(t: &str) -> Parsed<(&'static str, Vec<Step>)> {
    let doc = roxmltree::Document::parse_with_options(
        t,
        roxmltree::ParsingOptions {
            nodes_limit: 100000,
            ..Default::default()
        },
    )
    .map_err(|e| format!("XML 格式错误：{e}"))?;
    let root = doc.root_element();
    let mut s = Sequence::default();
    if let Some(m) = root.descendants().find(|v| v.has_tag_name("DefaultMacro")) {
        if root
            .descendants()
            .filter(|v| v.has_tag_name("DefaultMacro"))
            .count()
            != 1
        {
            return Err("请每次导入一套 AMC 宏".into());
        }
        let mut found = false;
        for a in m.descendants().filter(|v| v.has_tag_name("Syntax")) {
            let txt = a.text().unwrap_or("");
            if txt.trim().is_empty() {
                continue;
            }
            if !a.parent().is_some_and(|v| v.has_tag_name("KeyDown")) {
                return Err("暂不支持按下和松开分别执行的 AMC 宏".into());
            }
            found = true;
            let start = doc.text_pos_at(a.range().start).row;
            for (i, l) in txt.lines().enumerate() {
                let cmd = l
                    .split("//")
                    .next()
                    .unwrap_or("")
                    .trim()
                    .to_ascii_lowercase();
                if cmd.is_empty() {
                    continue;
                }
                let parts: Vec<_> = cmd.split_whitespace().collect();
                basic(&mut s, &parts, true)
                    .map_err(|e| format!("AMC 第 {} 行：{e}", start as usize + i))?;
            }
        }
        if !found {
            return Err("未找到 AMC 的 KeyDown 动作段".into());
        }
        return Ok(("A4Tech / Bloody AMC", s.finish()?));
    }
    if !root.has_tag_name("Macro") {
        return Err("该 XML 不是支持的雷蛇或 AMC 宏".into());
    }
    let list = root
        .children()
        .find(|v| v.has_tag_name("MacroEvents"))
        .ok_or("缺少 MacroEvents")?;
    for (i, e) in list.children().filter(|v| v.is_element()).enumerate() {
        let field = |name: &str| {
            e.descendants()
                .find(|v| v.has_tag_name(name))
                .and_then(|v| v.text())
                .map(str::trim)
        };
        let parse = |s: &mut Sequence| -> Parsed<()> {
            if !e.has_tag_name("MacroEvent") {
                return Err("未知事件".into());
            }
            if let Some(delay) = field("Delay") {
                s.wait(positive(delay)?)?
            }
            let up = match field("State").unwrap_or("0") {
                "0" => false,
                "1" => true,
                _ => return Err("无效按键状态".into()),
            };
            match field("Type") {
                Some("1") => {
                    let code = positive(field("Makecode").ok_or("缺少键盘扫描码")?)?;
                    if code > 65535 {
                        return Err("扫描码超出范围".into());
                    }
                    let v = unsafe { MapVirtualKeyW(code, MAPVK_VSC_TO_VK_EX) } as i32;
                    s.key(v, up)
                }
                Some("2") => {
                    let btn = match field("MouseButton") {
                        Some("1") => 2,
                        Some("2") => 4,
                        Some("3") => 6,
                        _ => return Err("未知鼠标按钮".into()),
                    };
                    s.push(btn + up as u32, 0, 0)
                }
                _ => Err("仅支持 Synapse 的键盘、鼠标按键和事件延时".into()),
            }
        };
        parse(&mut s).map_err(|e| format!("雷蛇 XML 第 {} 个动作：{e}", i + 1))?
    }
    Ok(("Razer Synapse XML", s.finish()?))
}

fn send_keys(s: &mut Sequence, t: &str, raw: bool) -> Parsed<()> {
    let mut rest = t;
    let mut mods = Vec::new();
    while !rest.is_empty() {
        let c = rest.chars().next().unwrap();
        rest = &rest[c.len_utf8()..];
        if !raw && "^!+#".contains(c) {
            let k = match c {
                '^' => 162,
                '!' => 164,
                '+' => 160,
                _ => 91,
            };
            mods.push(k);
            s.key(k, false)?;
            continue;
        }
        if c == '{' && !raw {
            let (body, tail) = rest.split_once('}').ok_or("按键缺少右花括号")?;
            rest = tail;
            let lower = body.to_ascii_lowercase();
            let words: Vec<_> = lower.split_whitespace().collect();
            let key = *words.first().ok_or("缺少按键名")?;
            let mode = words.get(1).copied().unwrap_or("1");
            if words.len() > 2 {
                return Err("按键参数过多".into());
            }
            if matches!(key, "lbutton" | "rbutton" | "mbutton") {
                s.click(button_id(key)?, if mode == "1" { "click" } else { mode })?
            } else if matches!(mode, "down" | "up") {
                s.key(vk(key)?, mode == "up")?
            } else {
                let count = positive(mode)?;
                if count > 200 {
                    return Err("重复次数过多".into());
                }
                for _ in 0..count {
                    s.tap(vk(key)?)?
                }
            }
        } else {
            let v = match c {
                ' ' => 32,
                '\n' => 13,
                '\t' => 9,
                _ => vk(&c.to_ascii_lowercase().to_string())?,
            };
            let upper = c.is_ascii_uppercase() && mods.is_empty();
            if upper {
                s.key(160, false)?
            }
            s.tap(v)?;
            if upper {
                s.key(160, true)?
            }
        }
        for k in mods.drain(..).rev() {
            s.key(k, true)?;
        }
    }
    if !mods.is_empty() {
        return Err("组合键不完整".into());
    }
    Ok(())
}
fn parse_lines(t: &str, ext: &str) -> Parsed<(&'static str, Vec<Step>)> {
    let mut s = Sequence::default();
    let pmc = t.starts_with("[PMC Code");
    let mut hot = false;
    let mut header = false;
    let mut closed = false;
    let mut screen = false;
    let mut key_delay = 0;
    for (i, line) in t.lines().enumerate() {
        let mut l = line.trim();
        if l.is_empty() || l.starts_with(';') || l.starts_with("//") || l.starts_with("--") {
            continue;
        }
        let mut one = || -> Parsed<()> {
            if pmc {
                if l.starts_with("[PMC Code") {
                    if header {
                        return Err("请先拆分多个宏".into());
                    }
                    header = true;
                    screen = l.contains("|Screen,");
                    return Ok(());
                }
                if l.starts_with("Groups=") {
                    return Ok(());
                }
                let a: Vec<_> = l.split('|').collect();
                if a.len() < 6 {
                    return Err("PMC 行不完整".into());
                }
                if a[0].parse::<usize>().is_err() {
                    return Err("不支持的 PMC 步骤标记".into());
                }
                let count = positive(a[3])?;
                if !(1..=200).contains(&count) {
                    return Err("不支持此重复次数".into());
                }
                let ms = positive(a[4])?;
                let op = a[5].to_ascii_lowercase();
                for _ in 0..count {
                    match op.as_str() {
                        "sleep" => {}
                        "sendmode" if matches!(a[2], "Event" | "Input" | "Play") => {}
                        "setkeydelay" => {
                            key_delay = positive(a[2])?;
                        }
                        "send" | "sendinput" | "sendevent" | "sendraw" => {
                            let before = s.steps.len();
                            send_keys(&mut s, a[2], op == "sendraw")?;
                            let mut delta = 0u32;
                            for e in &mut s.steps[before..] {
                                e.ms = e.ms.saturating_add(delta);
                                if e.kind == 1 {
                                    delta = delta.saturating_add(key_delay);
                                }
                            }
                            s.wait(delta)?;
                        }
                        "click" => {
                            let tmp = a[2].replace(',', " ").to_ascii_lowercase();
                            let args: Vec<_> = tmp.split_whitespace().collect();
                            if !screen
                                && args.iter().filter(|n| n.parse::<i32>().is_ok()).count() >= 2
                            {
                                return Err("仅支持屏幕坐标，无法转换窗口相对坐标".into());
                            }
                            click_args(&mut s, &args)?
                        }
                        _ => {
                            return Err(format!(
                                "不支持 PMC 命令「{}」",
                                a[5].chars().take(32).collect::<String>()
                            ))
                        }
                    }
                    s.wait(ms)?;
                }
                return Ok(());
            }
            if ext == "ahk" {
                if l.starts_with("#Requires AutoHotkey")
                    || l.eq_ignore_ascii_case("#SingleInstance Force")
                {
                    return Ok(());
                }
                if closed {
                    return Err("仅支持单段动作".into());
                }
                if let Some((name, body)) = l.split_once("::") {
                    if hot || !s.steps.is_empty() || name.is_empty() {
                        return Err("每个文件只支持一个热键段".into());
                    }
                    hot = true;
                    l = body.trim();
                    if l.is_empty() {
                        return Ok(());
                    }
                }
                if l == "{" {
                    return Ok(());
                }
                if l == "}" || l.eq_ignore_ascii_case("return") {
                    closed = true;
                    return Ok(());
                }
                let (cmd, args) = l.split_once([' ', ',', '(']).unwrap_or((l, ""));
                let op = cmd.to_ascii_lowercase();
                if matches!(op.as_str(), "send" | "sendinput" | "sendraw" | "sendtext") {
                    let args = args.trim().trim_end_matches(')').trim();
                    let args = args
                        .strip_prefix('"')
                        .and_then(|a| a.strip_suffix('"'))
                        .unwrap_or(args);
                    return send_keys(&mut s, args, matches!(op.as_str(), "sendraw" | "sendtext"));
                }
            }
            let temp = l
                .trim_end_matches(';')
                .replace([',', '(', ')', '"', '\''], " ")
                .to_ascii_lowercase();
            let parts: Vec<_> = temp.split_whitespace().collect();
            if matches!(parts.as_slice(), ["coordmode", "mouse", "screen"]) {
                screen = true;
                return Ok(());
            }
            if ext == "ahk"
                && !screen
                && (parts.first() == Some(&"mousemove")
                    || parts.iter().filter(|n| n.parse::<i32>().is_ok()).count() >= 2)
            {
                return Err("请用 CoordMode Mouse, Screen 指定屏幕坐标".into());
            }
            basic(&mut s, &parts, false)
        };
        one().map_err(|e| format!("第 {} 行：{e}", i + 1))?;
    }
    Ok((
        if pmc {
            "Pulover PMC"
        } else {
            match ext {
                "ahk" => "AutoHotkey",
                "lua" => "Logitech Lua 动作序列",
                _ => "文本动作序列",
            }
        },
        s.finish()?,
    ))
}
fn parse_external(p: &Path) -> Parsed<(&'static str, Vec<Step>)> {
    if !std::fs::metadata(p).is_ok_and(|m| m.is_file() && m.len() <= 1024 * 1024) {
        return Err("文件不可用或超过 1 MB".into());
    }
    let bytes = std::fs::read(p).map_err(|_| "无法读取文件")?;
    if bytes.starts_with(b"L7R1") {
        return Ok((
            "L7",
            decode(&bytes)
                .filter(|v| !v.is_empty())
                .ok_or("L7 宏数据不完整")?,
        ));
    }
    let ext = p
        .extension()
        .unwrap_or_default()
        .to_string_lossy()
        .to_ascii_lowercase();
    let t = if bytes.starts_with(&[255, 254]) || bytes.starts_with(&[254, 255]) {
        let le = bytes[0] == 255;
        let d: Vec<_> = bytes[2..]
            .chunks_exact(2)
            .map(|c| {
                if le {
                    u16::from_le_bytes([c[0], c[1]])
                } else {
                    u16::from_be_bytes([c[0], c[1]])
                }
            })
            .collect();
        String::from_utf16(&d).map_err(|_| "UTF-16 编码错误")?
    } else {
        String::from_utf8_lossy(&bytes).into_owned()
    };
    let t = t.trim_start_matches('\u{feff}').trim();
    if t.contains('\0') {
        return Err("该文件为专用二进制格式，无法按文本宏读取".into());
    }
    if t.starts_with('<') {
        xml_macro(t)
    } else {
        parse_lines(t, &ext)
    }
}
fn describe(s: &Step) -> String {
    match s.kind {
        0 | 1 => {
            let name = match s.x {
                48..=57 | 65..=90 => (s.x as u8 as char).to_string(),
                96..=105 => format!("小键盘 {}", s.x - 96),
                112..=135 => format!("F{}", s.x - 111),
                16 | 160 | 161 => "Shift".into(),
                17 | 162 | 163 => "Ctrl".into(),
                18 | 164 | 165 => "Alt".into(),
                91 | 92 => "Win".into(),
                13 => "回车".into(),
                32 => "空格".into(),
                _ => format!("键码 {}", s.x),
            };
            format!("{} {}", name, if s.kind == 0 { "按下" } else { "松开" })
        }
        2..=7 => [
            "左键按下",
            "左键松开",
            "右键按下",
            "右键松开",
            "中键按下",
            "中键松开",
        ][s.kind as usize - 2]
            .into(),
        8 | 9 => format!("滚动 {}", s.x),
        10 => format!("移动至 {}, {}", s.x, s.y),
        _ => format!("相对移动 {}, {}", s.x, s.y),
    }
}
unsafe fn import_macro(h: HWND, p: PathBuf) {
    let (format, v) = match parse_external(&p) {
        Ok(pair) => pair,
        Err(e) => {
            warn(h,&format!("未导入「{}」\n{}\n\n支持 AMC、雷蛇 XML 和简单的 AHK、PMC、Lua、TXT 动作序列。无法转换分支、循环或启动程序等指令。",title_for(&p),e));
            return;
        }
    };
    let dest = if format == "L7" {
        p
    } else {
        let preview = v
            .iter()
            .take(10)
            .map(|s| format!("{:>5} ms     {}", s.ms, describe(s)))
            .collect::<Vec<_>>()
            .join("\n");
        let msg=format!("{}   ·   {}\n{}   共 {} 个事件\n\n{}{}\n\n仅转换一遍。下一步选择保存位置，原文件不变。导入后请先核对，再绑定侧键。",format,title_for(&p),summary(&v),v.len(),preview,if v.len()>10{"\n… 仅预览前 10 个事件"}else{""});
        if MessageBoxW(
            h,
            w(&msg).as_ptr(),
            w("导入预览").as_ptr(),
            MB_OKCANCEL | MB_ICONINFORMATION,
        ) != IDOK
        {
            return;
        }
        let suggested = p.with_extension("l7macro");
        loop {
            let Some(dest) = choose(h, true, Some(&suggested)) else {
                return;
            };
            if let Err(e) = new_macro(&dest, &v) {
                warn(h, &format!("无法保存，请换一个名称或位置。\n{e}"));
                continue;
            }
            break dest;
        }
    };
    add_to_library(&dest);
    remember();
    OFFSET = 0;
    note(h, "已导入。选择侧键后点击绑定即可使用。", false);
}
#[test]
fn import_sequences() {
    let a = parse_lines("F8::\nSend, ^c\nSleep, 150\nClick, Right\nreturn", "ahk")
        .unwrap()
        .1;
    assert_eq!(a.len(), 6);
    assert_eq!(a[4].kind, 4);
    assert_eq!(a[4].ms, 180);
    let b = parse_lines(
        "PressKey(\"a\")\nSleep(35)\nReleaseKey(\"a\")\nMoveMouseRelative(15,-6)",
        "lua",
    )
    .unwrap()
    .1;
    assert_eq!(b[2].kind, 11);
    let c=parse_lines("[PMC Code v5.0.1]|F3||1|Screen,2,Fast,0,1,Input,-1,-1,1|1|Demo\n1|[Text]|L7|1|0|SendRaw|||||","pmc").unwrap().1;
    assert_eq!(c.len(), 6);
    assert!(parse_lines("Run, Notepad", "ahk").is_err());
    assert!(parse_lines("keydown a", "txt").is_err());
    assert!(parse_lines("wait 60001", "txt").is_err());
    assert!(xml_macro("<Root><DefaultMacro><KeyDown><Syntax>LeftDown 1\nGoto 1</Syntax></KeyDown></DefaultMacro></Root>").is_err());
}
#[test]
fn bundled_examples() {
    for f in ["examples/L7-test.amc", "examples/L7.l7macro"] {
        let (_, v) = parse_external(Path::new(f)).unwrap();
        assert_eq!(
            v.iter().map(|s| s.x).collect::<Vec<_>>(),
            if f.ends_with(".amc") {
                vec![160, 76, 76, 160, 55, 55]
            } else {
                vec![16, 76, 76, 16, 55, 55]
            }
        );
        assert_eq!(decode(&encode(&v)).unwrap(), v);
    }
}
