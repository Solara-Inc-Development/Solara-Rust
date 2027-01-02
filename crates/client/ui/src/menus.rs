//! Solara desktop menus. Layout and hit testing share physical pixel rectangles.
use crate::UiVertex;
use crate::font::{
    measure_text_px, push_mc_button_px, push_mc_grass_icon_px, push_mc_ping_bars_px, push_rect_px,
    push_text_centered_px, push_text_px, push_text_right_px,
};
use crate::options::{
    AudioOptions, ClientOptions, KeyAction, KeyBindings, ServerListEntry, ServerPingState,
    SingleplayerWorldEntry,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum OptionsTab {
    #[default]
    Video,
    Audio,
    Controls,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum AppScreen {
    #[default]
    Title,
    LocalTerms,
    Singleplayer,
    CreateWorld,
    Multiplayer,
    AddServer {
        editing_idx: Option<usize>,
    },
    DirectConnect,
    Options {
        return_to_game: bool,
        tab: OptionsTab,
    },
    Connecting,
    InGame,
}

/// Complete client menu & settings state rendered by `client-ui`.
#[derive(Debug, Clone)]
pub struct MenuState {
    pub screen: AppScreen,
    pub options: ClientOptions,
    pub servers: Vec<ServerListEntry>,
    pub selected_server: Option<usize>,
    pub worlds: Vec<SingleplayerWorldEntry>,
    pub selected_world: Option<usize>,
    pub input_primary: String,
    pub input_secondary: String,
    pub active_field: usize,
    pub create_gamemode: u8,
    pub create_difficulty: u8,
    pub rebinding_action: Option<KeyAction>,
    pub status_message: String,
    pub error_message: String,
    pub cursor_px: [f32; 2],
    pub local_terms_accepted: bool,
    pub singleplayer_server_found: bool,
    pub anim_time: f32,
    pub has_real_logo: bool,
    pub has_real_buttons: bool,
    pub has_real_sliders: bool,
    pub has_real_font: bool,
    pub has_real_ping: bool,
    pub has_client_jar: bool,
    pub active_slider: Option<MenuSliderKind>,
}

impl Default for MenuState {
    fn default() -> Self {
        Self {
            screen: AppScreen::InGame,
            options: ClientOptions::default(),
            servers: vec![ServerListEntry::new(
                "Local Solara-Server",
                "127.0.0.1:25565",
            )],
            selected_server: Some(0),
            worlds: Vec::new(),
            selected_world: None,
            input_primary: String::new(),
            input_secondary: String::new(),
            active_field: 0,
            create_gamemode: 0,
            create_difficulty: 2,
            rebinding_action: None,
            status_message: String::new(),
            error_message: String::new(),
            cursor_px: [0.0, 0.0],
            local_terms_accepted: false,
            singleplayer_server_found: false,
            anim_time: 0.0,
            has_real_logo: false,
            has_real_buttons: false,
            has_real_sliders: false,
            has_real_font: false,
            has_real_ping: false,
            has_client_jar: false,
            active_slider: None,
        }
    }
}

impl MenuState {
    pub fn gamemode_str(&self) -> &'static str {
        if self.create_gamemode == 0 {
            "survival"
        } else {
            "creative"
        }
    }

    pub fn difficulty_str(&self) -> &'static str {
        match self.create_difficulty {
            0 => "peaceful",
            1 => "easy",
            2 => "normal",
            _ => "hard",
        }
    }

    pub fn gamemode_display(&self) -> &'static str {
        if self.create_gamemode == 0 {
            "Survival"
        } else {
            "Creative"
        }
    }

    pub fn difficulty_display(&self) -> &'static str {
        match self.create_difficulty {
            0 => "Peaceful",
            1 => "Easy",
            2 => "Normal",
            _ => "Hard",
        }
    }
}

/// Interactive button/row actions produced by clicking anywhere on a menu screen.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MenuHitAction {
    // Title
    OpenSingleplayer,
    AcceptLocalTerms,
    OpenMultiplayer,
    OpenOptionsFromTitle,
    QuitGame,

    // Singleplayer
    SelectWorld(usize),
    PlaySelectedWorld,
    OpenCreateWorld,
    DeleteSelectedWorld,
    BackToTitle,

    // Create World
    FocusField(usize),
    ToggleCreateGamemode,
    CycleCreateDifficulty,
    ConfirmCreateWorld,
    CancelCreateWorld,

    // Multiplayer
    SelectServer(usize),
    JoinSelectedServer,
    OpenDirectConnect,
    OpenAddServer,
    OpenEditServer,
    DeleteSelectedServer,
    RefreshServers,

    // Add / Edit Server & Direct Connect
    ConfirmSaveServer,
    CancelAddServer,
    ConfirmDirectConnect,
    CancelDirectConnect,

    // Options
    SelectOptionsTab(OptionsTab),
    AdjustRenderDistance(i8),
    AdjustFov(i8),
    CycleGuiScale,
    ToggleVsync,
    CycleMaxFps,
    AdjustAudioSlider(usize, i8),
    AdjustMouseSensitivity(i8),
    StartRebindKey(KeyAction),
    ResetKeybinds,
    OptionsDone,

    // Connecting
    CancelConnecting,

    // Pause menu clickable actions
    PauseResume,
    PauseOptions,
    PauseToggleMode,
    PauseDisconnectToTitle,
    PauseQuit,
}

#[derive(Debug, Clone)]
pub struct UiButton {
    /// Physical-pixel rect `[x, y, w, h]`.
    pub rect: [f32; 4],
    pub label: String,
    pub action: MenuHitAction,
    pub enabled: bool,
    pub accent: bool,
}

/// Computes classic Minecraft integer GUI scale factor for physical screen size `(sw, sh)`.
/// At `1280x720`, default returns `2.0` (`640x360` crisp logical canvas — matching MC Java feel).
pub fn menu_gui_scale(sw: f32, sh: f32, user_scale: u8) -> f32 {
    let mut max_s = 1u32;
    while max_s < 4 && (sw / ((max_s + 1) as f32)) >= 320.0 && (sh / ((max_s + 1) as f32)) >= 240.0
    {
        max_s += 1;
    }
    let chosen = if user_scale == 0 {
        // Default Auto: prefer 2x at 720p, 3x at 1080p, 4x at 1440p+
        if sh >= 1400.0 {
            4
        } else if sh >= 980.0 {
            3
        } else if sh >= 640.0 {
            2
        } else {
            1
        }
    } else {
        u32::from(user_scale)
    };
    chosen.clamp(1, max_s) as f32
}

/// Returns `(header_height_px, footer_y_px)` for classic Minecraft dirt-background sub-screens.
pub fn menu_band_bounds_px(sw: f32, sh: f32, m: &MenuState) -> (f32, f32) {
    let s = menu_gui_scale(sw, sh, m.options.gui_scale);
    match m.screen {
        AppScreen::Multiplayer => (32.0 * s, sh - 64.0 * s),
        AppScreen::Singleplayer => (32.0 * s, sh - 44.0 * s),
        AppScreen::Options { .. } => (46.0 * s, sh - 36.0 * s),
        _ => (32.0 * s, sh - 36.0 * s),
    }
}

fn point_in_rect(p: [f32; 2], r: [f32; 4]) -> bool {
    p[0] >= r[0] && p[0] <= r[0] + r[2] && p[1] >= r[1] && p[1] <= r[1] + r[3]
}

