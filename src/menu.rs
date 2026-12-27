//! 模组自己的设置界面（模组屏幕）：`mod_screen_open` 打开，`screen_render_post` 画，
//! 鼠标/触屏点控件改设置。
//!
//! 版式照原版：半透明黑板 + 一圈灰边，顶部分区标签用原版 `widget_button`，
//! 数值用原版滑块（`gui/sprites/widget/slider*`），开关按钮上直接写「开 / 关」。
//! 面板宽度、栏数、行距都按屏幕大小自适应，一定留在屏幕里。

use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::Mutex;

use mod_api::{
    ClientHost, DrawContext, Flow, GuiRenderPostEvent, ScreenMouseButtonPressedPreEvent,
    ScreenMouseButtonReleasedPreEvent, ScreenMouseDraggedPreEvent, ScreenMouseScrolledPreEvent,
    ScreenRenderPostEvent, ScreenView, SoundPlay, Text, TouchInputEvent,
};

use crate::menu_data::{MOD_ID, ROWS, SECTIONS, TITLE};

/// 一行设置的控件类型。
#[derive(Clone, Copy)]
pub enum Kind {
    /// 开关。
    Toggle,
    /// 多选一（点一下换下一个）。
    Choice(&'static [&'static str]),
    /// 菜单按键（选项来自 `hotkey::KEYS`）。
    Key,
    /// 数值滑块。
    Range { min: f64, max: f64, step: f64 },
    /// 颜色（点一下换下一个预设色）。
    Color,
}

/// 一行设置的默认值（注册 `SettingSpec` 时用；界面上读的是玩家改过的值）。
#[derive(Clone, Copy)]
pub enum Def {
    Bool(bool),
    Num(f64),
    Color(u32),
    Choice(usize),
}

pub struct Row {
    pub key: &'static str,
    pub name: &'static str,
    pub kind: Kind,
    pub def: Def,
}

pub struct Section {
    pub name: &'static str,
    pub start: usize,
    pub len: usize,
}

const ACT_TAB: u32 = 900;
const ACT_CLOSE: u32 = 901;
const K_TOGGLE: u32 = 1;
const K_SLIDER: u32 = 2;
const K_CHOICE: u32 = 3;
const K_COLOR: u32 = 4;
const K_KEY: u32 = 5;

const SPR_SLIDER: &str = "gui/sprites/widget/slider";
const SPR_SLIDER_HI: &str = "gui/sprites/widget/slider_highlighted";
const SPR_HANDLE: &str = "gui/sprites/widget/slider_handle";
const SPR_HANDLE_HI: &str = "gui/sprites/widget/slider_handle_highlighted";

/// 颜色设置能轮换的预设色（原版调色板那几种够用）。
pub const PALETTE: &[u32] = &[
    0xFFFFFF, 0x000000, 0xFF5555, 0x55FF55, 0x5555FF, 0xFFFF55, 0x55FFFF, 0xFF55FF, 0xFFAA00,
    0xAAAAAA, 0x555555, 0x00AAFF, 0xAA00FF, 0x00FFAA, 0xFF00AA, 0x88FF88,
];

struct Hit {
    rect: [f32; 4],
    act: u32,
}

struct SliderDrag(usize, [f32; 4]);

static HITS: Mutex<Vec<Hit>> = Mutex::new(Vec::new());
static SLIDER_DRAG: Mutex<Option<SliderDrag>> = Mutex::new(None);
static SECTION: AtomicU32 = AtomicU32::new(0);
static PAGE: AtomicU32 = AtomicU32::new(0);
static CLOSE_REQ: AtomicU32 = AtomicU32::new(0);
/// 最近一次画面尺寸（GUI 像素）：触屏点是 0..1 的比例，要用它换算。
static GUI_SIZE: Mutex<[f32; 2]> = Mutex::new([0.0, 0.0]);

