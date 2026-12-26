//! Shared UI helpers extracted from main.rs (theme, icon buttons,
//! panel frames, small formatting/open helpers).

use crate::{AMBER, BG, BLUE, BORDER, DIM, PANEL, PANEL2, RED, TEXT};
use std::path::PathBuf;

pub(crate) fn fmt_duration(secs: u64) -> String {
    format!(
        "{:02}:{:02}:{:02}",
        secs / 3600,
        (secs / 60) % 60,
        secs % 60
    )
}

pub(crate) fn panel_frame() -> egui::Frame {
    egui::Frame::new()
        .fill(PANEL)
        .stroke(egui::Stroke::new(1.0, BORDER))
        .inner_margin(egui::Margin::same(6))
        .corner_radius(6)
}

pub(crate) fn dock_header(ui: &mut egui::Ui, title: &str) {
    ui.label(egui::RichText::new(title).size(11.0).color(DIM).strong());
    ui.add_space(2.0);
}

#[derive(Clone, Copy, PartialEq)]
pub(crate) enum Icon {
    Eye,
    EyeOff,
    Lock,
    Unlock,
    Plus,
    Trash,
    Gear,
    Up,
    Down,
}

/// Self-drawn pictogram button (no icon font, no copied assets).
pub(crate) fn icon_button(
    ui: &mut egui::Ui,
    icon: Icon,
    tooltip: &str,
    active: bool,
) -> egui::Response {
    let (rect, resp) = ui.allocate_exact_size(egui::vec2(24.0, 22.0), egui::Sense::click());
    let painter = ui.painter();
    let bg = if resp.hovered() { PANEL } else { PANEL2 };
    painter.rect_filled(rect, 4.0, bg);
    painter.rect_stroke(
        rect,
        4.0,
        egui::Stroke::new(1.0, BORDER),
        egui::StrokeKind::Inside,
    );
    let color = if active { AMBER } else { TEXT };
    let stroke = egui::Stroke::new(1.6, color);
    let c = rect.center();
    match icon {
        Icon::Eye | Icon::EyeOff => {
            // almond outline + pupil; slash when hidden
            let pts: Vec<egui::Pos2> = (0..=16)
                .map(|i| {
                    let t = i as f32 / 16.0 * std::f32::consts::TAU;
                    egui::pos2(c.x + t.cos() * 8.0, c.y + t.sin() * 4.5)
                })
                .collect();
            painter.add(egui::Shape::line(pts, stroke));
            painter.circle_filled(c, 2.4, color);
            if icon == Icon::EyeOff {
                painter.line_segment(
                    [
                        egui::pos2(c.x - 8.0, c.y + 6.0),
                        egui::pos2(c.x + 8.0, c.y - 6.0),
                    ],
                    egui::Stroke::new(1.8, RED),
                );
            }
        }
        Icon::Lock | Icon::Unlock => {
            let body =
                egui::Rect::from_center_size(egui::pos2(c.x, c.y + 2.5), egui::vec2(11.0, 8.0));
            painter.rect_stroke(body, 1.5, stroke, egui::StrokeKind::Inside);
            painter.circle_filled(egui::pos2(c.x, c.y + 2.5), 1.8, color);
            let shackle: Vec<egui::Pos2> = (0..=10)
                .map(|i| {
                    let t = std::f32::consts::PI + i as f32 / 10.0 * std::f32::consts::PI;
                    let lift = if icon == Icon::Unlock && i > 5 {
                        -2.5
                    } else {
                        0.0
                    };
                    egui::pos2(c.x + t.cos() * 4.0, c.y - 1.5 + t.sin() * 4.0 + lift)
                })
                .collect();
            painter.add(egui::Shape::line(shackle, stroke));
        }
        Icon::Plus => {
            painter.line_segment(
                [egui::pos2(c.x - 5.0, c.y), egui::pos2(c.x + 5.0, c.y)],
                stroke,
            );
            painter.line_segment(
                [egui::pos2(c.x, c.y - 5.0), egui::pos2(c.x, c.y + 5.0)],
                stroke,
            );
        }
        Icon::Trash => {
            painter.line_segment(
                [
                    egui::pos2(c.x - 6.0, c.y - 4.0),
                    egui::pos2(c.x + 6.0, c.y - 4.0),
                ],
                stroke,
            );
            painter.line_segment(
                [
                    egui::pos2(c.x - 2.0, c.y - 7.0),
                    egui::pos2(c.x + 2.0, c.y - 7.0),
                ],
                stroke,
            );
            let body = egui::Rect::from_min_max(
                egui::pos2(c.x - 4.5, c.y - 3.0),
                egui::pos2(c.x + 4.5, c.y + 7.0),
            );
            painter.rect_stroke(body, 1.0, stroke, egui::StrokeKind::Inside);
            painter.line_segment(
                [egui::pos2(c.x, c.y - 1.0), egui::pos2(c.x, c.y + 5.0)],
                stroke,
            );
        }
        Icon::Gear => {
            painter.circle_stroke(c, 4.0, stroke);
            painter.circle_filled(c, 1.6, color);
            for i in 0..8 {
                let t = i as f32 / 8.0 * std::f32::consts::TAU;
                painter.line_segment(
                    [
                        egui::pos2(c.x + t.cos() * 5.0, c.y + t.sin() * 5.0),
                        egui::pos2(c.x + t.cos() * 7.5, c.y + t.sin() * 7.5),
                    ],
                    stroke,
                );
            }
        }
        Icon::Up | Icon::Down => {
            let dir = if icon == Icon::Up { -1.0 } else { 1.0 };
            let pts = vec![
                egui::pos2(c.x - 5.0, c.y - dir * 3.0),
                egui::pos2(c.x, c.y + dir * 3.5),
                egui::pos2(c.x + 5.0, c.y - dir * 3.0),
            ];
            painter.add(egui::Shape::line(pts, egui::Stroke::new(2.0, color)));
        }
    }
    resp.on_hover_text(tooltip)
}