fn draw_mc_button_labeled(
    out: &mut Vec<UiVertex>,
    screen: (f32, f32),
    b: &UiButton,
    cursor: [f32; 2],
    u: f32,
    skip: (bool, bool),
) {
    let (sw, sh) = screen;
    let (skip_bevel, skip_label) = skip;
    let hovered = b.enabled && point_in_rect(cursor, b.rect);
    if !skip_bevel {
        push_mc_button_px(out, (sw, sh), b.rect, u, b.enabled, hovered, b.accent);
    }
    if b.label.is_empty() || skip_label {
        return;
    }
    let text_col = if !b.enabled {
        [160, 160, 160, 255]
    } else if hovered {
        [255, 255, 160, 255]
    } else {
        [224, 224, 224, 255]
    };
    let [x, y, w, h] = b.rect;
    let ty = (y + (h - 7.0 * u) * 0.5).floor();
    push_text_centered_px(out, (sw, sh), x + w * 0.5, ty, u, &b.label, text_col);
}

fn draw_mc_text_field(
    out: &mut Vec<UiVertex>,
    screen: (f32, f32),
    rect: [f32; 4],
    label: &str,
    value: &str,
    focused: bool,
    style: (f32, f32),
) {
    let (sw, sh) = screen;
    let (u, anim) = style;
    let [x, y, w, h] = rect;
    push_text_px(
        out,
        (sw, sh),
        (x, y - 12.0 * u),
        u,
        label,
        [160, 160, 160, 255],
    );
    let border = if focused {
        [255, 255, 255, 255]
    } else {
        [160, 160, 160, 255]
    };
    push_rect_px(out, sw, sh, [x, y, w, h], border);
    push_rect_px(
        out,
        sw,
        sh,
        [x + u, y + u, w - 2.0 * u, h - 2.0 * u],
        [0, 0, 0, 255],
    );
    let blink_on = (anim * 2.0).rem_euclid(1.0) < 0.55;
    let mut disp = value.to_string();
    let max_w = (w - 10.0 * u).max(20.0);
    while !disp.is_empty() && measure_text_px(u, &disp) > max_w {
        disp.remove(0);
    }
    if focused && blink_on {
        disp.push('_');
    }
    push_text_px(
        out,
        (sw, sh),
        (x + 4.0 * u, y + (h - 7.0 * u) * 0.5),
        u,
        &disp,
        [224, 224, 224, 255],
    );
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MenuSliderKind {
    RenderDistance,
    Fov,
    Audio(usize),
    MouseSensitivity,
}

#[derive(Debug, Clone)]
pub struct UiSlider {
    /// Physical-pixel rect `[x, y, w, h]`.
    pub rect: [f32; 4],
    pub label: String,
    pub ratio: f32,
    pub kind: MenuSliderKind,
}

/// Collects Options screen sliders using a single layout shared by fallback and runtime sprites.
pub fn collect_menu_sliders(sw: f32, sh: f32, m: &MenuState) -> Vec<UiSlider> {
    let AppScreen::Options { tab, .. } = m.screen else {
        return Vec::new();
    };
    let u = menu_gui_scale(sw, sh, m.options.gui_scale);
    let cx = (sw * 0.5).floor();
    let (header_h, _footer_y) = menu_band_bounds_px(sw, sh, m);
    let pw = (310.0 * u).min(sw - 16.0 * u);
    let px = (cx - pw * 0.5).floor();
    let col_w = ((pw - 8.0 * u) * 0.5).floor();
    let rx = px + col_w + 8.0 * u;
    let y0 = header_h + 14.0 * u;
    let mut sliders = Vec::new();

    match tab {
        OptionsTab::Video => {
            let row_step = 26.0 * u;
            let rd_ratio = ((m.options.render_distance.clamp(2, 16) as f32) - 2.0) / 14.0;
            sliders.push(UiSlider {
                rect: [rx + 22.0 * u, y0, col_w - 44.0 * u, 20.0 * u],
                label: format!("{} chunks", m.options.render_distance),
                ratio: rd_ratio,
                kind: MenuSliderKind::RenderDistance,
            });
            let fov_ratio = (m.options.fov_deg.clamp(50.0, 110.0) - 50.0) / 60.0;
            sliders.push(UiSlider {
                rect: [rx + 22.0 * u, y0 + row_step, col_w - 44.0 * u, 20.0 * u],
                label: format!("{:.0}", m.options.fov_deg),
                ratio: fov_ratio,
                kind: MenuSliderKind::Fov,
            });
        }
        OptionsTab::Audio => {
            let row_step = 24.0 * u;
            for (idx, (lbl, _k)) in AudioOptions::SLIDER_LABELS.iter().enumerate() {
                let col = idx % 2;
                let row = idx / 2;
                let lx = px + (col as f32) * (col_w + 8.0 * u);
                let ry = y0 + (row as f32) * row_step;
                let pct = m.options.audio.get_slider(idx);
                sliders.push(UiSlider {
                    rect: [lx + 20.0 * u, ry, col_w - 40.0 * u, 20.0 * u],
                    label: format!(
                        "{}: {}%",
                        lbl.split_whitespace().next().unwrap_or(lbl),
                        (pct * 100.0).round() as u32
                    ),
                    ratio: pct,
                    kind: MenuSliderKind::Audio(idx),
                });
            }
        }
        OptionsTab::Controls => {
            let sens = m.options.mouse_sensitivity.clamp(0.0, 2.0);
            sliders.push(UiSlider {
                rect: [px + 20.0 * u, y0, pw - 40.0 * u, 20.0 * u],
                label: format!("Sensitivity: {}%", (sens * 100.0).round() as u32),
                ratio: sens * 0.5,
                kind: MenuSliderKind::MouseSensitivity,
            });
        }
    }
    sliders
}

/// Computes normalized `[0.0, 1.0]` ratio for cursor X across `slider.rect` accounting for thumb width.
pub fn slider_ratio_from_cursor(rect: [f32; 4], cursor_x: f32, u: f32) -> f32 {
    let thumb_w = (8.0 * u).min(rect[2] * 0.5);
    let span = (rect[2] - thumb_w).max(1.0);
    ((cursor_x - (rect[0] + thumb_w * 0.5)) / span).clamp(0.0, 1.0)
}

/// Hit-tests all Options sliders and returns `(kind, clamped_ratio)` if clicked.
pub fn hit_test_menu_slider(
    sw: f32,
    sh: f32,
    m: &MenuState,
    cursor: [f32; 2],
) -> Option<(MenuSliderKind, f32)> {
    let u = menu_gui_scale(sw, sh, m.options.gui_scale);
    for slider in collect_menu_sliders(sw, sh, m) {
        if point_in_rect(cursor, slider.rect) {
            let ratio = slider_ratio_from_cursor(slider.rect, cursor[0], u);
            return Some((slider.kind, ratio));
        }
    }
    None
}

/// Applies a normalized `[0.0, 1.0]` slider ratio to `m.options` and returns whether live camera/render options need refresh.
pub fn apply_menu_slider(m: &mut MenuState, kind: MenuSliderKind, ratio: f32) -> bool {
    let r = ratio.clamp(0.0, 1.0);
    match kind {
        MenuSliderKind::RenderDistance => {
            m.options.render_distance = (2.0 + r * 14.0).round().clamp(2.0, 16.0) as u8;
            true
        }
        MenuSliderKind::Fov => {
            m.options.fov_deg = (50.0 + r * 60.0).round().clamp(50.0, 110.0);
            true
        }
        MenuSliderKind::Audio(idx) => {
            let cur = m.options.audio.get_slider(idx);
            let snapped = (r * 100.0).round() / 100.0;
            m.options.audio.adjust_slider(idx, snapped - cur);
            false
        }
        MenuSliderKind::MouseSensitivity => {
            m.options.mouse_sensitivity = (r * 40.0).round().clamp(2.0, 40.0) / 20.0;
            false
        }
    }
}

fn draw_mc_slider(
    out: &mut Vec<UiVertex>,
    screen: (f32, f32),
    slider: &UiSlider,
    hovered: bool,
    u: f32,
    skip_label: bool,
) {
    let (sw, sh) = screen;
    let [x, y, w, h] = slider.rect;
    let border = if hovered {
        [255, 255, 255, 255]
    } else {
        [0, 0, 0, 255]
    };
    push_rect_px(out, sw, sh, [x, y, w, h], border);
    push_rect_px(
        out,
        sw,
        sh,
        [x + u, y + u, w - 2.0 * u, h - 2.0 * u],
        if hovered {
            [56, 56, 60, 255]
        } else {
            [44, 44, 44, 255]
        },
    );
    let thumb_w = 8.0 * u;
    let clamped = slider.ratio.clamp(0.0, 1.0);
    let tx = x + ((w - thumb_w) * clamped).floor();
    push_rect_px(out, sw, sh, [tx, y, thumb_w, h], border);
    push_rect_px(
        out,
        sw,
        sh,
        [tx + u, y + u, thumb_w - 2.0 * u, h - 2.0 * u],
        if hovered {
            [144, 144, 152, 255]
        } else {
            [124, 124, 124, 255]
        },
    );
    push_rect_px(
        out,
        sw,
        sh,
        [tx + u, y + u, thumb_w - 2.0 * u, u],
        [196, 196, 196, 255],
    );
    push_rect_px(
        out,
        sw,
        sh,
        [tx + u, y + h - 2.0 * u, thumb_w - 2.0 * u, u],
        [72, 72, 72, 255],
    );
    if !skip_label {
        push_text_centered_px(
            out,
            (sw, sh),
            x + w * 0.5,
            (y + (h - 7.0 * u) * 0.5).floor(),
            u,
            &slider.label,
            if hovered {
                [255, 255, 160, 255]
            } else {
                [224, 224, 224, 255]
            },
        );
    }
}

/// Clean-room blocky 3D-extruded Minecraft-style title emblem (`SOLARA`) used ONLY when no
/// player-owned `minecraft.png` is present locally.
fn draw_solara_block_title(out: &mut Vec<UiVertex>, sw: f32, sh: f32, cx: f32, top_y: f32, u: f32) {
    const GLYPHS: &[(char, [&str; 7])] = &[
        (
            'S',
            [
                " ####", "##  #", "###  ", " ####", "   ##", "#  ##", "#### ",
            ],
        ),
        (
            'O',
            [
                " ### ", "## ##", "## ##", "## ##", "## ##", "## ##", " ### ",
            ],
        ),
        (
            'L',
            [
                "##   ", "##   ", "##   ", "##   ", "##   ", "##   ", "#####",
            ],
        ),
        (
            'A',
            [
                " ### ", "## ##", "## ##", "#####", "## ##", "## ##", "## ##",
            ],
        ),
        (
            'R',
            [
                "#### ", "## ##", "## ##", "#### ", "## # ", "## ##", "## ##",
            ],
        ),
    ];

    let p = 5.0 * u;
    let left = cx - 17.5 * p;
    for layer in 0..3 {
        for (i, ch) in "SOLARA".chars().enumerate() {
            let Some((_, rows)) = GLYPHS.iter().find(|(key, _)| *key == ch) else {
                continue;
            };
            for (row, pattern) in rows.iter().enumerate() {
                for (j, bit) in pattern.bytes().enumerate() {
                    if bit != b'#' {
                        continue;
                    }
                    let x = left + (i * 6 + j) as f32 * p;
                    let y = top_y + row as f32 * p;
                    let (rect, col) = match layer {
                        0 => ([x - u, y - u, p + 2.0 * u, p + 6.0 * u], [0, 0, 0, 255]),
                        1 => ([x, y, p, p + 4.0 * u], [68, 68, 68, 255]),
                        _ => {
                            let shade = 228u8.saturating_sub((row as u8) * 14);
                            ([x, y, p, p], [shade, shade, shade, 255])
                        }
                    };
                    push_rect_px(out, sw, sh, rect, col);
                }
            }
        }
    }
}

fn title_button_origin(sw: f32, sh: f32, u: f32) -> [f32; 4] {
    // Classic Minecraft Java TitleScreen proportions: 200x20 centered button stack at ~42% height.
    let bw = 200.0 * u;
    let bh = 20.0 * u;
    let bx = ((sw - bw) * 0.5).floor();
    let by = (sh * 0.42).floor().max(96.0 * u);
    [bx, by, bw, bh]
}

fn fit(text: &str, width: f32, u: f32) -> String {
    let mut line = String::new();
    let mut used = 0.;
    for c in text.chars().filter(|c| !c.is_control()) {
        used += (f32::from(crate::font::glyph_mc_8px(c).1) + 1.) * u;
        if used > width {
            while !line.is_empty() && measure_text_px(u, &line) + measure_text_px(u, "...") > width
            {
                line.pop();
            }
            line.push_str("...");
            break;
        }
        line.push(c);
    }
    line
}

pub fn collect_menu_buttons(sw: f32, sh: f32, m: &MenuState) -> Vec<UiButton> {
    let u = menu_gui_scale(sw, sh, m.options.gui_scale);
    let cx = (sw * 0.5).floor();
    let cy = (sh * 0.5).floor();
    let mut btns = Vec::new();

    match m.screen {
        AppScreen::Title => {
            // Classic Minecraft Java Edition button layout (200x20 logical, 98x20 split bottom row)
            let [bx, by, bw, bh] = title_button_origin(sw, sh, u);
            let gap = 4.0 * u;
            btns.push(UiButton {
                rect: [bx, by, bw, bh],
                label: "Singleplayer".into(),
                action: MenuHitAction::OpenSingleplayer,
                enabled: true,
                accent: false,
            });
            btns.push(UiButton {
                rect: [bx, by + bh + gap, bw, bh],
                label: "Multiplayer".into(),
                action: MenuHitAction::OpenMultiplayer,
                enabled: true,
                accent: false,
            });
            let half_w = 98.0 * u;
            let row3_y = by + 2.0 * (bh + gap) + 12.0 * u;
            btns.push(UiButton {
                rect: [bx, row3_y, half_w, bh],
                label: "Options...".into(),
                action: MenuHitAction::OpenOptionsFromTitle,
                enabled: true,
                accent: false,
            });
            btns.push(UiButton {
                rect: [bx + bw - half_w, row3_y, half_w, bh],
                label: "Quit Game".into(),
                action: MenuHitAction::QuitGame,
                enabled: true,
                accent: false,
            });
        }
        AppScreen::LocalTerms => {
            for (i, label, action) in [
                (0., "I agree", MenuHitAction::AcceptLocalTerms),
                (1., "Back", MenuHitAction::BackToTitle),
            ] {
                btns.push(UiButton {
                    rect: [cx + (-106. + i * 110.) * u, cy + 22. * u, 102. * u, 21. * u],
                    label: label.into(),
                    action,
                    enabled: true,
                    accent: i == 0.,
                });
            }
        }
        AppScreen::Singleplayer => {
            let (header_h, footer_y) = menu_band_bounds_px(sw, sh, m);
            let pw = (280.0 * u).min(sw - 16.0 * u);
            let px = (cx - pw * 0.5).floor();
            let row_h = 36.0 * u;
            let list_y = header_h + 6.0 * u;
            for (idx, _w) in m.worlds.iter().take(7).enumerate() {
                let ry = list_y + (idx as f32) * (row_h + 2.0 * u);
                if ry + row_h > footer_y {
                    break;
                }
                btns.push(UiButton {
                    rect: [px, ry, pw, row_h],
                    label: String::new(),
                    action: MenuHitAction::SelectWorld(idx),
                    enabled: true,
                    accent: false,
                });
            }
            let by = footer_y + 12.0 * u;
            let bh = 20.0 * u;
            let b_gap = 6.0 * u;
            let b_total = (308.0 * u).min(sw - 16.0 * u);
            let bx = (cx - b_total * 0.5).floor();
            let bw = ((b_total - 3.0 * b_gap) / 4.0).floor();
            btns.push(UiButton {
                rect: [bx, by, bw, bh],
                label: "Play".into(),
                action: MenuHitAction::PlaySelectedWorld,
                enabled: m.selected_world.is_some(),
                accent: false,
            });
            btns.push(UiButton {
                rect: [bx + bw + b_gap, by, bw, bh],
                label: "Create New".into(),
                action: MenuHitAction::OpenCreateWorld,
                enabled: true,
                accent: false,
            });
            btns.push(UiButton {
                rect: [bx + 2.0 * (bw + b_gap), by, bw, bh],
                label: "Delete".into(),
                action: MenuHitAction::DeleteSelectedWorld,
                enabled: m.selected_world.is_some(),
                accent: false,
            });
            btns.push(UiButton {
                rect: [bx + 3.0 * (bw + b_gap), by, bw, bh],
                label: "Cancel".into(),
                action: MenuHitAction::BackToTitle,
                enabled: true,
                accent: false,
            });
        }
        AppScreen::CreateWorld => {
            let bw = (200.0 * u).min(sw - 24.0 * u);
            let bx = (cx - bw * 0.5).floor();
            let py = (cy - 68.0 * u).max(40.0 * u);
            let bh = 20.0 * u;
            btns.push(UiButton {
                rect: [bx, py + 12.0 * u, bw, bh],
                label: String::new(),
                action: MenuHitAction::FocusField(0),
                enabled: true,
                accent: false,
            });
            btns.push(UiButton {
                rect: [bx, py + 52.0 * u, bw, bh],
                label: String::new(),
                action: MenuHitAction::FocusField(1),
                enabled: true,
                accent: false,
            });
            let hw = (bw - 6.0 * u) * 0.5;
            btns.push(UiButton {
                rect: [bx, py + 84.0 * u, hw, bh],
                label: format!("Mode: {}", m.gamemode_display()),
                action: MenuHitAction::ToggleCreateGamemode,
                enabled: true,
                accent: false,
            });
            btns.push(UiButton {
                rect: [bx + hw + 6.0 * u, py + 84.0 * u, hw, bh],
                label: format!("Level: {}", m.difficulty_display()),
                action: MenuHitAction::CycleCreateDifficulty,
                enabled: true,
                accent: false,
            });
            let row3_y = py + 122.0 * u;
            btns.push(UiButton {
                rect: [bx, row3_y, hw, bh],
                label: "Create World".into(),
                action: MenuHitAction::ConfirmCreateWorld,
                enabled: true,
                accent: false,
            });
            btns.push(UiButton {
                rect: [bx + hw + 6.0 * u, row3_y, hw, bh],
                label: "Cancel".into(),
                action: MenuHitAction::CancelCreateWorld,
                enabled: true,
                accent: false,
            });
        }
        AppScreen::Multiplayer => {
            let (header_h, footer_y) = menu_band_bounds_px(sw, sh, m);
            let pw = (305.0 * u).min(sw - 16.0 * u);
            let px = (cx - pw * 0.5).floor();
            let row_h = 36.0 * u;
            let list_y = header_h + 6.0 * u;
            for (idx, _s) in m.servers.iter().take(7).enumerate() {
                let ry = list_y + (idx as f32) * (row_h + 2.0 * u);
                if ry + row_h > footer_y {
                    break;
                }
                btns.push(UiButton {
                    rect: [px, ry, pw, row_h],
                    label: String::new(),
                    action: MenuHitAction::SelectServer(idx),
                    enabled: true,
                    accent: false,
                });
            }
            let by1 = footer_y + 10.0 * u;
            let by2 = by1 + 24.0 * u;
            let bh = 20.0 * u;
            let b_gap = 6.0 * u;
            let b_total = (308.0 * u).min(sw - 16.0 * u);
            let bx = (cx - b_total * 0.5).floor();
            let w3 = ((b_total - 2.0 * b_gap) / 3.0).floor();
            btns.push(UiButton {
                rect: [bx, by1, w3, bh],
                label: "Join Server".into(),
                action: MenuHitAction::JoinSelectedServer,
                enabled: m.selected_server.is_some(),
                accent: false,
            });
            btns.push(UiButton {
                rect: [bx + w3 + b_gap, by1, w3, bh],
                label: "Direct Connection".into(),
                action: MenuHitAction::OpenDirectConnect,
                enabled: true,
                accent: false,
            });
            btns.push(UiButton {
                rect: [bx + 2.0 * (w3 + b_gap), by1, w3, bh],
                label: "Add Server".into(),
                action: MenuHitAction::OpenAddServer,
                enabled: true,
                accent: false,
            });
            let w4 = ((b_total - 3.0 * b_gap) / 4.0).floor();
            btns.push(UiButton {
                rect: [bx, by2, w4, bh],
                label: "Edit".into(),
                action: MenuHitAction::OpenEditServer,
                enabled: m.selected_server.is_some(),
                accent: false,
            });
            btns.push(UiButton {
                rect: [bx + w4 + b_gap, by2, w4, bh],
                label: "Delete".into(),
                action: MenuHitAction::DeleteSelectedServer,
                enabled: m.selected_server.is_some(),
                accent: false,
            });
            btns.push(UiButton {
                rect: [bx + 2.0 * (w4 + b_gap), by2, w4, bh],
                label: "Refresh".into(),
                action: MenuHitAction::RefreshServers,
                enabled: true,
                accent: false,
            });
            btns.push(UiButton {
                rect: [bx + 3.0 * (w4 + b_gap), by2, w4, bh],
                label: "Cancel".into(),
                action: MenuHitAction::BackToTitle,
                enabled: true,
                accent: false,
            });
        }
        AppScreen::AddServer { .. } => {
            let bw = (200.0 * u).min(sw - 24.0 * u);
            let bx = (cx - bw * 0.5).floor();
            let py = (cy - 54.0 * u).max(40.0 * u);
            let bh = 20.0 * u;
            btns.push(UiButton {
                rect: [bx, py + 12.0 * u, bw, bh],
                label: String::new(),
                action: MenuHitAction::FocusField(0),
                enabled: true,
                accent: false,
            });
            btns.push(UiButton {
                rect: [bx, py + 52.0 * u, bw, bh],
                label: String::new(),
                action: MenuHitAction::FocusField(1),
                enabled: true,
                accent: false,
            });
            let hw = (bw - 6.0 * u) * 0.5;
            btns.push(UiButton {
                rect: [bx, py + 92.0 * u, hw, bh],
                label: "Done".into(),
                action: MenuHitAction::ConfirmSaveServer,
                enabled: true,
                accent: false,
            });
            btns.push(UiButton {
                rect: [bx + hw + 6.0 * u, py + 92.0 * u, hw, bh],
                label: "Cancel".into(),
                action: MenuHitAction::CancelAddServer,
                enabled: true,
                accent: false,
            });
        }
        AppScreen::DirectConnect => {
            let bw = (200.0 * u).min(sw - 24.0 * u);
            let bx = (cx - bw * 0.5).floor();
            let py = (cy - 36.0 * u).max(40.0 * u);
            let bh = 20.0 * u;
            btns.push(UiButton {
                rect: [bx, py + 12.0 * u, bw, bh],
                label: String::new(),
                action: MenuHitAction::FocusField(0),
                enabled: true,
                accent: false,
            });
            let hw = (bw - 6.0 * u) * 0.5;
            btns.push(UiButton {
                rect: [bx, py + 52.0 * u, hw, bh],
                label: "Join Server".into(),
                action: MenuHitAction::ConfirmDirectConnect,
                enabled: true,
                accent: false,
            });
            btns.push(UiButton {
                rect: [bx + hw + 6.0 * u, py + 52.0 * u, hw, bh],
                label: "Cancel".into(),
                action: MenuHitAction::CancelDirectConnect,
                enabled: true,
                accent: false,
            });
        }
        AppScreen::Options { tab, .. } => {
            let (header_h, footer_y) = menu_band_bounds_px(sw, sh, m);
            let pw = (310.0 * u).min(sw - 16.0 * u);
            let px = (cx - pw * 0.5).floor();
            let gap = 6.0 * u;
            let tw = ((pw - 2.0 * gap) / 3.0).floor();
            let tab_y = 22.0 * u;
            let bh = 20.0 * u;
            for (i, (lbl, t)) in [
                ("Video Settings", OptionsTab::Video),
                ("Music & Sounds", OptionsTab::Audio),
                ("Controls", OptionsTab::Controls),
            ]
            .iter()
            .enumerate()
            {
                btns.push(UiButton {
                    rect: [px + (i as f32) * (tw + gap), tab_y, tw, bh],
                    label: (*lbl).into(),
                    action: MenuHitAction::SelectOptionsTab(*t),
                    enabled: true,
                    accent: *t == tab,
                });
            }

            let y0 = header_h + 14.0 * u;
            match tab {
                OptionsTab::Video => {
                    let row_step = 26.0 * u;
                    let col_w = ((pw - 8.0 * u) * 0.5).floor();
                    let rx = px + col_w + 8.0 * u;
                    // Render Distance [-][+]
                    btns.push(UiButton {
                        rect: [rx, y0, 20.0 * u, bh],
                        label: "-".into(),
                        action: MenuHitAction::AdjustRenderDistance(-1),
                        enabled: m.options.render_distance > 2,
                        accent: false,
                    });
                    btns.push(UiButton {
                        rect: [rx + col_w - 20.0 * u, y0, 20.0 * u, bh],
                        label: "+".into(),
                        action: MenuHitAction::AdjustRenderDistance(1),
                        enabled: m.options.render_distance < 16,
                        accent: false,
                    });
                    // FOV [-][+]
                    btns.push(UiButton {
                        rect: [rx, y0 + row_step, 20.0 * u, bh],
                        label: "-".into(),
                        action: MenuHitAction::AdjustFov(-5),
                        enabled: m.options.fov_deg > 50.0,
                        accent: false,
                    });
                    btns.push(UiButton {
                        rect: [rx + col_w - 20.0 * u, y0 + row_step, 20.0 * u, bh],
                        label: "+".into(),
                        action: MenuHitAction::AdjustFov(5),
                        enabled: m.options.fov_deg < 110.0,
                        accent: false,
                    });
                    // GUI Scale
                    let gui_lbl = if m.options.gui_scale == 0 {
                        "GUI Scale: Auto".into()
                    } else {
                        format!("GUI Scale: {}", m.options.gui_scale)
                    };
                    btns.push(UiButton {
                        rect: [px, y0 + 2.0 * row_step, col_w, bh],
                        label: gui_lbl,
                        action: MenuHitAction::CycleGuiScale,
                        enabled: true,
                        accent: false,
                    });
                    // VSync
                    btns.push(UiButton {
                        rect: [rx, y0 + 2.0 * row_step, col_w, bh],
                        label: format!("VSync: {}", if m.options.vsync { "ON" } else { "OFF" }),
                        action: MenuHitAction::ToggleVsync,
                        enabled: true,
                        accent: false,
                    });
                    // Max Framerate
                    let fps_lbl = if m.options.max_fps >= 260 {
                        "Max Framerate: Unlimited".to_string()
                    } else {
                        format!("Max Framerate: {} fps", m.options.max_fps)
                    };
                    btns.push(UiButton {
                        rect: [px, y0 + 3.0 * row_step, col_w, bh],
                        label: fps_lbl,
                        action: MenuHitAction::CycleMaxFps,
                        enabled: true,
                        accent: false,
                    });
                }
                OptionsTab::Audio => {
                    let row_step = 24.0 * u;
                    let col_w = ((pw - 8.0 * u) * 0.5).floor();
                    for (idx, _lbl) in AudioOptions::SLIDER_LABELS.iter().enumerate() {
                        let col = idx % 2;
                        let row = idx / 2;
                        let lx = px + (col as f32) * (col_w + 8.0 * u);
                        let ry = y0 + (row as f32) * row_step;
                        btns.push(UiButton {
                            rect: [lx, ry, 18.0 * u, bh],
                            label: "-".into(),
                            action: MenuHitAction::AdjustAudioSlider(idx, -1),
                            enabled: true,
                            accent: false,
                        });
                        btns.push(UiButton {
                            rect: [lx + col_w - 18.0 * u, ry, 18.0 * u, bh],
                            label: "+".into(),
                            action: MenuHitAction::AdjustAudioSlider(idx, 1),
                            enabled: true,
                            accent: false,
                        });
                    }
                }
                OptionsTab::Controls => {
                    let row_step = 22.0 * u;
                    let col_w = ((pw - 8.0 * u) * 0.5).floor();
                    btns.push(UiButton {
                        rect: [px, y0, 18.0 * u, bh],
                        label: "-".into(),
                        action: MenuHitAction::AdjustMouseSensitivity(-1),
                        enabled: true,
                        accent: false,
                    });
                    btns.push(UiButton {
                        rect: [px + pw - 18.0 * u, y0, 18.0 * u, bh],
                        label: "+".into(),
                        action: MenuHitAction::AdjustMouseSensitivity(1),
                        enabled: true,
                        accent: false,
                    });
                    for (idx, &action) in KeyAction::ALL.iter().enumerate() {
                        let col = idx % 2;
                        let row = idx / 2;
                        let bx = px + (col as f32) * (col_w + 8.0 * u) + col_w - 58.0 * u;
                        let by = y0 + 26.0 * u + (row as f32) * row_step;
                        let is_rebinding = m.rebinding_action == Some(action);
                        let lbl = if is_rebinding {
                            "> Key <".into()
                        } else {
                            KeyBindings::short_label(m.options.keybinds.get(action))
                        };
                        btns.push(UiButton {
                            rect: [bx, by, 58.0 * u, 18.0 * u],
                            label: lbl,
                            action: MenuHitAction::StartRebindKey(action),
                            enabled: true,
                            accent: is_rebinding,
                        });
                    }
                    btns.push(UiButton {
                        rect: [px, footer_y + 8.0 * u, 108.0 * u, bh],
                        label: "Reset Keys".into(),
                        action: MenuHitAction::ResetKeybinds,
                        enabled: true,
                        accent: false,
                    });
                }
            }

            let done_w = 140.0 * u;
            let done_x = if tab == OptionsTab::Controls {
                px + pw - done_w
            } else {
                (cx - done_w * 0.5).floor()
            };
            btns.push(UiButton {
                rect: [done_x, footer_y + 8.0 * u, done_w, bh],
                label: "Done".into(),
                action: MenuHitAction::OptionsDone,
                enabled: true,
                accent: false,
            });
        }
        AppScreen::Connecting => {
            btns.push(UiButton {
                rect: [(cx - 100.0 * u).floor(), cy + 28.0 * u, 200.0 * u, 20.0 * u],
                label: "Cancel".into(),
                action: MenuHitAction::CancelConnecting,
                enabled: true,
                accent: false,
            });
        }
        AppScreen::InGame => {}
    }

    for b in &mut btns {
        b.accent |= matches!(
            b.action,
            MenuHitAction::ConfirmCreateWorld
                | MenuHitAction::JoinSelectedServer
                | MenuHitAction::OptionsDone
                | MenuHitAction::PlaySelectedWorld
        ) || (m.worlds.is_empty() && b.action == MenuHitAction::OpenCreateWorld);
    }
    btns
}

/// Hit-tests clickable buttons inside the in-game `ESC` Pause Menu overlay (classic MC Game Menu).
pub fn hit_test_pause_menu(sw: f32, sh: f32, px: [f32; 2]) -> Option<MenuHitAction> {
    let u = menu_gui_scale(sw, sh, 0);
    let cx = (sw * 0.5).floor();
    let cy = (sh * 0.5).floor();
    let bw = 204.0 * u;
    let bh = 20.0 * u;
    let gap = 4.0 * u;
    let bx = (cx - bw * 0.5).floor();
    let y0 = (cy - 48.0 * u).floor();
    let rects = [
        ([bx, y0, bw, bh], MenuHitAction::PauseResume),
        ([bx, y0 + (bh + gap), bw, bh], MenuHitAction::PauseOptions),
        (
            [bx, y0 + 2.0 * (bh + gap), bw, bh],
            MenuHitAction::PauseToggleMode,
        ),
        (
            [bx, y0 + 3.0 * (bh + gap), bw, bh],
            MenuHitAction::PauseDisconnectToTitle,
        ),
        (
            [bx, y0 + 4.0 * (bh + gap), bw, bh],
            MenuHitAction::PauseQuit,
        ),
    ];
    for (r, action) in rects {
        if point_in_rect(px, r) {
            return Some(action);
        }
    }
    None
}

/// Hit-tests the active full-screen menu at physical pixel position `px`.
pub fn hit_test_menu(sw: f32, sh: f32, m: &MenuState, px: [f32; 2]) -> Option<MenuHitAction> {
    if m.screen == AppScreen::InGame {
        return None;
    }
    for b in collect_menu_buttons(sw, sh, m) {
        if b.enabled && point_in_rect(px, b.rect) {
            return Some(b.action);
        }
    }
    None
}

/// Builds 2D vertices for all full-screen menus (Title over live 3D panorama; sub-menus over tiled dirt).
pub fn build_menu_ui_vertices(sw: f32, sh: f32, m: &MenuState) -> Vec<UiVertex> {
    let mut out = Vec::with_capacity(6144);
    if m.screen == AppScreen::InGame {
        return out;
    }

    let u = menu_gui_scale(sw, sh, m.options.gui_scale);
    let cx = (sw * 0.5).floor();
    let cy = (sh * 0.5).floor();
    let buttons = collect_menu_buttons(sw, sh, m);

    match m.screen {
        AppScreen::Title => {
            // Live rotating Minecraft panorama_0..5.png cubemap OR 3D voxel panorama sits behind this pass.
            if !m.has_real_logo {
                let title_y = 30.0 * u;
                draw_solara_block_title(&mut out, sw, sh, cx, title_y, u);
                if !m.has_real_font {
                    let pulse = 1.0 + (m.anim_time * std::f32::consts::TAU).sin().abs() * 0.08;
                    crate::font::push_text_rotated_centered_px(
                        &mut out,
                        (sw, sh),
                        ((cx + 95.0 * u).min(sw - 78.0 * u), title_y + 39.0 * u),
                        u * pulse,
                        -0.349,
                        "Java 26.4.1!",
                        [255, 255, 0, 255],
                    );
                }
            }
            for b in &buttons {
                draw_mc_button_labeled(
                    &mut out,
                    (sw, sh),
                    b,
                    m.cursor_px,
                    u,
                    (
                        m.has_real_buttons && m.has_real_font,
                        m.has_real_buttons && m.has_real_font,
                    ),
                );
            }
            let footer_y = sh - 10.0 * u;
            push_text_px(
                &mut out,
                (sw, sh),
                (2.0 * u, footer_y),
                u,
                concat!("Solara ", env!("CARGO_PKG_VERSION"), " (MC 26.4.1)"),
                [255, 255, 255, 255],
            );
            push_text_right_px(
                &mut out,
                (sw, sh),
                sw - 2.0 * u,
                footer_y,
                u,
                "Not an official Minecraft product.",
                [255, 255, 255, 255],
            );
        }
        AppScreen::LocalTerms => {
            for (dy, label) in [
                (-49., "Singleplayer"),
                (-24., "Local worlds run a server on this device."),
                (-10., "Read and accept the Minecraft EULA"),
                (4., "https://aka.ms/MinecraftEULA"),
            ] {
                push_text_centered_px(
                    &mut out,
                    (sw, sh),
                    cx,
                    cy + dy * u,
                    u,
                    label,
                    if dy == 4. {
                        [114, 228, 191, 255]
                    } else {
                        [244, 246, 248, 255]
                    },
                );
            }
            for b in &buttons {
                draw_mc_button_labeled(
                    &mut out,
                    (sw, sh),
                    b,
                    m.cursor_px,
                    u,
                    (
                        m.has_real_buttons && m.has_real_font,
                        m.has_real_buttons && m.has_real_font,
                    ),
                );
            }
        }
        AppScreen::Singleplayer => {
            let (header_h, footer_y) = menu_band_bounds_px(sw, sh, m);
            let pw = (280.0 * u).min(sw - 16.0 * u);
            let px = (cx - pw * 0.5).floor();
            push_text_centered_px(
                &mut out,
                (sw, sh),
                cx,
                (header_h * 0.5 - 3.5 * u).floor(),
                u,
                "Select World",
                [255, 255, 255, 255],
            );

            if m.worlds.is_empty() {
                push_text_centered_px(
                    &mut out,
                    (sw, sh),
                    cx,
                    (header_h + footer_y) * 0.5 - 4.0 * u,
                    u,
                    "No worlds yet. Click Create New!",
                    [170, 170, 170, 255],
                );
            } else {
                let row_h = 36.0 * u;
                let list_y = header_h + 6.0 * u;
                for (idx, w) in m.worlds.iter().take(7).enumerate() {
                    let ry = list_y + (idx as f32) * (row_h + 2.0 * u);
                    if ry + row_h > footer_y {
                        break;
                    }
                    let sel = m.selected_world == Some(idx);
                    if sel {
                        push_rect_px(&mut out, sw, sh, [px, ry, pw, row_h], [255, 255, 255, 255]);
                        push_rect_px(
                            &mut out,
                            sw,
                            sh,
                            [px + u, ry + u, pw - 2.0 * u, row_h - 2.0 * u],
                            [0, 0, 0, 255],
                        );
                    }
                    push_mc_grass_icon_px(&mut out, (sw, sh), px + 3.0 * u, ry + 3.0 * u, 30.0 * u);
                    push_text_px(
                        &mut out,
                        (sw, sh),
                        (px + 37.0 * u, ry + 4.0 * u),
                        u,
                        &fit(&w.display_name, pw - 54. * u, u),
                        [255, 255, 255, 255],
                    );
                    let meta = format!(
                        "{} Mode, {}",
                        w.gamemode,
                        if w.seed.is_empty() {
                            "Random seed"
                        } else {
                            &w.seed
                        }
                    );
                    push_text_px(
                        &mut out,
                        (sw, sh),
                        (px + 37.0 * u, ry + 15.0 * u),
                        u,
                        &fit(&meta, pw - 54. * u, u),
                        [173, 195, 206, 255],
                    );
                    push_text_px(
                        &mut out,
                        (sw, sh),
                        (px + 37.0 * u, ry + 25.0 * u),
                        u,
                        &format!("Level: {}", w.difficulty),
                        [173, 195, 206, 255],
                    );
                }
            }
            for b in buttons.iter().filter(|b| !b.label.is_empty()) {
                draw_mc_button_labeled(
                    &mut out,
                    (sw, sh),
                    b,
                    m.cursor_px,
                    u,
                    (
                        m.has_real_buttons && m.has_real_font,
                        m.has_real_buttons && m.has_real_font,
                    ),
                );
            }
        }
        AppScreen::CreateWorld => {
            let bw = (200.0 * u).min(sw - 24.0 * u);
            let bx = (cx - bw * 0.5).floor();
            let py = (cy - 68.0 * u).max(40.0 * u);
            push_text_centered_px(
                &mut out,
                (sw, sh),
                cx,
                py - 30.0 * u,
                u,
                "Create New World",
                [255, 255, 255, 255],
            );
            draw_mc_text_field(
                &mut out,
                (sw, sh),
                [bx, py + 12.0 * u, bw, 20.0 * u],
                "World Name",
                &m.input_primary,
                m.active_field == 0,
                (u, m.anim_time),
            );
            draw_mc_text_field(
                &mut out,
                (sw, sh),
                [bx, py + 52.0 * u, bw, 20.0 * u],
                "Seed (optional)",
                &m.input_secondary,
                m.active_field == 1,
                (u, m.anim_time),
            );
            for b in buttons.iter().filter(|b| !b.label.is_empty()) {
                draw_mc_button_labeled(
                    &mut out,
                    (sw, sh),
                    b,
                    m.cursor_px,
                    u,
                    (
                        m.has_real_buttons && m.has_real_font,
                        m.has_real_buttons && m.has_real_font,
                    ),
                );
            }
        }
        AppScreen::Multiplayer => {
            let (header_h, footer_y) = menu_band_bounds_px(sw, sh, m);
            let pw = (305.0 * u).min(sw - 16.0 * u);
            let px = (cx - pw * 0.5).floor();
            push_text_centered_px(
                &mut out,
                (sw, sh),
                cx,
                (header_h * 0.5 - 3.5 * u).floor(),
                u,
                "Play Multiplayer",
                [255, 255, 255, 255],
            );

            if m.servers.is_empty() {
                push_text_centered_px(
                    &mut out,
                    (sw, sh),
                    cx,
                    (header_h + footer_y) * 0.5 - 4.0 * u,
                    u,
                    "No servers saved. Click Add Server!",
                    [170, 170, 170, 255],
                );
            } else {
                let row_h = 36.0 * u;
                let list_y = header_h + 6.0 * u;
                for (idx, s) in m.servers.iter().take(7).enumerate() {
                    let ry = list_y + (idx as f32) * (row_h + 2.0 * u);
                    if ry + row_h > footer_y {
                        break;
                    }
                    let sel = m.selected_server == Some(idx);
                    if sel {
                        push_rect_px(&mut out, sw, sh, [px, ry, pw, row_h], [255, 255, 255, 255]);
                        push_rect_px(
                            &mut out,
                            sw,
                            sh,
                            [px + u, ry + u, pw - 2.0 * u, row_h - 2.0 * u],
                            [0, 0, 0, 255],
                        );
                    }
                    push_mc_grass_icon_px(&mut out, (sw, sh), px + 3.0 * u, ry + 3.0 * u, 30.0 * u);
                    push_text_px(
                        &mut out,
                        (sw, sh),
                        (px + 37.0 * u, ry + 4.0 * u),
                        u,
                        &fit(&s.name, pw - 118. * u, u),
                        [255, 255, 255, 255],
                    );

                    let (sub, count_txt, ping_ms, sub_col) = match &s.ping {
                        ServerPingState::Unknown => {
                            (s.address.clone(), String::new(), None, [173, 195, 206, 255])
                        }
                        ServerPingState::Pinging => (
                            "Pinging...".to_string(),
                            String::new(),
                            None,
                            [170, 170, 170, 255],
                        ),
                        ServerPingState::Online {
                            motd,
                            players_online,
                            players_max,
                            latency_ms,
                            ..
                        } => (
                            if motd.is_empty() {
                                s.address.clone()
                            } else {
                                motd.chars().take(42).collect()
                            },
                            format!("{players_online}/{players_max}"),
                            Some(*latency_ms),
                            [148, 148, 148, 255],
                        ),
                        ServerPingState::Offline(err) => (
                            if err.to_lowercase().contains("refused") {
                                "Offline - connection refused".into()
                            } else {
                                format!("Offline - {err}")
                            },
                            String::new(),
                            None,
                            [255, 158, 134, 255],
                        ),
                    };
                    push_text_px(
                        &mut out,
                        (sw, sh),
                        (px + 37.0 * u, ry + 16.0 * u),
                        u,
                        &fit(&sub, pw - 54. * u, u),
                        sub_col,
                    );
                    if !m.has_real_ping {
                        push_mc_ping_bars_px(
                            &mut out,
                            (sw, sh),
                            px + pw - 14.0 * u,
                            ry + 3.0 * u,
                            u,
                            ping_ms,
                        );
                    }
                    if !count_txt.is_empty() {
                        push_text_right_px(
                            &mut out,
                            (sw, sh),
                            px + pw - 18.0 * u,
                            ry + 4.0 * u,
                            u,
                            &count_txt,
                            [170, 170, 170, 255],
                        );
                    }
                }
            }
            for b in buttons.iter().filter(|b| !b.label.is_empty()) {
                draw_mc_button_labeled(
                    &mut out,
                    (sw, sh),
                    b,
                    m.cursor_px,
                    u,
                    (
                        m.has_real_buttons && m.has_real_font,
                        m.has_real_buttons && m.has_real_font,
                    ),
                );
            }
        }
        AppScreen::AddServer { editing_idx } => {
            let bw = (200.0 * u).min(sw - 24.0 * u);
            let bx = (cx - bw * 0.5).floor();
            let py = (cy - 54.0 * u).max(40.0 * u);
            let title = if editing_idx.is_some() {
                "Edit Server Info"
            } else {
                "Add Server Info"
            };
            push_text_centered_px(
                &mut out,
                (sw, sh),
                cx,
                py - 30.0 * u,
                u,
                title,
                [255, 255, 255, 255],
            );
            draw_mc_text_field(
                &mut out,
                (sw, sh),
                [bx, py + 12.0 * u, bw, 20.0 * u],
                "Server Name",
                &m.input_primary,
                m.active_field == 0,
                (u, m.anim_time),
            );
            draw_mc_text_field(
                &mut out,
                (sw, sh),
                [bx, py + 52.0 * u, bw, 20.0 * u],
                "Server Address",
                &m.input_secondary,
                m.active_field == 1,
                (u, m.anim_time),
            );
            for b in buttons.iter().filter(|b| !b.label.is_empty()) {
                draw_mc_button_labeled(
                    &mut out,
                    (sw, sh),
                    b,
                    m.cursor_px,
                    u,
                    (
                        m.has_real_buttons && m.has_real_font,
                        m.has_real_buttons && m.has_real_font,
                    ),
                );
            }
        }
        AppScreen::DirectConnect => {
            let bw = (200.0 * u).min(sw - 24.0 * u);
            let bx = (cx - bw * 0.5).floor();
            let py = (cy - 36.0 * u).max(40.0 * u);
            push_text_centered_px(
                &mut out,
                (sw, sh),
                cx,
                py - 30.0 * u,
                u,
                "Direct Connection",
                [255, 255, 255, 255],
            );
            draw_mc_text_field(
                &mut out,
                (sw, sh),
                [bx, py + 12.0 * u, bw, 20.0 * u],
                "Server Address",
                &m.input_primary,
                true,
                (u, m.anim_time),
            );
            for b in buttons.iter().filter(|b| !b.label.is_empty()) {
                draw_mc_button_labeled(
                    &mut out,
                    (sw, sh),
                    b,
                    m.cursor_px,
                    u,
                    (
                        m.has_real_buttons && m.has_real_font,
                        m.has_real_buttons && m.has_real_font,
                    ),
                );
            }
        }
        AppScreen::Options { tab, .. } => {
            let (header_h, _footer_y) = menu_band_bounds_px(sw, sh, m);
            let pw = (310.0 * u).min(sw - 16.0 * u);
            let px = (cx - pw * 0.5).floor();
            let col_w = ((pw - 8.0 * u) * 0.5).floor();
            push_text_centered_px(
                &mut out,
                (sw, sh),
                cx,
                8.0 * u,
                u,
                "Options",
                [255, 255, 255, 255],
            );

            let y0 = header_h + 14.0 * u;
            if !(m.has_real_sliders && m.has_real_font) {
                for slider in collect_menu_sliders(sw, sh, m) {
                    let hovered = point_in_rect(m.cursor_px, slider.rect)
                        || m.active_slider == Some(slider.kind);
                    draw_mc_slider(&mut out, (sw, sh), &slider, hovered, u, false);
                }
            }
            match tab {
                OptionsTab::Video => {
                    let row_step = 26.0 * u;
                    push_text_px(
                        &mut out,
                        (sw, sh),
                        (px + 2.0 * u, y0 + 6.0 * u),
                        u,
                        "Render Distance",
                        [224, 224, 224, 255],
                    );
                    push_text_px(
                        &mut out,
                        (sw, sh),
                        (px + 2.0 * u, y0 + row_step + 6.0 * u),
                        u,
                        "FOV",
                        [224, 224, 224, 255],
                    );
                }
                OptionsTab::Audio => {}
                OptionsTab::Controls => {
                    let row_step = 22.0 * u;
                    for (idx, &action) in KeyAction::ALL.iter().enumerate() {
                        let col = idx % 2;
                        let row = idx / 2;
                        let lx = px + (col as f32) * (col_w + 8.0 * u);
                        let ly = y0 + 26.0 * u + (row as f32) * row_step + 5.0 * u;
                        push_text_px(
                            &mut out,
                            (sw, sh),
                            (lx + 2.0 * u, ly),
                            u,
                            action.display_label(),
                            [224, 224, 224, 255],
                        );
                    }
                }
            }
            for b in &buttons {
                draw_mc_button_labeled(
                    &mut out,
                    (sw, sh),
                    b,
                    m.cursor_px,
                    u,
                    (
                        m.has_real_buttons && m.has_real_font,
                        m.has_real_buttons && m.has_real_font,
                    ),
                );
            }
        }
        AppScreen::Connecting => {
            let heading = if m.error_message.is_empty() {
                "Connecting to server..."
            } else {
                "Failed to connect to the server"
            };
            push_text_centered_px(
                &mut out,
                (sw, sh),
                cx,
                cy - 22.0 * u,
                u,
                heading,
                if m.error_message.is_empty() {
                    [255, 255, 255, 255]
                } else {
                    [255, 110, 110, 255]
                },
            );
            let msg = if m.error_message.is_empty() {
                &m.status_message
            } else {
                &m.error_message
            };
            push_text_centered_px(
                &mut out,
                (sw, sh),
                cx,
                cy - 4.0 * u,
                u,
                &fit(msg, 290. * u, u),
                [170, 170, 170, 255],
            );
            for b in &buttons {
                draw_mc_button_labeled(
                    &mut out,
                    (sw, sh),
                    b,
                    m.cursor_px,
                    u,
                    (
                        m.has_real_buttons && m.has_real_font,
                        m.has_real_buttons && m.has_real_font,
                    ),
                );
            }
        }
        AppScreen::InGame => {}
    }

    if !m.error_message.is_empty() && m.screen != AppScreen::Connecting {
        let tw = measure_text_px(u, &m.error_message) + 12.0 * u;
        let bx = (cx - tw * 0.5).max(8.0);
        push_rect_px(
            &mut out,
            sw,
            sh,
            [bx, sh - 18.0 * u, tw.min(sw - 16.0), 14.0 * u],
            [110, 24, 24, 235],
        );
        push_text_centered_px(
            &mut out,
            (sw, sh),
            cx,
            sh - 14.5 * u,
            u,
            &fit(&m.error_message, sw - 32. * u, u),
            [255, 224, 224, 255],
        );
    }

    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn title_options_multiplayer_and_singleplayer_menus_render_and_hit_test() {
        let mut m = MenuState {
            screen: AppScreen::Title,
            singleplayer_server_found: true,
            ..Default::default()
        };
        let title_verts = build_menu_ui_vertices(1280.0, 720.0, &m);
        assert!(title_verts.len() > 600);
        assert_eq!(title_verts.len() % 6, 0);
        for (w, h) in [(1280., 720.), (1920., 1080.), (640., 480.), (3840., 2160.)] {
            for b in collect_menu_buttons(w, h, &m) {
                let [x, y, bw, bh] = b.rect;
                assert!(x >= 0. && y >= 0. && x + bw <= w && y + bh <= h);
                assert_eq!(
                    hit_test_menu(w, h, &m, [x + bw * 0.5, y + bh * 0.5]),
                    Some(b.action)
                );
            }
        }
        m.screen = AppScreen::Multiplayer;
        let mp_verts = build_menu_ui_vertices(1280.0, 720.0, &m);
        assert!(mp_verts.len() > 600);
        assert_eq!(mp_verts.len() % 6, 0);

        m.screen = AppScreen::Options {
            return_to_game: false,
            tab: OptionsTab::Controls,
        };
        let opt_verts = build_menu_ui_vertices(1280.0, 720.0, &m);
        assert!(opt_verts.len() > 1000);
        assert_eq!(opt_verts.len() % 6, 0);

        // When real MC logo + buttons + font are active on the Title screen, textured pass draws them.
        let mut real_m = MenuState {
            screen: AppScreen::Title,
            has_real_logo: true,
            has_real_buttons: true,
            has_real_font: true,
            has_real_ping: true,
            has_client_jar: true,
            ..Default::default()
        };
        let real_title = build_menu_ui_vertices(1280.0, 720.0, &real_m);
        assert!(real_title.len() < title_verts.len());
        assert_eq!(collect_menu_buttons(1280.0, 720.0, &real_m).len(), 4);
        real_m.screen = AppScreen::Multiplayer;
        let real_mp = build_menu_ui_vertices(1280.0, 720.0, &real_m);
        assert!(real_mp.len() < mp_verts.len());

        // Direct slider click/drag hit-testing across Video, Audio, and Controls.
        real_m.screen = AppScreen::Options {
            return_to_game: false,
            tab: OptionsTab::Video,
        };
        let vsliders = collect_menu_sliders(1280.0, 720.0, &real_m);
        assert_eq!(vsliders.len(), 2);
        let fov_r = vsliders[1].rect;
        let (kind, ratio) = hit_test_menu_slider(
            1280.0,
            720.0,
            &real_m,
            [fov_r[0] + fov_r[2] - 1.0, fov_r[1] + 5.0],
        )
        .expect("FOV slider hit");
        assert_eq!(kind, MenuSliderKind::Fov);
        assert!((ratio - 1.0).abs() < 0.05);
        assert!(apply_menu_slider(&mut real_m, kind, 0.5));
        assert!((real_m.options.fov_deg - 80.0).abs() < 0.01);

        real_m.screen = AppScreen::Options {
            return_to_game: false,
            tab: OptionsTab::Audio,
        };
        assert!(!collect_menu_sliders(1280.0, 720.0, &real_m).is_empty());
        assert!(!apply_menu_slider(
            &mut real_m,
            MenuSliderKind::Audio(0),
            0.25
        ));
        assert!((real_m.options.audio.get_slider(0) - 0.25).abs() < 0.02);

        // Slider labels must never disappear on font/sprite mismatches, and active_slider keeps
        // highlight styling even when the cursor drifts vertically outside the slider track.
        let mk_opts = |has_real_sliders: bool, has_real_font: bool, active_slider| {
            let m = MenuState {
                screen: AppScreen::Options {
                    return_to_game: false,
                    tab: OptionsTab::Video,
                },
                has_real_sliders,
                has_real_font,
                active_slider,
                cursor_px: [0.0, 0.0],
                ..Default::default()
            };
            build_menu_ui_vertices(1280.0, 720.0, &m)
        };
        let s_fallback = mk_opts(false, false, None);
        let s_sprites_only = mk_opts(true, false, None);
        let s_font_only = mk_opts(false, true, None);
        let s_both = mk_opts(true, true, None);
        assert_eq!(s_sprites_only.len(), s_fallback.len());
        assert_eq!(s_font_only.len(), s_fallback.len());
        assert!(s_both.len() < s_fallback.len());
        let s_dragging = mk_opts(false, false, Some(MenuSliderKind::Fov));
        assert!(
            s_dragging.iter().any(|v| v.color == [255, 255, 160, 255]),
            "actively dragged slider must stay highlighted even with cursor off-track"
        );
    }
}