fn lock<T>(m: &'static Mutex<T>) -> std::sync::MutexGuard<'static, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

fn click(host: &dyn ClientHost) {
    let _ = host.play_local_sound(&SoundPlay::ui("minecraft:ui.button.click"), 0);
}

fn inside(r: [f32; 4], p: [f32; 2]) -> bool {
    p[0] >= r[0] && p[0] <= r[0] + r[2] && p[1] >= r[1] && p[1] <= r[1] + r[3]
}

/// 把一行设置翻译成注册用的 `SettingSpec`。
pub fn spec_of(row: &Row) -> mod_api::SettingSpec {
    use mod_api::SettingSpec;
    match row.kind {
        Kind::Toggle => SettingSpec::toggle(row.key, row.name, matches!(row.def, Def::Bool(true))),
        Kind::Choice(options) => {
            let def = match row.def {
                Def::Choice(i) => i,
                _ => 0,
            };
            SettingSpec::choice(row.key, row.name, options.iter().copied(), def)
        }
        Kind::Key => SettingSpec::choice(
            row.key,
            row.name,
            crate::hotkey::KEYS.iter().map(|k| k.1),
            0,
        ),
        Kind::Range { min, max, step } => {
            let def = match row.def {
                Def::Num(v) => v,
                _ => min,
            };
            SettingSpec::range(row.key, row.name, min, max, step, def)
        }
        Kind::Color => {
            let def = match row.def {
                Def::Color(c) => c,
                _ => 0xFFFFFF,
            };
            SettingSpec::color(row.key, row.name, def)
        }
    }
}

/// 是不是本模组自己的屏幕。
fn ours(host: &dyn ClientHost, screen: &ScreenView<'_>) -> bool {
    screen.id == "mod" && host.mod_screen() == Some(MOD_ID)
}

fn toggle_label(on: bool) -> Text {
    if on {
        return Text::literal("开");
    }
    let mut style = mod_api::text::TextStyle::default();
    style.color = Some("#FF5555".to_string());
    Text::literal("关").with_style(style)
}

fn fmt_num(v: f64, step: f64) -> String {
    if (v - v.round()).abs() < 1e-6 && step >= 1.0 {
        format!("{}", v.round() as i64)
    } else if step >= 0.1 {
        format!("{v:.1}")
    } else {
        format!("{v:.2}")
    }
}

fn fit(draw: &dyn DrawContext, text: &str, max_w: f32) -> String {
    if draw.text_width(text) <= max_w {
        return text.to_string();
    }
    let mut out = String::new();
    for ch in text.chars() {
        let mut probe = out.clone();
        probe.push(ch);
        probe.push('…');
        if draw.text_width(&probe) > max_w {
            break;
        }
        out.push(ch);
    }
    out.push('…');
    out
}

fn norm(v: f64, min: f64, max: f64) -> f32 {
    if !(max > min) {
        return 0.0;
    }
    (((v - min) / (max - min)).clamp(0.0, 1.0)) as f32
}

fn from_x(rect: [f32; 4], mx: f32, min: f64, max: f64, step: f64) -> f64 {
    let span = (rect[2] - 8.0).max(1.0);
    let t = ((mx - rect[0] - 4.0) / span).clamp(0.0, 1.0) as f64;
    let raw = min + t * (max - min);
    let stepped = (raw / step).round() * step;
    (stepped.clamp(min, max) * 1000.0).round() / 1000.0
}

fn apply_slider(host: &dyn ClientHost, key: &str, rect: [f32; 4], mx: f32, min: f64, max: f64, step: f64) {
    let v = from_x(rect, mx, min, max, step);
    let txt = fmt_num(v, step);
    if host.setting_f64(key) != Some(v) {
        host.set_setting(MOD_ID, key, &txt);
    }
}

fn cycle_color(host: &dyn ClientHost, key: &str) {
    let cur = host.setting_color(key).unwrap_or(0xFFFFFF);
    let idx = PALETTE.iter().position(|c| *c == cur).unwrap_or(0);
    let next = PALETTE[(idx + 1) % PALETTE.len()];
    host.set_setting(MOD_ID, key, &format!("#{next:06x}"));
}

fn cycle_choice(host: &dyn ClientHost, key: &str, options: &[&str], back: bool) {
    let cur = (host.setting_choice(key).unwrap_or(0) as usize).min(options.len().saturating_sub(1));
    let n = options.len().max(1);
    let next = if back { (cur + n - 1) % n } else { (cur + 1) % n };
    host.set_setting(MOD_ID, key, &next.to_string());
}

// ---------------------------------------------------------------- 绘制

pub fn screen_render(host: &dyn ClientHost, event: &mut ScreenRenderPostEvent<'_>) {
    if !ours(host, event.screen) {
        return;
    }
    let draw = &mut *event.draw;
    let size = draw.size();
    *lock(&GUI_SIZE) = size;
    if size[0] < 60.0 || size[1] < 50.0 {
        return;
    }
    let sec = (SECTION.load(Ordering::Relaxed) as usize).min(SECTIONS.len().saturating_sub(1));
    let info = &SECTIONS[sec];
    let rows = &ROWS[info.start..(info.start + info.len).min(ROWS.len())];

    let w = (size[0] - 24.0).min(420.0).max(180.0);
    let cols = if w >= 340.0 { 2 } else { 1 };
    let per_col = rows.len().div_ceil(cols).max(1);
    let header = 46.0;
    let footer = 26.0;
    let avail = (size[1] - header - footer - 12.0).max(24.0);
    let pitch = (avail / per_col as f32).clamp(12.0, 22.0);
    let h = header + per_col as f32 * pitch + footer;
    let x = ((size[0] - w) * 0.5).floor();
    let y = ((size[1] - h) * 0.5).floor().max(2.0);
    let pad = 8.0;
    let col_w = (w - pad * 2.0) / cols as f32 - pad;
    let ctl_h = (pitch - 3.0).clamp(10.0, 20.0);

    let mut hits = lock(&HITS);
    hits.clear();

    draw.fill([x, y, w, h], 0xF0101010);
    draw.fill([x, y, w, 1.0], 0xFF505050);
    draw.fill([x, y + h - 1.0, w, 1.0], 0xFF505050);
    draw.fill([x, y, 1.0, h], 0xFF505050);
    draw.fill([x + w - 1.0, y, 1.0, h], 0xFF505050);

    draw.text(TITLE, [x + pad, y + 7.0], 0xFFFFFFFF, true);
    let hint = format!("{} · 共 {} 项", info.name, ROWS.len());
    let hw = draw.text_width(&hint);
    draw.text(&hint, [x + w - pad - hw, y + 7.0], 0xFFA0A0A0, false);
    draw.fill([x + pad, y + 20.0, w - pad * 2.0, 1.0], 0xFF404040);

    // 分区标签
    let tab_gap = 4.0;
    let tab_w = ((w - pad * 2.0 - tab_gap * (SECTIONS.len() as f32 - 1.0))
        / SECTIONS.len() as f32)
        .max(24.0);
    for (i, s) in SECTIONS.iter().enumerate() {
        let rect = [x + pad + i as f32 * (tab_w + tab_gap), y + 24.0, tab_w, 18.0];
        let _ = draw.widget_button(rect, &Text::literal(s.name), true, i == sec);
        hits.push(Hit {
            rect,
            act: ACT_TAB + i as u32,
        });
    }

    for (j, row) in rows.iter().enumerate() {
        let col = j / per_col;
        let line = j % per_col;
        if col >= cols {
            break;
        }
        let idx = info.start + j;
        let cx = x + pad + col as f32 * (col_w + pad);
        let cy = y + header + line as f32 * pitch;
        let left = cx + 2.0;
        let right = cx + col_w - 2.0;
        if right - left < 40.0 {
            continue;
        }
        match row.kind {
            Kind::Toggle => {
                let bw = 30.0;
                let rect = [right - bw, cy, bw, ctl_h];
                let label = fit(draw, row.name, (rect[0] - 4.0 - left).max(10.0));
                draw.text(&label, [left, cy + (ctl_h - 8.0) * 0.5], 0xFFE8E8E8, false);
                let on = host.setting_bool(row.key).unwrap_or(false);
                let _ = draw.widget_button(rect, &toggle_label(on), true, on);
                hits.push(Hit {
                    rect,
                    act: K_TOGGLE * 10000 + idx as u32,
                });
            }
            Kind::Choice(options) => {
                let bw = (col_w * 0.5).clamp(44.0, 92.0);
                let rect = [right - bw, cy, bw, ctl_h];
                let label = fit(draw, row.name, (rect[0] - 4.0 - left).max(10.0));
                draw.text(&label, [left, cy + (ctl_h - 8.0) * 0.5], 0xFFE8E8E8, false);
                let cur = host.setting_choice(row.key).unwrap_or(0) as usize;
                let text = options.get(cur).copied().unwrap_or("-");
                let _ = draw.widget_button(rect, &Text::literal(text), true, false);
                hits.push(Hit {
                    rect,
                    act: K_CHOICE * 10000 + idx as u32,
                });
            }
            Kind::Key => {
                let bw = (col_w * 0.55).clamp(46.0, 110.0);
                let rect = [right - bw, cy, bw, ctl_h];
                let label = fit(draw, row.name, (rect[0] - 4.0 - left).max(10.0));
                draw.text(&label, [left, cy + (ctl_h - 8.0) * 0.5], 0xFFE8E8E8, false);
                let cur = crate::hotkey::index(host);
                let text = crate::hotkey::KEYS.get(cur).map(|k| k.1).unwrap_or("-");
                let _ = draw.widget_button(rect, &Text::literal(text), true, false);
                hits.push(Hit {
                    rect,
                    act: K_KEY * 10000 + idx as u32,
                });
            }
            Kind::Range { min, max, step } => {
                let label = fit(draw, row.name, (col_w - 8.0).max(10.0));
                draw.text(&label, [left, cy + (ctl_h - 8.0) * 0.5 - 4.0], 0xFFE8E8E8, false);
                let sw = col_w.min(96.0);
                let rect = [right - sw, cy + 1.0, sw, ctl_h - 2.0];
                let cur = host.setting_f64(row.key).unwrap_or(min);
                let t = norm(cur, min, max);
                let dragging = matches!(*lock(&SLIDER_DRAG), Some(SliderDrag(i, _)) if i == idx);
                let hover = inside(rect, host.cursor());
                let (track, handle) = if dragging || hover {
                    (SPR_SLIDER_HI, SPR_HANDLE_HI)
                } else {
                    (SPR_SLIDER, SPR_HANDLE)
                };
                draw.gui_nine_slice(track, rect, 0xFFFF_FFFF);
                let hx = rect[0] + (t * (sw - 8.0)).floor();
                draw.gui_nine_slice(handle, [hx, rect[1], 8.0, rect[3]], 0xFFFF_FFFF);
                let txt = fmt_num(cur, step);
                let tw = draw.text_width(&txt);
                draw.text(&txt, [rect[0] + (sw - tw) * 0.5, rect[1] + (rect[3] - 8.0) * 0.5], 0xFFFFFFFF, true);
                hits.push(Hit {
                    rect,
                    act: K_SLIDER * 10000 + idx as u32,
                });
            }
            Kind::Color => {
                let bw = 34.0;
                let rect = [right - bw, cy, bw, ctl_h];
                let label = fit(draw, row.name, (rect[0] - 4.0 - left).max(10.0));
                draw.text(&label, [left, cy + (ctl_h - 8.0) * 0.5], 0xFFE8E8E8, false);
                let rgb = host.setting_color(row.key).unwrap_or(0xFFFFFF);
                draw.fill(rect, 0xFF000000 | rgb);
                draw.fill([rect[0], rect[1], rect[2], 1.0], 0xFF808080);
                draw.fill([rect[0], rect[1] + rect[3] - 1.0, rect[2], 1.0], 0xFF808080);
                hits.push(Hit {
                    rect,
                    act: K_COLOR * 10000 + idx as u32,
                });
            }
        }
    }

    // 底栏：左边提示，右边关闭
    let fy = y + h - footer + 3.0;
    let close = [x + w - pad - 56.0, fy, 56.0, 20.0];
    let _ = draw.widget_button(close, &Text::literal("关闭"), true, false);
    hits.push(Hit {
        rect: close,
        act: ACT_CLOSE,
    });
    let hint = fit(draw, "开=白 · 关=红 · 拖滑块 · 点色块换色", (close[0] - 6.0 - (x + pad)).max(10.0));
    draw.text(&hint, [x + pad, fy + 6.0], 0xFF808080, false);
}

// ---------------------------------------------------------------- 交互

fn tap(host: &dyn ClientHost, act: u32, rect: [f32; 4], p: [f32; 2], back: bool) -> bool {
    if act == ACT_CLOSE {
        CLOSE_REQ.store(1, Ordering::Relaxed);
        return true;
    }
    if (ACT_TAB..ACT_TAB + 16).contains(&act) {
        SECTION.store(act - ACT_TAB, Ordering::Relaxed);
        PAGE.store(0, Ordering::Relaxed);
        *lock(&SLIDER_DRAG) = None;
        return true;
    }
    let kind = act / 10000;
    let idx = (act % 10000) as usize;
    let Some(row) = ROWS.get(idx) else {
        return false;
    };
    match (kind, row.kind) {
        (K_TOGGLE, Kind::Toggle) => {
            let on = host.setting_bool(row.key).unwrap_or(false);
            host.set_setting(MOD_ID, row.key, if on { "false" } else { "true" });
            true
        }
        (K_CHOICE, Kind::Choice(options)) => {
            cycle_choice(host, row.key, options, back);
            true
        }
        (K_KEY, Kind::Key) => {
            crate::hotkey::cycle(host, back);
            true
        }
        (K_COLOR, Kind::Color) => {
            cycle_color(host, row.key);
            true
        }
        (K_SLIDER, Kind::Range { min, max, step }) => {
            *lock(&SLIDER_DRAG) = Some(SliderDrag(idx, rect));
            apply_slider(host, row.key, rect, p[0], min, max, step);
            true
        }
        _ => false,
    }
}

fn find_hit(p: [f32; 2]) -> Option<([f32; 4], u32)> {
    let hits = lock(&HITS);
    hits.iter().find(|h| inside(h.rect, p)).map(|h| (h.rect, h.act))
}

pub fn screen_press(host: &dyn ClientHost, event: &mut ScreenMouseButtonPressedPreEvent<'_>) -> Flow {
    if !ours(host, event.screen) {
        return Flow::Continue;
    }
    let p = event.screen.mouse;
    if event.button == 1 {
        // 右键：多选一/按键行往回换（选项多时不用一直点）
        let Some((rect, act)) = find_hit(p) else {
            return Flow::Cancel;
        };
        let kind = act / 10000;
        if kind != K_CHOICE && kind != K_KEY {
            return Flow::Cancel;
        }
        click(host);
        let _ = tap(host, act, rect, p, true);
        return Flow::Cancel;
    }
    if event.button != 0 {
        return Flow::Continue;
    }
    let Some((rect, act)) = find_hit(p) else {
        return Flow::Cancel;
    };
    click(host);
    let _ = tap(host, act, rect, p, false);
    Flow::Cancel
}

pub fn screen_drag(host: &dyn ClientHost, event: &mut ScreenMouseDraggedPreEvent<'_>) -> Flow {
    if event.button != 0 || !ours(host, event.screen) {
        return Flow::Continue;
    }
    let Some(SliderDrag(idx, rect)) = *lock(&SLIDER_DRAG) else {
        return Flow::Continue;
    };
    let Some(row) = ROWS.get(idx) else {
        return Flow::Continue;
    };
    if let Kind::Range { min, max, step } = row.kind {
        apply_slider(host, row.key, rect, event.screen.mouse[0], min, max, step);
        return Flow::Cancel;
    }
    Flow::Continue
}

pub fn screen_release(_host: &dyn ClientHost, event: &mut ScreenMouseButtonReleasedPreEvent<'_>) -> Flow {
    if event.button != 0 {
        return Flow::Continue;
    }
    if lock(&SLIDER_DRAG).take().is_some() {
        Flow::Cancel
    } else {
        Flow::Continue
    }
}

pub fn screen_scroll(host: &dyn ClientHost, event: &mut ScreenMouseScrolledPreEvent<'_>) -> Flow {
    if !ours(host, event.screen) {
        return Flow::Continue;
    }
    let secs = SECTIONS.len().max(1) as u32;
    let cur = SECTION.load(Ordering::Relaxed);
    let next = if event.scroll[1] < 0.0 {
        (cur + 1) % secs
    } else if event.scroll[1] > 0.0 {
        (cur + secs - 1) % secs
    } else {
        cur
    };
    SECTION.store(next, Ordering::Relaxed);
    *lock(&SLIDER_DRAG) = None;
    Flow::Cancel
}

/// 触屏：按/拖/抬直接操作控件，和鼠标同一套。
pub fn touch(host: &mut dyn ClientHost, event: &mut TouchInputEvent) -> Flow {
    if host.mod_screen() != Some(MOD_ID) {
        return Flow::Continue;
    }
    let size = *lock(&GUI_SIZE);
    let at = [event.point[0] * size[0], event.point[1] * size[1]];
    match event.phase {
        0 => {
            let Some((rect, act)) = find_hit(at) else {
                return Flow::Continue;
            };
            click(host);
            let _ = tap(host, act, rect, at, false);
            Flow::Cancel
        }
        1 => {
            let Some(SliderDrag(idx, rect)) = *lock(&SLIDER_DRAG) else {
                return Flow::Continue;
            };
            let Some(row) = ROWS.get(idx) else {
                return Flow::Continue;
            };
            if let Kind::Range { min, max, step } = row.kind {
                apply_slider(host, row.key, rect, at[0], min, max, step);
                return Flow::Cancel;
            }
            Flow::Continue
        }
        _ => {
            if lock(&SLIDER_DRAG).take().is_some() {
                Flow::Cancel
            } else {
                Flow::Continue
            }
        }
    }
}

/// 每 tick：拖滑块时跟光标、处理关闭请求。
pub fn tick(host: &mut dyn ClientHost) {
    if SLIDER_DRAG.lock().map(|g| g.is_some()).unwrap_or(false) {
        if host.mod_screen() != Some(MOD_ID) {
            *lock(&SLIDER_DRAG) = None;
        } else if let Some(SliderDrag(idx, rect)) = *lock(&SLIDER_DRAG) {
            if let Some(row) = ROWS.get(idx) {
                if let Kind::Range { min, max, step } = row.kind {
                    let cur = host.cursor();
                    if cur[0] >= rect[0] - 32.0 && cur[0] <= rect[0] + rect[2] + 32.0 {
                        apply_slider(host, row.key, rect, cur[0], min, max, step);
                    }
                }
            }
        }
    }
    if CLOSE_REQ.swap(0, Ordering::Relaxed) == 1 {
        host.mod_screen_close(MOD_ID);
    }
}

/// 打开菜单；开起来就把这一下吃掉。
pub fn open(host: &mut dyn ClientHost) -> Flow {
    if host.mod_screen() == Some(MOD_ID) {
        host.mod_screen_close(MOD_ID);
        return Flow::Cancel;
    }
    if host.mod_screen_open(MOD_ID) {
        *lock(&SLIDER_DRAG) = None;
        lock(&HITS).clear();
        Flow::Cancel
    } else {
        Flow::Continue
    }
}

/// 只开不关（给固定按键用）：已经开着就什么也不做，避免和键位映射一起触发时开一下又关。
pub fn open_force(host: &mut dyn ClientHost) {
    if host.mod_screen() == Some(MOD_ID) {
        return;
    }
    if host.mod_screen_open(MOD_ID) {
        *lock(&SLIDER_DRAG) = None;
        lock(&HITS).clear();
    }
}

/// 菜单开着时，界面之外的东西也要挡住：给 `gui_render_post` 用不上，留个心跳。
pub fn is_open(host: &dyn ClientHost) -> bool {
    host.mod_screen() == Some(MOD_ID)
}

/// 只在菜单开着时画 HUD 预览用的尺寸（keystrokes 的 HUD 会读）。
pub fn hud_preview(_host: &dyn ClientHost, _event: &mut GuiRenderPostEvent<'_>) {}