pub(crate) fn open_url(url: &str) {
    #[cfg(windows)]
    {
        let _ = std::process::Command::new("rundll32")
            .args(["url.dll,FileProtocolHandler", url])
            .spawn();
    }
    #[cfg(not(windows))]
    {
        let _ = std::process::Command::new("xdg-open").arg(url).spawn();
    }
}

pub(crate) fn open_folder(path: &str) {
    let _ = std::fs::create_dir_all(path);
    #[cfg(windows)]
    {
        let _ = std::process::Command::new("explorer").arg(path).spawn();
    }
    #[cfg(not(windows))]
    {
        let _ = std::process::Command::new("xdg-open").arg(path).spawn();
    }
}

/// Ease-out cubic for short UI transitions (notice slide/fade).
/// t in 0..1 -> 0..1, fast start, gentle settle; no overshoot.
pub(crate) fn ease_out(t: f32) -> f32 {
    let t = t.clamp(0.0, 1.0);
    1.0 - (1.0 - t).powi(3)
}

pub(crate) fn apply_theme(ctx: &egui::Context) {
    // DejaVu Sans as fallback so symbols/accents in user-entered names
    // never render as tofu boxes with the default egui font.
    let mut fonts = egui::FontDefinitions::default();
    fonts.font_data.insert(
        "dejavu".to_owned(),
        egui::FontData::from_static(include_bytes!("../assets/DejaVuSans.ttf")).into(),
    );
    for family in [egui::FontFamily::Proportional, egui::FontFamily::Monospace] {
        fonts
            .families
            .entry(family)
            .or_default()
            .push("dejavu".to_owned());
    }
    ctx.set_fonts(fonts);
    let mut style = (*ctx.style_of(egui::Theme::Dark)).clone();
    style.visuals.dark_mode = true;
    style.visuals.panel_fill = BG;
    style.visuals.window_fill = PANEL;
    style.visuals.extreme_bg_color = egui::Color32::from_rgb(10, 13, 20);
    style.visuals.widgets.noninteractive.bg_fill = PANEL;
    style.visuals.widgets.noninteractive.fg_stroke = egui::Stroke::new(1.0, TEXT);
    style.visuals.widgets.inactive.bg_fill = PANEL2;
    style.visuals.widgets.inactive.fg_stroke = egui::Stroke::new(1.0, TEXT);
    style.visuals.widgets.hovered.bg_fill = egui::Color32::from_rgb(38, 47, 66);
    style.visuals.widgets.active.bg_fill = BLUE;
    style.visuals.selection.bg_fill = BLUE;
    style.visuals.slider_trailing_fill = true;
    // Compact density (reference-like): tight but readable on low-spec
    // 1366x768 laptops; control height stays >= 20px for click targets.
    style.spacing.item_spacing = egui::vec2(5.0, 4.0);
    style.spacing.button_padding = egui::vec2(6.0, 2.0);
    style.spacing.window_margin = egui::Margin::same(5);
    style.spacing.menu_margin = egui::Margin::same(4);
    style.spacing.indent = 16.0;
    style.spacing.icon_spacing = 3.0;
    // Subtle modern motion: egui hover/press/selection transitions.
    // Short and purposeful; no continuous repaint (adaptive repaint
    // in update() stays in charge on low-spec laptops).
    style.animation_time = 0.12;
    ctx.set_style_of(egui::Theme::Dark, style);
    ctx.set_theme(egui::Theme::Dark);
}

/// Load a system font by family name from the OS font folder and use
/// it as the proportional UI font. Returns false (keeping the default
/// theme) when no matching font file exists; never fakes success.
pub(crate) fn apply_named_font(ctx: &egui::Context, family: &str) -> bool {
    let family = family.trim();
    if family.is_empty() {
        apply_theme(ctx);
        return true;
    }
    let dirs: Vec<PathBuf> = if cfg!(windows) {
        vec![
            PathBuf::from(std::env::var("WINDIR").unwrap_or_else(|_| "C:\\Windows".into()))
                .join("Fonts"),
        ]
    } else {
        vec![
            PathBuf::from("/usr/share/fonts"),
            PathBuf::from("/usr/local/share/fonts"),
        ]
    };
    let needle = family.to_lowercase().replace(' ', "");
    for dir in dirs {
        let mut stack = vec![dir];
        while let Some(d) = stack.pop() {
            let Ok(entries) = std::fs::read_dir(&d) else {
                continue;
            };
            for e in entries.flatten() {
                let path = e.path();
                if path.is_dir() {
                    stack.push(path);
                    continue;
                }
                let name = path
                    .file_stem()
                    .map(|n| {
                        n.to_string_lossy()
                            .to_lowercase()
                            .replace([' ', '-', '_'], "")
                    })
                    .unwrap_or_default();
                let ext_ok = path
                    .extension()
                    .map(|x| ["ttf", "otf"].contains(&x.to_string_lossy().to_lowercase().as_str()))
                    .unwrap_or(false);
                if ext_ok && name.starts_with(&needle) {
                    if let Ok(bytes) = std::fs::read(&path) {
                        let mut fonts = egui::FontDefinitions::default();
                        fonts
                            .font_data
                            .insert("user-ui".into(), egui::FontData::from_owned(bytes).into());
                        fonts
                            .families
                            .get_mut(&egui::FontFamily::Proportional)
                            .unwrap()
                            .insert(0, "user-ui".into());
                        ctx.set_fonts(fonts);
                        return true;
                    }
                }
            }
        }
    }
    false
}
