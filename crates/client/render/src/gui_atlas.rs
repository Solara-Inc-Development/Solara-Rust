//! Runtime GPU GUI sprite atlas + textured 2D UI pipelines (`nearest` for pixel-crisp
//! buttons, fonts, ping bars, and HUD sprites; `linear` for logo and smoothly rotated splash text).
//! Zero Mojang assets are bundled; everything is packed at runtime from `RuntimeGuiTextures`.

use bytemuck::{Pod, Zeroable};
use client_ui::{
    AppScreen, ContainerMenuKind, HudModel, MenuState, ServerPingState, UiSlider, UiSlotDisplay,
    collect_menu_buttons, collect_menu_sliders, container_bg_key, container_gui_scale,
    container_logical_size, container_panel_bounds_with_recipe_book, menu_band_bounds_px,
    menu_gui_scale,
};
use client_world::assets::{RawRgbaImage, RuntimeGuiTextures};
use std::collections::HashMap;
use wgpu::util::DeviceExt;

#[repr(C)]
#[derive(Debug, Clone, Copy, Pod, Zeroable)]
pub struct UiTexVertex {
    pub pos_ndc: [f32; 2],
    pub uv: [f32; 2],
    pub color: [u8; 4],
}

#[derive(Debug, Clone, Copy)]
pub struct UvRect {
    pub u0: f32,
    pub v0: f32,
    pub u1: f32,
    pub v1: f32,
    pub px_w: u32,
    pub px_h: u32,
}

#[derive(Debug)]
pub struct GuiAtlasMap {
    pub width: u32,
    pub height: u32,
    pub logo_minecraft: Option<UvRect>,
    pub logo_edition: Option<UvRect>,
    pub button_normal: Option<UvRect>,
    pub button_hover: Option<UvRect>,
    pub button_disabled: Option<UvRect>,
    pub slider_normal: Option<UvRect>,
    pub slider_hover: Option<UvRect>,
    pub slider_handle: Option<UvRect>,
    pub slider_handle_hover: Option<UvRect>,
    pub header_separator: Option<UvRect>,
    pub footer_separator: Option<UvRect>,
    pub font_ascii: Option<UvRect>,
    pub ascii_widths: [u8; 128],
    pub ping_bars: [Option<UvRect>; 5],
    pub ping_unreachable: Option<UvRect>,
    pub hud_hotbar: Option<UvRect>,
    pub hud_hotbar_sel: Option<UvRect>,
    pub hud_hotbar_offhand_left: Option<UvRect>,
    pub hud_crosshair: Option<UvRect>,
    pub hud_xp_bg: Option<UvRect>,
    pub hud_xp_fill: Option<UvRect>,
    pub heart_container: Option<UvRect>,
    pub heart_full: Option<UvRect>,
    pub heart_half: Option<UvRect>,
    pub heart_hardcore_full: Option<UvRect>,
    pub heart_hardcore_half: Option<UvRect>,
    pub food_empty: Option<UvRect>,
    pub food_full: Option<UvRect>,
    pub food_half: Option<UvRect>,
    pub armor_empty: Option<UvRect>,
    pub armor_full: Option<UvRect>,
    pub armor_half: Option<UvRect>,
    pub air_full: Option<UvRect>,
    pub air_empty: Option<UvRect>,
    pub white_pixel: Option<UvRect>,
    pub container_bgs: HashMap<String, UvRect>,
    pub item_sprites: HashMap<String, UvRect>,
    pub splashes: Vec<String>,
}

impl Default for GuiAtlasMap {
    fn default() -> Self {
        Self {
            width: 0,
            height: 0,
            logo_minecraft: None,
            logo_edition: None,
            button_normal: None,
            button_hover: None,
            button_disabled: None,
            slider_normal: None,
            slider_hover: None,
            slider_handle: None,
            slider_handle_hover: None,
            header_separator: None,
            footer_separator: None,
            font_ascii: None,
            ascii_widths: [4u8; 128],
            ping_bars: [None; 5],
            ping_unreachable: None,
            hud_hotbar: None,
            hud_hotbar_sel: None,
            hud_hotbar_offhand_left: None,
            hud_crosshair: None,
            hud_xp_bg: None,
            hud_xp_fill: None,
            heart_container: None,
            heart_full: None,
            heart_half: None,
            heart_hardcore_full: None,
            heart_hardcore_half: None,
            food_empty: None,
            food_full: None,
            food_half: None,
            armor_empty: None,
            armor_full: None,
            armor_half: None,
            air_full: None,
            air_empty: None,
            white_pixel: None,
            container_bgs: HashMap::new(),
            item_sprites: HashMap::new(),
            splashes: Vec::new(),
        }
    }
}

impl GuiAtlasMap {
    pub fn has_title_logo(&self) -> bool {
        self.logo_minecraft.is_some()
    }

    pub fn has_real_buttons(&self) -> bool {
        self.button_normal.is_some()
            && self.button_hover.is_some()
            && self.button_disabled.is_some()
    }

    pub fn has_real_sliders(&self) -> bool {
        self.slider_normal.is_some()
            && self.slider_hover.is_some()
            && self.slider_handle.is_some()
            && self.slider_handle_hover.is_some()
    }

    pub fn emit_slider_quads(
        &self,
        out: &mut Vec<UiTexVertex>,
        sw: f32,
        sh: f32,
        u: f32,
        slider: &UiSlider,
        hovered: bool,
    ) -> bool {
        if !self.has_real_sliders() {
            return false;
        }
        let white = [255, 255, 255, 255];
        let track_uv = if hovered {
            self.slider_hover
        } else {
            self.slider_normal
        };
        let handle_uv = if hovered {
            self.slider_handle_hover
        } else {
            self.slider_handle
        };
        if let Some(track) = track_uv {
            push_nine_slice(out, (sw, sh), slider.rect, track, 3.0 * u, white);
        }
        if let Some(handle) = handle_uv {
            let [x, y, w, h] = slider.rect;
            let thumb_w = 8.0 * u;
            let clamped = if slider.ratio.is_finite() {
                slider.ratio.clamp(0.0, 1.0)
            } else {
                0.0
            };
            let tx = x + ((w - thumb_w) * clamped).floor();
            push_nine_slice(out, (sw, sh), [tx, y, thumb_w, h], handle, 2.0 * u, white);
        }
        if let Some(font_uv) = self.font_ascii {
            let tw = measure_ascii(u, &self.ascii_widths, &slider.label);
            let tx = (slider.rect[0] + (slider.rect[2] - tw) * 0.5).floor();
            let ty = (slider.rect[1] + (slider.rect[3] - 8.0 * u) * 0.5).floor();
            let col = if hovered { [255, 255, 160, 255] } else { white };
            push_ascii_text(
                out,
                (sw, sh),
                (tx, ty),
                u,
                font_uv,
                &self.ascii_widths,
                &slider.label,
                col,
            );
        }
        true
    }

    pub fn has_font(&self) -> bool {
        self.font_ascii.is_some()
    }

    pub fn has_real_ping(&self) -> bool {
        self.ping_bars.iter().all(Option::is_some) && self.ping_unreachable.is_some()
    }

    pub fn has_real_hud_sprites(&self) -> bool {
        self.hud_hotbar.is_some()
            && self.hud_hotbar_sel.is_some()
            && self.hud_crosshair.is_some()
            && self.hud_xp_bg.is_some()
            && self.hud_xp_fill.is_some()
            && self.heart_container.is_some()
            && self.heart_full.is_some()
            && self.food_empty.is_some()
            && self.food_full.is_some()
    }
    pub fn item_uv_for_id(&self, item_id: u32) -> Option<UvRect> {
        let key = solara_data::generated_items::by_id(item_id)?.key;
        let bare = key.strip_prefix("minecraft:").unwrap_or(key);
        self.item_sprites.get(bare).copied()
    }

    pub fn known_item_ids(&self) -> std::collections::HashSet<u32> {
        let mut out = std::collections::HashSet::with_capacity(self.item_sprites.len());
        for bare in self.item_sprites.keys() {
            let full = format!("minecraft:{bare}");
            if let Some(def) = solara_data::generated_items::by_key(&full) {
                out.insert(def.id);
            }
        }
        out
    }

    pub fn container_bg_for_menu(&self, menu: ContainerMenuKind) -> Option<UvRect> {
        let key = container_bg_key(menu)?;
        self.container_bgs.get(key).copied()
    }

    /// Emits full-screen dim scrim (via packed `white_pixel`) and pixel-aligned runtime
    /// container background quads for `menu`. Returns `true` when a real PNG background
    /// was emitted so `hud_layout` can skip fallback bevel panels/slots.
    pub fn emit_container_bg_quads(
        &self,
        out: &mut Vec<UiTexVertex>,
        sw: f32,
        sh: f32,
        menu: ContainerMenuKind,
        recipe_book_open: bool,
    ) -> bool {
        let Some(sheet) = self.container_bg_for_menu(menu) else {
            return false;
        };
        if let Some(wp) = self.white_pixel {
            let cu = (wp.u0 + wp.u1) * 0.5;
            let cv = (wp.v0 + wp.v1) * 0.5;
            let center_uv = UvRect {
                u0: cu,
                v0: cv,
                u1: cu,
                v1: cv,
                px_w: 1,
                px_h: 1,
            };
            push_tex_rect(
                out,
                (sw, sh),
                [0.0, 0.0, sw, sh],
                center_uv,
                [16, 16, 16, 192],
            );
        }
        let [px, py, pw, ph] =
            container_panel_bounds_with_recipe_book(sw, sh, menu, recipe_book_open);
        let s = container_gui_scale(sw, sh, menu);
        let white = [255, 255, 255, 255];

        match menu {
            ContainerMenuKind::GenericChest { rows } => {
                let r = u32::from(rows.clamp(1, 6));
                let top_h = 17 + r * 18;
                let top_uv = crop_uv_rect(sheet, 0, 0, 176, top_h);
                let bot_uv = crop_uv_rect(sheet, 0, 125, 176, 97);
                push_tex_rect(
                    out,
                    (sw, sh),
                    [px, py, pw, (top_h as f32) * s],
                    top_uv,
                    white,
                );
                push_tex_rect(
                    out,
                    (sw, sh),
                    [px, py + (top_h as f32) * s, pw, 97.0 * s],
                    bot_uv,
                    white,
                );
            }
            ContainerMenuKind::Chest => {
                let top_h = 17 + 3 * 18;
                let top_uv = crop_uv_rect(sheet, 0, 0, 176, top_h);
                let bot_uv = crop_uv_rect(sheet, 0, 125, 176, 97);
                push_tex_rect(
                    out,
                    (sw, sh),
                    [px, py, pw, (top_h as f32) * s],
                    top_uv,
                    white,
                );
                push_tex_rect(
                    out,
                    (sw, sh),
                    [px, py + (top_h as f32) * s, pw, 97.0 * s],
                    bot_uv,
                    white,
                );
            }
            _ => {
                let (lw, lh) = container_logical_size(menu);
                let crop = crop_uv_rect(sheet, 0, 0, lw as u32, lh as u32);
                push_tex_rect(out, (sw, sh), [px, py, pw, ph], crop, white);
            }
        }
        true
    }
    pub fn emit_offhand_hud_quads(
        &self,
        nearest: &mut Vec<UiTexVertex>,
        overlay: &mut Vec<UiTexVertex>,
        sw: f32,
        sh: f32,
        offhand: &UiSlotDisplay,
    ) {
        if offhand.count == 0 || offhand.item_id == 0 {
            return;
        }
        let off = client_ui::offhand_slot_layout(sw, sh);
        let white = [255, 255, 255, 255];
        if self.has_real_hud_sprites() {
            if let Some(off_sp) = self.hud_hotbar_offhand_left {
                push_tex_rect(nearest, (sw, sh), off.sprite_rect, off_sp, white);
            } else if let Some(wp) = self.white_pixel {
                let cu = (wp.u0 + wp.u1) * 0.5;
                let cv = (wp.v0 + wp.v1) * 0.5;
                let solid = UvRect {
                    u0: cu,
                    v0: cv,
                    u1: cu,
                    v1: cv,
                    px_w: 1,
                    px_h: 1,
                };
                let [fx, fy, fw, fh] = off.frame_rect;
                push_tex_rect(nearest, (sw, sh), [fx, fy, fw, fh], solid, [0, 0, 0, 215]);
                push_tex_rect(
                    nearest,
                    (sw, sh),
                    [fx + 2.0, fy + 2.0, fw - 4.0, fh - 4.0],
                    solid,
                    [20, 41, 55, 210],
                );
                push_tex_rect(
                    nearest,
                    (sw, sh),
                    [fx + 4.0, fy + 4.0, fw - 8.0, fh - 8.0],
                    solid,
                    [31, 52, 68, 198],
                );
            }
        }
        if let Some(uv) = self.item_uv_for_id(offhand.item_id) {
            push_tex_rect(overlay, (sw, sh), off.item_rect, uv, white);
        }
    }

    pub fn emit_death_screen_button_quads(
        &self,
        out: &mut Vec<UiTexVertex>,
        sw: f32,
        sh: f32,
        health: f32,
        cursor: [f32; 2],
    ) -> bool {
        if health > 0.0 || !self.has_real_buttons() || !self.has_font() {
            return false;
        }
        let u = menu_gui_scale(sw, sh, 0);
        let white = [255, 255, 255, 255];
        for btn in client_ui::death_screen_buttons(sw, sh) {
            let rect = btn.rect;
            let hov = cursor[0] >= rect[0]
                && cursor[0] <= rect[0] + rect[2]
                && cursor[1] >= rect[1]
                && cursor[1] <= rect[1] + rect[3];
            let sp = if hov {
                self.button_hover
            } else {
                self.button_normal
            };
            if let Some(sprite) = sp {
                push_nine_slice(out, (sw, sh), rect, sprite, 3.0 * u, white);
            }
            if let Some(font_uv) = self.font_ascii {
                let tw = measure_ascii(u, &self.ascii_widths, btn.label);
                let tx = (rect[0] + (rect[2] - tw) * 0.5).floor();
                let ty = (rect[1] + (rect[3] - 8.0 * u) * 0.5).floor();
                let col = if hov { [255, 255, 160, 255] } else { white };
                push_ascii_text(
                    out,
                    (sw, sh),
                    (tx, ty),
                    u,
                    font_uv,
                    &self.ascii_widths,
                    btn.label,
                    col,
                );
            }
        }
        true
    }
}

fn crop_uv_rect(base: UvRect, x: u32, y: u32, w: u32, h: u32) -> UvRect {
    let bw = base.px_w.max(1) as f32;
    let bh = base.px_h.max(1) as f32;
    let x0 = (x.min(base.px_w) as f32) / bw;
    let y0 = (y.min(base.px_h) as f32) / bh;
    let x1 = (x.saturating_add(w).min(base.px_w) as f32) / bw;
    let y1 = (y.saturating_add(h).min(base.px_h) as f32) / bh;
    let du = base.u1 - base.u0;
    let dv = base.v1 - base.v0;
    UvRect {
        u0: base.u0 + du * x0,
        v0: base.v0 + dv * y0,
        u1: base.u0 + du * x1,
        v1: base.v0 + dv * y1,
        px_w: w.min(base.px_w.saturating_sub(x)),
        px_h: h.min(base.px_h.saturating_sub(y)),
    }
}

pub struct GuiTexRenderer {
    pub nearest_pipeline: wgpu::RenderPipeline,
    pub linear_pipeline: wgpu::RenderPipeline,
    pub nearest_bg: wgpu::BindGroup,
    pub linear_bg: wgpu::BindGroup,
    pub atlas: GuiAtlasMap,
    pub nearest_vbo: Option<wgpu::Buffer>,
    pub nearest_count: u32,
    pub overlay_vbo: Option<wgpu::Buffer>,
    pub overlay_count: u32,
    pub container_bg_vbo: Option<wgpu::Buffer>,
    pub container_bg_count: u32,
    pub container_items_vbo: Option<wgpu::Buffer>,
    pub container_items_count: u32,
    pub carried_item_vbo: Option<wgpu::Buffer>,
    pub carried_item_count: u32,
    pub pause_buttons_vbo: Option<wgpu::Buffer>,
    pub pause_buttons_count: u32,
    pub linear_vbo: Option<wgpu::Buffer>,
    pub linear_count: u32,
}

struct ShelfPacker {
    w: u32,
    h: u32,
    x: u32,
    y: u32,
    row_h: u32,
    rgba: Vec<u8>,
}

impl ShelfPacker {
    fn new(w: u32, h: u32) -> Self {
        Self {
            w,
            h,
            x: 1,
            y: 1,
            row_h: 0,
            rgba: vec![0u8; (w as usize) * (h as usize) * 4],
        }
    }

    fn insert(&mut self, img: &RawRgbaImage) -> Option<UvRect> {
        let pad = 2u32;
        if img.width == 0 || img.height == 0 || img.width + 2 * pad > self.w {
            return None;
        }
        if self.x + img.width + pad > self.w {
            self.x = 1;
            self.y += self.row_h + pad;
            self.row_h = 0;
        }
        if self.y + img.height + pad > self.h {
            return None;
        }
        let ox = self.x;
        let oy = self.y;
        let stride_dst = (self.w as usize) * 4;
        let stride_src = (img.width as usize) * 4;
        for ry in 0..img.height {
            let src_s = (ry as usize) * stride_src;
            let dst_s = ((oy + ry) as usize) * stride_dst + (ox as usize) * 4;
            if src_s + stride_src <= img.rgba.len() && dst_s + stride_src <= self.rgba.len() {
                self.rgba[dst_s..dst_s + stride_src]
                    .copy_from_slice(&img.rgba[src_s..src_s + stride_src]);
            }
        }
        self.x += img.width + pad;
        self.row_h = self.row_h.max(img.height);
        Some(UvRect {
            u0: (ox as f32) / (self.w as f32),
            v0: (oy as f32) / (self.h as f32),
            u1: ((ox + img.width) as f32) / (self.w as f32),
            v1: ((oy + img.height) as f32) / (self.h as f32),
            px_w: img.width,
            px_h: img.height,
        })
    }
}

fn compute_ascii_widths(img: &RawRgbaImage) -> [u8; 128] {
    let mut widths = [4u8; 128];
    if img.width < 128 || img.height < 128 {
        return widths;
    }
    let cw = img.width / 16;
    let ch = img.height / 16;
    for (code, slot) in widths.iter_mut().enumerate().skip(0x20).take(0x7E - 0x1F) {
        if code == 0x20 {
            *slot = 3;
            continue;
        }
        let gx = (code % 16) as u32;
        let gy = (code / 16) as u32;
        let mut max_col = -1i32;
        for ry in 0..ch {
            for rx in 0..cw {
                let idx = (((gy * ch + ry) * img.width + gx * cw + rx) as usize) * 4;
                if img.rgba.get(idx + 3).copied().unwrap_or(0) > 64 {
                    let mapped = ((rx * 8) / cw) as i32;
                    if mapped > max_col {
                        max_col = mapped;
                    }
                }
            }
        }
        *slot = if max_col < 0 { 3 } else { (max_col + 1) as u8 };
    }
    widths
}

impl GuiTexRenderer {
    pub fn new(
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        format: wgpu::TextureFormat,
        gui: &RuntimeGuiTextures,
    ) -> Self {
        // Pack runtime sprites into a 2048x2048 RGBA8 shelf atlas (logo + edition + font + buttons
        // + sliders + separators + HUD + ping + container PNGs + 16x16 item icons).
        let mut packer = ShelfPacker::new(2048, 2048);
        let mut atlas = GuiAtlasMap {
            width: 2048,
            height: 2048,
            ascii_widths: [4u8; 128],
            splashes: gui.splashes.clone(),
            ..Default::default()
        };
        let mut pack = |img: &Option<RawRgbaImage>| img.as_ref().and_then(|i| packer.insert(i));

        atlas.logo_minecraft = pack(&gui.logo_minecraft);
        atlas.logo_edition = pack(&gui.logo_edition);
        if let Some(img) = &gui.font_ascii {
            atlas.ascii_widths = compute_ascii_widths(img);
        }
        atlas.font_ascii = pack(&gui.font_ascii);
        atlas.button_normal = pack(&gui.button_normal);
        atlas.button_hover = pack(&gui.button_hover);
        atlas.button_disabled = pack(&gui.button_disabled);
        atlas.slider_normal = pack(&gui.slider_normal);
        atlas.slider_hover = pack(&gui.slider_hover);
        atlas.slider_handle = pack(&gui.slider_handle);
        atlas.slider_handle_hover = pack(&gui.slider_handle_hover);
        atlas.header_separator = pack(&gui.header_separator);
        atlas.footer_separator = pack(&gui.footer_separator);
        for (dst, src) in atlas.ping_bars.iter_mut().zip(&gui.ping_bars) {
            *dst = pack(src);
        }
        atlas.ping_unreachable = pack(&gui.ping_unreachable);
        atlas.hud_hotbar = pack(&gui.hud_hotbar);
        atlas.hud_hotbar_sel = pack(&gui.hud_hotbar_sel);
        atlas.hud_hotbar_offhand_left = pack(&gui.hud_hotbar_offhand_left);
        atlas.hud_crosshair = pack(&gui.hud_crosshair);
        atlas.hud_xp_bg = pack(&gui.hud_xp_bg);
        atlas.hud_xp_fill = pack(&gui.hud_xp_fill);
        atlas.heart_container = pack(&gui.heart_container);
        atlas.heart_full = pack(&gui.heart_full);
        atlas.heart_half = pack(&gui.heart_half);
        atlas.heart_hardcore_full = pack(&gui.heart_hardcore_full);
        atlas.heart_hardcore_half = pack(&gui.heart_hardcore_half);
        atlas.food_empty = pack(&gui.food_empty);
        atlas.food_full = pack(&gui.food_full);
        atlas.food_half = pack(&gui.food_half);
        atlas.armor_empty = pack(&gui.armor_empty);
        atlas.armor_full = pack(&gui.armor_full);
        atlas.armor_half = pack(&gui.armor_half);
        atlas.air_full = pack(&gui.air_full);
        atlas.air_empty = pack(&gui.air_empty);
        let white_img = RawRgbaImage {
            width: 2,
            height: 2,
            rgba: vec![255u8; 16],
        };
        atlas.white_pixel = packer.insert(&white_img);
        let mut ckeys: Vec<&String> = gui.container_bgs.keys().collect();
        ckeys.sort();
        for k in ckeys {
            if let Some(uv) = packer.insert(&gui.container_bgs[k]) {
                atlas.container_bgs.insert(k.clone(), uv);
            }
        }
        let mut ikeys: Vec<&String> = gui.item_sprites.keys().collect();
        ikeys.sort();
        for k in ikeys {
            if let Some(uv) = packer.insert(&gui.item_sprites[k]) {
                atlas.item_sprites.insert(k.clone(), uv);
            }
        }

        let tex = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("runtime-gui-atlas"),
            size: wgpu::Extent3d {
                width: packer.w,
                height: packer.h,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Rgba8UnormSrgb,
            usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
            view_formats: &[],
        });
        queue.write_texture(
            wgpu::TexelCopyTextureInfo {
                texture: &tex,
                mip_level: 0,
                origin: wgpu::Origin3d::ZERO,
                aspect: wgpu::TextureAspect::All,
            },
            &packer.rgba,
            wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(4 * packer.w),
                rows_per_image: Some(packer.h),
            },
            wgpu::Extent3d {
                width: packer.w,
                height: packer.h,
                depth_or_array_layers: 1,
            },
        );
        let view = tex.create_view(&wgpu::TextureViewDescriptor::default());
        let nearest_sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("gui-atlas-nearest"),
            mag_filter: wgpu::FilterMode::Nearest,
            min_filter: wgpu::FilterMode::Nearest,
            address_mode_u: wgpu::AddressMode::ClampToEdge,
            address_mode_v: wgpu::AddressMode::ClampToEdge,
            ..Default::default()
        });
        let linear_sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("gui-atlas-linear"),
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            address_mode_u: wgpu::AddressMode::ClampToEdge,
            address_mode_v: wgpu::AddressMode::ClampToEdge,
            ..Default::default()
        });

        let bgl = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("gui-tex-bgl"),
            entries: &[
                wgpu::BindGroupLayoutEntry {
                    binding: 0,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Float { filterable: true },
                        view_dimension: wgpu::TextureViewDimension::D2,
                        multisampled: false,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 1,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
                    count: None,
                },
            ],
        });
        let nearest_bg = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("gui-tex-nearest-bg"),
            layout: &bgl,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: wgpu::BindingResource::TextureView(&view),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: wgpu::BindingResource::Sampler(&nearest_sampler),
                },
            ],
        });
        let linear_bg = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("gui-tex-linear-bg"),
            layout: &bgl,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: wgpu::BindingResource::TextureView(&view),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: wgpu::BindingResource::Sampler(&linear_sampler),
                },
            ],
        });

        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("ui-tex-wgsl"),
            source: wgpu::ShaderSource::Wgsl(include_str!("ui_tex.wgsl").into()),
        });
        let layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("gui-tex-pipeline-layout"),
            bind_group_layouts: &[&bgl],
            push_constant_ranges: &[],
        });
        let is_srgb_constants = HashMap::from([(
            "IS_SRGB".to_owned(),
            if format.is_srgb() { 1.0 } else { 0.0 },
        )]);
        let make_pipe = |label: &str| {
            device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                label: Some(label),
                layout: Some(&layout),
                vertex: wgpu::VertexState {
                    module: &shader,
                    entry_point: Some("vs_ui_tex"),
                    buffers: &[wgpu::VertexBufferLayout {
                        array_stride: std::mem::size_of::<UiTexVertex>() as u64,
                        step_mode: wgpu::VertexStepMode::Vertex,
                        attributes: &[
                            wgpu::VertexAttribute {
                                offset: 0,
                                shader_location: 0,
                                format: wgpu::VertexFormat::Float32x2,
                            },
                            wgpu::VertexAttribute {
                                offset: 8,
                                shader_location: 1,
                                format: wgpu::VertexFormat::Float32x2,
                            },
                            wgpu::VertexAttribute {
                                offset: 16,
                                shader_location: 2,
                                format: wgpu::VertexFormat::Unorm8x4,
                            },
                        ],
                    }],
                    compilation_options: wgpu::PipelineCompilationOptions {
                        constants: &is_srgb_constants,
                        ..Default::default()
                    },
                },
                fragment: Some(wgpu::FragmentState {
                    module: &shader,
                    entry_point: Some("fs_ui_tex"),
                    targets: &[Some(wgpu::ColorTargetState {
                        format,
                        blend: Some(wgpu::BlendState::ALPHA_BLENDING),
                        write_mask: wgpu::ColorWrites::ALL,
                    })],
                    compilation_options: wgpu::PipelineCompilationOptions {
                        constants: &is_srgb_constants,
                        ..Default::default()
                    },
                }),
                primitive: wgpu::PrimitiveState {
                    topology: wgpu::PrimitiveTopology::TriangleList,
                    cull_mode: None,
                    ..Default::default()
                },
                depth_stencil: None,
                multisample: wgpu::MultisampleState::default(),
                multiview: None,
                cache: None,
            })
        };

        let nearest_pipeline = make_pipe("gui-tex-nearest-pipeline");
        let linear_pipeline = make_pipe("gui-tex-linear-pipeline");
        Self {
            nearest_pipeline,
            linear_pipeline,
            nearest_bg,
            linear_bg,
            atlas,
            nearest_vbo: None,
            nearest_count: 0,
            overlay_vbo: None,
            overlay_count: 0,
            container_bg_vbo: None,
            container_bg_count: 0,
            container_items_vbo: None,
            container_items_count: 0,
            carried_item_vbo: None,
            carried_item_count: 0,
            pause_buttons_vbo: None,
            pause_buttons_count: 0,
            linear_vbo: None,
            linear_count: 0,
        }
    }
}

struct GuiTexBatches<'a> {
    nearest: &'a [UiTexVertex],
    overlay: &'a [UiTexVertex],
    container_bg: &'a [UiTexVertex],
    container_items: &'a [UiTexVertex],
    carried_item: &'a [UiTexVertex],
    pause_buttons: &'a [UiTexVertex],
    linear: &'a [UiTexVertex],
}

impl GuiTexRenderer {
    fn upload_batches(&mut self, device: &wgpu::Device, batches: GuiTexBatches<'_>) {
        let make_vbo = |label: &str, data: &[UiTexVertex]| {
            (!data.is_empty()).then(|| {
                device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
                    label: Some(label),
                    contents: bytemuck::cast_slice(data),
                    usage: wgpu::BufferUsages::VERTEX,
                })
            })
        };
        self.nearest_count = batches.nearest.len() as u32;
        self.nearest_vbo = make_vbo("gui-tex-nearest-vbo", batches.nearest);
        self.overlay_count = batches.overlay.len() as u32;
        self.overlay_vbo = make_vbo("gui-tex-overlay-vbo", batches.overlay);
        self.container_bg_count = batches.container_bg.len() as u32;
        self.container_bg_vbo = make_vbo("gui-tex-container-bg-vbo", batches.container_bg);
        self.container_items_count = batches.container_items.len() as u32;
        self.container_items_vbo = make_vbo("gui-tex-container-items-vbo", batches.container_items);
        self.carried_item_count = batches.carried_item.len() as u32;
        self.carried_item_vbo = make_vbo("gui-tex-carried-item-vbo", batches.carried_item);
        self.pause_buttons_count = batches.pause_buttons.len() as u32;
        self.pause_buttons_vbo = make_vbo("gui-tex-pause-buttons-vbo", batches.pause_buttons);
        self.linear_count = batches.linear.len() as u32;
        self.linear_vbo = make_vbo("gui-tex-linear-vbo", batches.linear);
    }

    pub fn rebuild_menu_overlay(
        &mut self,
        device: &wgpu::Device,
        sw: f32,
        sh: f32,
        menu: &MenuState,
    ) {
        let mut nearest = Vec::<UiTexVertex>::with_capacity(2048);
        let mut linear = Vec::<UiTexVertex>::with_capacity(512);
        let u = menu_gui_scale(sw, sh, menu.options.gui_scale);
        let cx = (sw * 0.5).floor();
        let white = [255, 255, 255, 255];

        if menu.screen == AppScreen::Title {
            // Real Vanilla Title logo (`minecraft.png` top 44/64 rows + `edition.png` top 14/16 rows)
            if let Some(logo) = self.atlas.logo_minecraft {
                let lw = 256.0 * u;
                let lh = 44.0 * u;
                let lx = (cx - lw * 0.5).floor();
                let ly = (30.0 * u).floor();
                let logo_crop = UvRect {
                    u0: logo.u0,
                    v0: logo.v0,
                    u1: logo.u1,
                    v1: logo.v0 + (logo.v1 - logo.v0) * (44.0 / 64.0),
                    px_w: logo.px_w,
                    px_h: (logo.px_h * 44) / 64,
                };
                push_tex_rect(&mut linear, (sw, sh), [lx, ly, lw, lh], logo_crop, white);
                if let Some(ed) = self.atlas.logo_edition {
                    let ew = 128.0 * u;
                    let eh = 14.0 * u;
                    let ed_crop = UvRect {
                        u0: ed.u0,
                        v0: ed.v0,
                        u1: ed.u1,
                        v1: ed.v0 + (ed.v1 - ed.v0) * (14.0 / 16.0),
                        px_w: ed.px_w,
                        px_h: (ed.px_h * 14) / 16,
                    };
                    push_tex_rect(
                        &mut linear,
                        (sw, sh),
                        [(cx - ew * 0.5).floor(), ly + lh - 7.0 * u, ew, eh],
                        ed_crop,
                        white,
                    );
                }
                if let Some(font_uv) = self.atlas.font_ascii {
                    let splash = pick_splash(&self.atlas.splashes, menu.anim_time);
                    let pulse = 1.0 + (menu.anim_time * std::f32::consts::TAU).sin().abs() * 0.08;
                    let fit = (160.0 * u
                        / measure_ascii(u, &self.atlas.ascii_widths, splash).max(1.0))
                    .min(1.05);
                    push_rotated_ascii_text(
                        &mut linear,
                        (sw, sh),
                        (cx + 123.0 * u, ly + 40.0 * u),
                        u * pulse * fit,
                        -0.349,
                        font_uv,
                        &self.atlas.ascii_widths,
                        splash,
                        [255, 255, 0, 255],
                    );
                }
            } else if let Some(font_uv) = self.atlas.font_ascii {
                let splash = pick_splash(&self.atlas.splashes, menu.anim_time);
                let pulse = 1.0 + (menu.anim_time * std::f32::consts::TAU).sin().abs() * 0.08;
                let title_y = 30.0 * u;
                push_rotated_ascii_text(
                    &mut linear,
                    (sw, sh),
                    ((cx + 95.0 * u).min(sw - 78.0 * u), title_y + 39.0 * u),
                    u * pulse,
                    -0.349,
                    font_uv,
                    &self.atlas.ascii_widths,
                    splash,
                    [255, 255, 0, 255],
                );
            }
        } else if matches!(
            menu.screen,
            AppScreen::Singleplayer | AppScreen::Multiplayer | AppScreen::Options { .. }
        ) {
            let (header_h, footer_y) = menu_band_bounds_px(sw, sh, menu);
            if let Some(hsep) = self.atlas.header_separator {
                push_tex_rect(
                    &mut nearest,
                    (sw, sh),
                    [0.0, header_h - 2.0 * u, sw, 2.0 * u],
                    hsep,
                    white,
                );
            }
            if let Some(fsep) = self.atlas.footer_separator {
                push_tex_rect(
                    &mut nearest,
                    (sw, sh),
                    [0.0, footer_y, sw, 2.0 * u],
                    fsep,
                    white,
                );
            }
        }

        // Real Vanilla 9-slice buttons + crisp ascii.png labels across ALL menu screens!
        // Require font_ascii alongside button sprites so labels never vanish or get covered.
        if self.atlas.has_real_buttons() && self.atlas.has_font() {
            for b in collect_menu_buttons(sw, sh, menu) {
                if b.label.is_empty() {
                    continue;
                }
                let hov = b.enabled
                    && menu.cursor_px[0] >= b.rect[0]
                    && menu.cursor_px[0] <= b.rect[0] + b.rect[2]
                    && menu.cursor_px[1] >= b.rect[1]
                    && menu.cursor_px[1] <= b.rect[1] + b.rect[3];
                let maybe_sprite = if !b.enabled {
                    self.atlas.button_disabled
                } else if hov {
                    self.atlas.button_hover
                } else {
                    self.atlas.button_normal
                };
                if let Some(sprite) = maybe_sprite {
                    push_nine_slice(&mut nearest, (sw, sh), b.rect, sprite, 3.0 * u, white);
                }
                if let Some(font_uv) = self.atlas.font_ascii {
                    let tw = measure_ascii(u, &self.atlas.ascii_widths, &b.label);
                    let tx = (b.rect[0] + (b.rect[2] - tw) * 0.5).floor();
                    let ty = (b.rect[1] + (b.rect[3] - 8.0 * u) * 0.5).floor();
                    let col = if !b.enabled {
                        [160, 160, 160, 255]
                    } else if hov {
                        [255, 255, 160, 255]
                    } else {
                        [255, 255, 255, 255]
                    };
                    push_ascii_text(
                        &mut nearest,
                        (sw, sh),
                        (tx, ty),
                        u,
                        font_uv,
                        &self.atlas.ascii_widths,
                        &b.label,
                        col,
                    );
                }
            }
        }

        // Real Vanilla 9-slice Options sliders (`slider_*` track & handle + crisp ascii.png labels).
        // Require font_ascii alongside slider sprites so labels never vanish on mismatch.
        if self.atlas.has_real_sliders() && self.atlas.has_font() {
            for slider in collect_menu_sliders(sw, sh, menu) {
                let hov = (menu.cursor_px[0] >= slider.rect[0]
                    && menu.cursor_px[0] <= slider.rect[0] + slider.rect[2]
                    && menu.cursor_px[1] >= slider.rect[1]
                    && menu.cursor_px[1] <= slider.rect[1] + slider.rect[3])
                    || menu.active_slider == Some(slider.kind);
                self.atlas
                    .emit_slider_quads(&mut nearest, sw, sh, u, &slider, hov);
            }
        }

        // Real Vanilla server_list ping bars on Multiplayer screen
        if menu.screen == AppScreen::Multiplayer && self.atlas.has_real_ping() {
            let (header_h, footer_y) = menu_band_bounds_px(sw, sh, menu);
            let pw = (305.0 * u).min(sw - 16.0 * u);
            let px = (cx - pw * 0.5).floor();
            let row_h = 36.0 * u;
            let list_y = header_h + 6.0 * u;
            for (idx, s) in menu.servers.iter().take(7).enumerate() {
                let ry = list_y + (idx as f32) * (row_h + 2.0 * u);
                if ry + row_h > footer_y {
                    break;
                }
                let sprite = match &s.ping {
                    ServerPingState::Online { latency_ms, .. } => {
                        let bar_idx = if *latency_ms < 150 {
                            4
                        } else if *latency_ms < 300 {
                            3
                        } else if *latency_ms < 600 {
                            2
                        } else if *latency_ms < 1000 {
                            1
                        } else {
                            0
                        };
                        self.atlas.ping_bars[bar_idx]
                    }
                    ServerPingState::Offline(_) => self.atlas.ping_unreachable,
                    ServerPingState::Unknown | ServerPingState::Pinging => None,
                };
                if let Some(uv) = sprite {
                    push_tex_rect(
                        &mut nearest,
                        (sw, sh),
                        [px + pw - 15.0 * u, ry + 3.0 * u, 10.0 * u, 8.0 * u],
                        uv,
                        white,
                    );
                }
            }
        }

        self.upload_batches(
            device,
            GuiTexBatches {
                nearest: &nearest,
                overlay: &[],
                container_bg: &[],
                container_items: &[],
                carried_item: &[],
                pause_buttons: &[],
                linear: &linear,
            },
        );
    }

    pub fn rebuild_hud_overlay(&mut self, device: &wgpu::Device, sw: f32, sh: f32, hud: &HudModel) {
        let mut nearest = Vec::<UiTexVertex>::with_capacity(1024);
        let mut overlay = Vec::<UiTexVertex>::with_capacity(256);
        let mut container_bg = Vec::<UiTexVertex>::with_capacity(24);
        let mut container_items = Vec::<UiTexVertex>::with_capacity(512);
        let mut carried_item = Vec::<UiTexVertex>::with_capacity(16);
        let mut pause_buttons = Vec::<UiTexVertex>::with_capacity(256);
        let white = [255, 255, 255, 255];
        let cx = (sw * 0.5).floor();
        let cy = (sh * 0.5).floor();

        let modal_open = hud.paused
            || hud.inventory_open
            || hud.container.open
            || hud.chat_open
            || hud.health <= 0.0;

        if self.atlas.has_real_hud_sprites() {
            // Exact alignment with `client_ui::hud_layout` hotbar geometry
            let slot_px = 44.0f32;
            let gap_px = 4.0f32;
            let total_w = 9.0 * slot_px + 8.0 * gap_px + 12.0;
            let bar_x = ((sw - total_w) * 0.5).floor();
            let bar_y = (sh - slot_px - 22.0).max(64.0);
            let xp_bar_y = bar_y - 16.0;
            let hearts_y = xp_bar_y - 22.0;

            if !modal_open && let Some(ch) = self.atlas.hud_crosshair {
                let sz = 30.0f32;
                let x = cx - sz * 0.5;
                let y = cy - sz * 0.5;
                push_tex_rect(
                    &mut nearest,
                    (sw, sh),
                    [x + 1.0, y + 1.0, sz, sz],
                    ch,
                    [0, 0, 0, 128],
                );
                push_tex_rect(
                    &mut nearest,
                    (sw, sh),
                    [x, y, sz, sz],
                    ch,
                    [255, 255, 255, 240],
                );
            }

            if hud.mount_jump_charge.is_none()
                && let (Some(xp_bg), Some(xp_fill)) = (self.atlas.hud_xp_bg, self.atlas.hud_xp_fill)
            {
                let x_rect = [bar_x + 2.0, xp_bar_y - 2.0, 436.8, 12.0];
                push_tex_rect(&mut nearest, (sw, sh), x_rect, xp_bg, white);
                let pct = hud.xp_progress.clamp(0.0, 1.0);
                if pct > 0.002 {
                    let uv_part = UvRect {
                        u0: xp_fill.u0,
                        v0: xp_fill.v0,
                        u1: xp_fill.u0 + (xp_fill.u1 - xp_fill.u0) * pct,
                        v1: xp_fill.v1,
                        px_w: xp_fill.px_w,
                        px_h: xp_fill.px_h,
                    };
                    push_tex_rect(
                        &mut nearest,
                        (sw, sh),
                        [x_rect[0], x_rect[1], x_rect[2] * pct, x_rect[3]],
                        uv_part,
                        white,
                    );
                }
            }

            // Armor sprites
            if hud.armor_points > 0
                && let (Some(a_empty), Some(a_full)) =
                    (self.atlas.armor_empty, self.atlas.armor_full)
            {
                let armor_y = hearts_y - 20.0;
                let ap = i32::from(hud.armor_points.min(20));
                for a in 0..10i32 {
                    let ax = bar_x + (a as f32) * 18.0;
                    let thresh = (a + 1) * 2;
                    let sp = if ap >= thresh {
                        a_full
                    } else if ap == thresh - 1 {
                        self.atlas.armor_half.unwrap_or(a_full)
                    } else {
                        a_empty
                    };
                    push_tex_rect(&mut nearest, (sw, sh), [ax, armor_y, 18.0, 18.0], sp, white);
                }
            }

            // Hearts
            if let Some(hc) = self.atlas.heart_container {
                let hp_half = hud.health.clamp(0.0, 20.0).ceil() as i32;
                let full_sp = if hud.hardcore {
                    self.atlas.heart_hardcore_full.or(self.atlas.heart_full)
                } else {
                    self.atlas.heart_full
                };
                let half_sp = if hud.hardcore {
                    self.atlas.heart_hardcore_half.or(self.atlas.heart_half)
                } else {
                    self.atlas.heart_half
                };
                for h in 0..10i32 {
                    let hx = bar_x + (h as f32) * 18.0;
                    push_tex_rect(
                        &mut nearest,
                        (sw, sh),
                        [hx, hearts_y, 18.0, 18.0],
                        hc,
                        white,
                    );
                    let thresh = (h + 1) * 2;
                    if hp_half >= thresh
                        && let Some(sp) = full_sp
                    {
                        push_tex_rect(
                            &mut nearest,
                            (sw, sh),
                            [hx, hearts_y, 18.0, 18.0],
                            sp,
                            white,
                        );
                    } else if hp_half == thresh - 1
                        && let Some(sp) = half_sp
                    {
                        push_tex_rect(
                            &mut nearest,
                            (sw, sh),
                            [hx, hearts_y, 18.0, 18.0],
                            sp,
                            white,
                        );
                    }
                }
            }

            // Food
            if let Some(fe) = self.atlas.food_empty {
                let food = hud.food.clamp(0, 20);
                for f in 0..10i32 {
                    let fx = (bar_x + total_w - 18.0) - (f as f32) * 18.0;
                    push_tex_rect(
                        &mut nearest,
                        (sw, sh),
                        [fx, hearts_y, 18.0, 18.0],
                        fe,
                        white,
                    );
                    let thresh = (f + 1) * 2;
                    if food >= thresh
                        && let Some(sp) = self.atlas.food_full
                    {
                        push_tex_rect(
                            &mut nearest,
                            (sw, sh),
                            [fx, hearts_y, 18.0, 18.0],
                            sp,
                            white,
                        );
                    } else if food == thresh - 1
                        && let Some(sp) = self.atlas.food_half
                    {
                        push_tex_rect(
                            &mut nearest,
                            (sw, sh),
                            [fx, hearts_y, 18.0, 18.0],
                            sp,
                            white,
                        );
                    }
                }
            }

            // Air bubbles
            if (hud.head_in_water || hud.air_supply < 300)
                && let Some(air_full) = self.atlas.air_full
            {
                let air_y = hearts_y - 20.0;
                let bubbles = (hud.air_supply.clamp(0, 300) * 10 + 299) / 300;
                for b in 0..10i32 {
                    let bx = (bar_x + total_w - 18.0) - (b as f32) * 18.0;
                    if b < bubbles {
                        push_tex_rect(
                            &mut nearest,
                            (sw, sh),
                            [bx, air_y, 18.0, 18.0],
                            air_full,
                            white,
                        );
                    } else if let Some(air_empty) = self.atlas.air_empty {
                        push_tex_rect(
                            &mut nearest,
                            (sw, sh),
                            [bx, air_y, 18.0, 18.0],
                            air_empty,
                            white,
                        );
                    }
                }
            }

            // Hotbar background + selection ring
            if let Some(hb) = self.atlas.hud_hotbar {
                push_tex_rect(
                    &mut nearest,
                    (sw, sh),
                    [(bar_x + 2.0).floor(), (bar_y - 4.4).floor(), 437.0, 53.0],
                    hb,
                    white,
                );
            }
            if let Some(sel_sp) = self.atlas.hud_hotbar_sel {
                let sel = hud.selected_slot.min(8) as f32;
                let sh_px = (2.4 * (sel_sp.px_h.max(22) as f32)).round();
                push_tex_rect(
                    &mut nearest,
                    (sw, sh),
                    [
                        (bar_x - 0.8 + sel * 48.0).floor(),
                        (bar_y - 6.8).floor(),
                        58.0,
                        sh_px,
                    ],
                    sel_sp,
                    white,
                );
            }
        }

        self.atlas
            .emit_offhand_hud_quads(&mut nearest, &mut overlay, sw, sh, &hud.offhand_slot);

        // Real 9-slice Death Screen or Pause menu buttons into a dedicated top batch so HUD
        // sprites stay dimmed beneath the scrim. Only emit sprite buttons when font_ascii is
        // also present so sprite quads never cover fallback button labels.
        if !self.atlas.emit_death_screen_button_quads(
            &mut pause_buttons,
            sw,
            sh,
            hud.health,
            hud.container.cursor_px,
        ) && hud.paused
            && hud.health > 0.0
            && self.atlas.has_real_buttons()
            && self.atlas.has_font()
        {
            let u = menu_gui_scale(sw, sh, 0);
            let bw = 204.0 * u;
            let bh = 20.0 * u;
            let gap = 4.0 * u;
            let bx = (cx - bw * 0.5).floor();
            let y0 = (cy - 48.0 * u).floor();
            let cursor = hud.container.cursor_px;
            let items = [
                "Back to Game",
                "Options...",
                if hud.survival_physics {
                    "Mode: Survival"
                } else {
                    "Mode: Creative Fly"
                },
                "Save and Quit to Title",
                "Quit Game",
            ];
            for (idx, label) in items.iter().enumerate() {
                let iy = y0 + (idx as f32) * (bh + gap);
                let rect = [bx, iy, bw, bh];
                let hov = cursor[0] >= rect[0]
                    && cursor[0] <= rect[0] + rect[2]
                    && cursor[1] >= rect[1]
                    && cursor[1] <= rect[1] + rect[3];
                let sp = if hov {
                    self.atlas.button_hover
                } else {
                    self.atlas.button_normal
                };
                if let Some(sprite) = sp {
                    push_nine_slice(&mut pause_buttons, (sw, sh), rect, sprite, 3.0 * u, white);
                }
                if let Some(font_uv) = self.atlas.font_ascii {
                    let tw = measure_ascii(u, &self.atlas.ascii_widths, label);
                    let tx = (rect[0] + (rect[2] - tw) * 0.5).floor();
                    let ty = (rect[1] + (rect[3] - 8.0 * u) * 0.5).floor();
                    let col = if hov {
                        [255, 255, 160, 255]
                    } else {
                        [255, 255, 255, 255]
                    };
                    push_ascii_text(
                        &mut pause_buttons,
                        (sw, sh),
                        (tx, ty),
                        u,
                        font_uv,
                        &self.atlas.ascii_widths,
                        label,
                        col,
                    );
                }
            }
        }

        // Real Vanilla 16x16 item icons inside hotbar slots (rendered beneath Death/Pause overlays).
        if !self.atlas.item_sprites.is_empty() {
            let slot_px = 44.0f32;
            let gap_px = 4.0f32;
            let total_w = 9.0 * slot_px + 8.0 * gap_px + 12.0;
            let bar_x = ((sw - total_w) * 0.5).floor();
            let bar_y = (sh - slot_px - 22.0).max(64.0);
            for (i, slot) in hud.inventory_slots.iter().enumerate().take(9) {
                if slot.count > 0
                    && slot.item_id > 0
                    && let Some(uv) = self.atlas.item_uv_for_id(slot.item_id)
                {
                    let sx = bar_x + 6.0 + (i as f32) * (slot_px + gap_px) + 6.0;
                    let sy = bar_y + 6.0;
                    push_tex_rect(
                        &mut overlay,
                        (sw, sh),
                        [sx, sy, slot_px - 12.0, slot_px - 12.0],
                        uv,
                        white,
                    );
                }
            }
        }

        // Real Vanilla container background PNG + 16x16 item sprites when a container screen is open
        // (rendered beneath Death/Pause overlays so counts/glints never float over empty slots).
        if hud.container.open {
            self.atlas.emit_container_bg_quads(
                &mut container_bg,
                sw,
                sh,
                hud.container.menu,
                hud.container.recipe_book.open,
            );
        }
        if hud.container.open && !self.atlas.item_sprites.is_empty() {
            let s = container_gui_scale(sw, sh, hud.container.menu);
            for (sidx, [x, y, w, h]) in client_ui::container_slot_rects_with_recipe_book(
                sw,
                sh,
                hud.container.menu,
                hud.container.recipe_book.open,
            ) {
                if let Some(slot) = hud.container.slots.get(sidx)
                    && slot.count > 0
                    && slot.item_id > 0
                    && let Some(uv) = self.atlas.item_uv_for_id(slot.item_id)
                {
                    push_tex_rect(
                        &mut container_items,
                        (sw, sh),
                        [x + s, y + s, w - 2.0 * s, h - 2.0 * s],
                        uv,
                        white,
                    );
                }
            }
            if hud.container.carried.count > 0
                && hud.container.carried.item_id > 0
                && let Some(uv) = self.atlas.item_uv_for_id(hud.container.carried.item_id)
            {
                let [cxp, cyp] = hud.container.cursor_px;
                let item_sz = 16.0 * s;
                push_tex_rect(
                    &mut carried_item,
                    (sw, sh),
                    [
                        (cxp - item_sz * 0.5).floor(),
                        (cyp - item_sz * 0.5).floor(),
                        item_sz,
                        item_sz,
                    ],
                    uv,
                    white,
                );
            }
        }

        self.upload_batches(
            device,
            GuiTexBatches {
                nearest: &nearest,
                overlay: &overlay,
                container_bg: &container_bg,
                container_items: &container_items,
                carried_item: &carried_item,
                pause_buttons: &pause_buttons,
                linear: &[],
            },
        );
    }
}

fn pick_splash(splashes: &[String], anim_time: f32) -> &str {
    if splashes.is_empty() {
        return "Java 26.4.1!";
    }
    let idx = (anim_time.max(0.0) * 0.08) as usize;
    splashes[idx % splashes.len()].as_str()
}

#[allow(clippy::too_many_arguments)]
fn push_rotated_ascii_text(
    out: &mut Vec<UiTexVertex>,
    screen: (f32, f32),
    pivot: (f32, f32),
    scale: f32,
    angle_rad: f32,
    font_uv: UvRect,
    widths: &[u8; 128],
    text: &str,
    color: [u8; 4],
) {
    let (sw, sh) = screen;
    let (px, py) = pivot;
    let (sin_a, cos_a) = angle_rad.sin_cos();
    let shadow = [color[0] / 4, color[1] / 4, color[2] / 4, color[3]];
    let cell_u = (font_uv.u1 - font_uv.u0) / 16.0;
    let cell_v = (font_uv.v1 - font_uv.v0) / 16.0;
    let total_w = measure_ascii(scale, widths, text);
    let mut lx = -total_w * 0.5;
    let ly = -4.0 * scale;
    let xf = |x: f32, y: f32| -> [f32; 2] {
        let sx = px + x * cos_a - y * sin_a;
        let sy = py + x * sin_a + y * cos_a;
        [(sx / sw) * 2.0 - 1.0, 1.0 - (sy / sh) * 2.0]
    };
    let push_rot_quad = |out: &mut Vec<UiTexVertex>, r: [f32; 4], uv: UvRect, col: [u8; 4]| {
        let p0 = xf(r[0], r[1] + r[3]);
        let p1 = xf(r[0] + r[2], r[1] + r[3]);
        let p2 = xf(r[0] + r[2], r[1]);
        let p3 = xf(r[0], r[1]);
        out.extend_from_slice(&[
            UiTexVertex {
                pos_ndc: p0,
                uv: [uv.u0, uv.v1],
                color: col,
            },
            UiTexVertex {
                pos_ndc: p1,
                uv: [uv.u1, uv.v1],
                color: col,
            },
            UiTexVertex {
                pos_ndc: p2,
                uv: [uv.u1, uv.v0],
                color: col,
            },
            UiTexVertex {
                pos_ndc: p0,
                uv: [uv.u0, uv.v1],
                color: col,
            },
            UiTexVertex {
                pos_ndc: p2,
                uv: [uv.u1, uv.v0],
                color: col,
            },
            UiTexVertex {
                pos_ndc: p3,
                uv: [uv.u0, uv.v0],
                color: col,
            },
        ]);
    };
    for b in text.bytes() {
        if !(0x20..=0x7E).contains(&b) {
            continue;
        }
        let code = b as usize;
        let gw = f32::from(widths[code]);
        if code > 0x20 {
            let gx = (code % 16) as f32;
            let gy = (code / 16) as f32;
            let u0 = font_uv.u0 + gx * cell_u;
            let v0 = font_uv.v0 + gy * cell_v;
            let uv = UvRect {
                u0,
                v0,
                u1: u0 + cell_u,
                v1: v0 + cell_v,
                px_w: 8,
                px_h: 8,
            };
            push_rot_quad(
                out,
                [lx + scale, ly + scale, 8.0 * scale, 8.0 * scale],
                uv,
                shadow,
            );
            push_rot_quad(out, [lx, ly, 8.0 * scale, 8.0 * scale], uv, color);
        }
        lx += (gw + 1.0) * scale;
    }
}

fn push_tex_rect(
    out: &mut Vec<UiTexVertex>,
    screen: (f32, f32),
    rect: [f32; 4],
    uv: UvRect,
    color: [u8; 4],
) {
    let (sw, sh) = screen;
    let [x, y, w, h] = rect;
    let x0 = (x / sw) * 2.0 - 1.0;
    let x1 = ((x + w) / sw) * 2.0 - 1.0;
    let y0 = 1.0 - (y / sh) * 2.0;
    let y1 = 1.0 - ((y + h) / sh) * 2.0;
    out.extend_from_slice(&[
        UiTexVertex {
            pos_ndc: [x0, y1],
            uv: [uv.u0, uv.v1],
            color,
        },
        UiTexVertex {
            pos_ndc: [x1, y1],
            uv: [uv.u1, uv.v1],
            color,
        },
        UiTexVertex {
            pos_ndc: [x1, y0],
            uv: [uv.u1, uv.v0],
            color,
        },
        UiTexVertex {
            pos_ndc: [x0, y1],
            uv: [uv.u0, uv.v1],
            color,
        },
        UiTexVertex {
            pos_ndc: [x1, y0],
            uv: [uv.u1, uv.v0],
            color,
        },
        UiTexVertex {
            pos_ndc: [x0, y0],
            uv: [uv.u0, uv.v0],
            color,
        },
    ]);
}

fn push_nine_slice(
    out: &mut Vec<UiTexVertex>,
    screen: (f32, f32),
    rect: [f32; 4],
    sp: UvRect,
    border: f32,
    color: [u8; 4],
) {
    let [x, y, w, h] = rect;
    let b = border.min(w * 0.45).min(h * 0.45);
    let su = (sp.u1 - sp.u0) * (3.0 / (sp.px_w.max(8) as f32));
    let sv = (sp.v1 - sp.v0) * (3.0 / (sp.px_h.max(8) as f32));
    let xs = [x, x + b, x + w - b, x + w];
    let ys = [y, y + b, y + h - b, y + h];
    let us = [sp.u0, sp.u0 + su, sp.u1 - su, sp.u1];
    let vs = [sp.v0, sp.v0 + sv, sp.v1 - sv, sp.v1];
    for r in 0..3 {
        for c in 0..3 {
            let uv = UvRect {
                u0: us[c],
                v0: vs[r],
                u1: us[c + 1],
                v1: vs[r + 1],
                px_w: 1,
                px_h: 1,
            };
            push_tex_rect(
                out,
                screen,
                [xs[c], ys[r], xs[c + 1] - xs[c], ys[r + 1] - ys[r]],
                uv,
                color,
            );
        }
    }
}

fn measure_ascii(scale: f32, widths: &[u8; 128], text: &str) -> f32 {
    text.bytes()
        .filter(|b| (0x20..=0x7E).contains(b))
        .map(|b| (f32::from(widths[b as usize]) + 1.0) * scale)
        .sum()
}

#[allow(clippy::too_many_arguments)]
fn push_ascii_text(
    out: &mut Vec<UiTexVertex>,
    screen: (f32, f32),
    origin: (f32, f32),
    scale: f32,
    font_uv: UvRect,
    widths: &[u8; 128],
    text: &str,
    color: [u8; 4],
) {
    let shadow = [color[0] / 4, color[1] / 4, color[2] / 4, color[3]];
    let cell_u = (font_uv.u1 - font_uv.u0) / 16.0;
    let cell_v = (font_uv.v1 - font_uv.v0) / 16.0;
    let mut cx = origin.0.floor();
    let cy = origin.1.floor();
    for b in text.bytes() {
        if !(0x20..=0x7E).contains(&b) {
            continue;
        }
        let code = b as usize;
        let gw = f32::from(widths[code]);
        if code > 0x20 {
            let gx = (code % 16) as f32;
            let gy = (code / 16) as f32;
            let u0 = font_uv.u0 + gx * cell_u;
            let v0 = font_uv.v0 + gy * cell_v;
            let uv = UvRect {
                u0,
                v0,
                u1: u0 + cell_u,
                v1: v0 + cell_v,
                px_w: 8,
                px_h: 8,
            };
            push_tex_rect(
                out,
                screen,
                [cx + scale, cy + scale, 8.0 * scale, 8.0 * scale],
                uv,
                shadow,
            );
            push_tex_rect(out, screen, [cx, cy, 8.0 * scale, 8.0 * scale], uv, color);
        }
        cx += (gw + 1.0) * scale;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn test_atlas_with_all_21_containers() -> GuiAtlasMap {
        let mut packer = ShelfPacker::new(2048, 2048);
        let white_img = RawRgbaImage {
            width: 2,
            height: 2,
            rgba: vec![255u8; 16],
        };
        let white_pixel = packer.insert(&white_img);
        let mut container_bgs = HashMap::new();
        let entries: &[(&str, u32, u32)] = &[
            ("inventory", 256, 256),
            ("crafting_table", 256, 256),
            ("generic_54", 256, 256),
            ("shulker_box", 256, 256),
            ("furnace", 256, 256),
            ("blast_furnace", 256, 256),
            ("smoker", 256, 256),
            ("brewing_stand", 256, 256),
            ("enchanting_table", 256, 256),
            ("anvil", 256, 256),
            ("grindstone", 256, 256),
            ("smithing", 256, 256),
            ("beacon", 256, 256),
            ("villager", 512, 256),
            ("hopper", 256, 256),
            ("dispenser", 256, 256),
            ("crafter", 256, 256),
            ("loom", 256, 256),
            ("cartography_table", 256, 256),
            ("stonecutter", 256, 256),
            ("horse", 256, 256),
        ];
        for &(name, w, h) in entries {
            let img = RawRgbaImage {
                width: w,
                height: h,
                rgba: vec![200u8; (w as usize) * (h as usize) * 4],
            };
            let uv = packer
                .insert(&img)
                .expect("container fits in 2048x2048 atlas");
            container_bgs.insert(name.to_owned(), uv);
        }
        GuiAtlasMap {
            width: 2048,
            height: 2048,
            white_pixel,
            container_bgs,
            ..Default::default()
        }
    }

    #[test]
    fn all_21_container_bgs_pack_and_emit_valid_bounded_uvs() {
        let atlas = test_atlas_with_all_21_containers();
        assert_eq!(atlas.container_bgs.len(), 21);

        let menus: &[ContainerMenuKind] = &[
            ContainerMenuKind::Player,
            ContainerMenuKind::Crafting,
            ContainerMenuKind::GenericChest { rows: 1 },
            ContainerMenuKind::GenericChest { rows: 2 },
            ContainerMenuKind::Chest,
            ContainerMenuKind::GenericChest { rows: 4 },
            ContainerMenuKind::GenericChest { rows: 5 },
            ContainerMenuKind::DoubleChest,
            ContainerMenuKind::ShulkerBox,
            ContainerMenuKind::Generic3x3,
            ContainerMenuKind::Crafter,
            ContainerMenuKind::Hopper,
            ContainerMenuKind::Merchant,
            ContainerMenuKind::Furnace,
            ContainerMenuKind::Smoker,
            ContainerMenuKind::BlastFurnace,
            ContainerMenuKind::BrewingStand,
            ContainerMenuKind::Enchantment,
            ContainerMenuKind::Anvil,
            ContainerMenuKind::Grindstone,
            ContainerMenuKind::Smithing,
            ContainerMenuKind::Beacon,
            ContainerMenuKind::Loom,
            ContainerMenuKind::Cartography,
            ContainerMenuKind::Stonecutter,
            ContainerMenuKind::Mount { columns: 5 },
        ];
        for &menu in menus {
            let mut verts = Vec::new();
            assert!(
                atlas.emit_container_bg_quads(&mut verts, 1280.0, 720.0, menu, false),
                "missing bg for {menu:?}"
            );
            let expected_quads = if matches!(
                menu,
                ContainerMenuKind::GenericChest { .. } | ContainerMenuKind::Chest
            ) {
                3 // scrim + top + bottom slice
            } else {
                2 // scrim + panel
            };
            assert_eq!(verts.len(), expected_quads * 6, "quad count for {menu:?}");
            for v in &verts {
                assert!(
                    (0.0..=1.0).contains(&v.uv[0]) && (0.0..=1.0).contains(&v.uv[1]),
                    "UV out of bounds for {menu:?}: {:?}",
                    v.uv
                );
                assert!(
                    (-1.01..=1.01).contains(&v.pos_ndc[0])
                        && (-1.01..=1.01).contains(&v.pos_ndc[1]),
                    "NDC out of bounds for {menu:?}: {:?}",
                    v.pos_ndc
                );
            }
        }
        // Lectern has no runtime PNG in the 21 container_bgs and falls back cleanly.
        let mut verts = Vec::new();
        assert!(!atlas.emit_container_bg_quads(
            &mut verts,
            1280.0,
            720.0,
            ContainerMenuKind::Lectern,
            false
        ));
        assert!(verts.is_empty());
    }

    #[test]
    fn slider_uv_states_clamp_ratio_and_switch_hover_sprites() {
        let mut packer = ShelfPacker::new(256, 256);
        let mk = |p: &mut ShelfPacker, w, h| {
            p.insert(&RawRgbaImage {
                width: w,
                height: h,
                rgba: vec![255u8; (w as usize) * (h as usize) * 4],
            })
            .expect("sprite fits")
        };
        let atlas = GuiAtlasMap {
            width: 256,
            height: 256,
            slider_normal: Some(mk(&mut packer, 200, 20)),
            slider_hover: Some(mk(&mut packer, 200, 20)),
            slider_handle: Some(mk(&mut packer, 8, 20)),
            slider_handle_hover: Some(mk(&mut packer, 8, 20)),
            ..Default::default()
        };
        assert!(atlas.has_real_sliders());

        let slider_lo = UiSlider {
            rect: [100.0, 80.0, 200.0, 40.0],
            label: "FOV".into(),
            ratio: -0.5,
            kind: client_ui::MenuSliderKind::Fov,
        };
        let slider_hi = UiSlider {
            rect: [100.0, 80.0, 200.0, 40.0],
            label: "FOV".into(),
            ratio: 1.5,
            kind: client_ui::MenuSliderKind::Fov,
        };
        let mut norm = Vec::new();
        let mut hov = Vec::new();
        assert!(atlas.emit_slider_quads(&mut norm, 1280.0, 720.0, 2.0, &slider_lo, false));
        assert!(atlas.emit_slider_quads(&mut hov, 1280.0, 720.0, 2.0, &slider_hi, true));
        // 9-slice track (9 quads) + 9-slice handle (9 quads) = 18 quads = 108 verts.
        assert_eq!(norm.len(), 18 * 6);
        assert_eq!(hov.len(), 18 * 6);
        assert_ne!(norm[0].uv, hov[0].uv, "hover must switch track sprite");
        assert_ne!(norm[54].uv, hov[54].uv, "hover must switch handle sprite");
        // Clamped ratio 0.0 puts handle left edge at x=100; ratio 1.0 puts handle right edge at x=300.
        let lo_handle_min_x = norm[54..]
            .iter()
            .map(|v| v.pos_ndc[0])
            .fold(f32::INFINITY, f32::min);
        let hi_handle_max_x = hov[54..]
            .iter()
            .map(|v| v.pos_ndc[0])
            .fold(f32::NEG_INFINITY, f32::max);
        let exp_lo = (100.0 / 1280.0) * 2.0 - 1.0;
        let exp_hi = (300.0 / 1280.0) * 2.0 - 1.0;
        assert!((lo_handle_min_x - exp_lo).abs() < 1e-4);
        assert!((hi_handle_max_x - exp_hi).abs() < 1e-4);
    }

    #[test]
    fn recipe_book_shifts_container_bg_at_640x480_and_offhand_emits_frame_and_icon() {
        let atlas = test_atlas_with_all_21_containers();
        for (sw, sh, expect_shift) in [(640.0, 480.0, false), (640.0, 640.0, true)] {
            let mut closed = Vec::new();
            let mut open = Vec::new();
            assert!(atlas.emit_container_bg_quads(
                &mut closed,
                sw,
                sh,
                ContainerMenuKind::Crafting,
                false
            ));
            assert!(atlas.emit_container_bg_quads(
                &mut open,
                sw,
                sh,
                ContainerMenuKind::Crafting,
                true
            ));
            // Quad 0 is the full-screen scrim; quad 1 starts at vertex 6 (the container panel).
            assert_eq!(closed.len(), 12);
            assert_eq!(open.len(), 12);
            let closed_min_x = closed[6..]
                .iter()
                .map(|v| v.pos_ndc[0])
                .fold(f32::INFINITY, f32::min);
            let open_min_x = open[6..]
                .iter()
                .map(|v| v.pos_ndc[0])
                .fold(f32::INFINITY, f32::min);
            let expected_open_px = client_ui::container_panel_bounds_with_recipe_book(
                sw,
                sh,
                ContainerMenuKind::Crafting,
                true,
            )[0];
            let expected_open_ndc = (expected_open_px / sw) * 2.0 - 1.0;
            if expect_shift {
                assert!(
                    open_min_x > closed_min_x,
                    "open recipe book must shift container panel right at {sw}x{sh}"
                );
            } else {
                assert!(
                    (open_min_x - closed_min_x).abs() < 1e-4,
                    "640x480 at scale 1x fits side-by-side without shift"
                );
            }
            assert!((open_min_x - expected_open_ndc).abs() < 1e-4);
        }

        let mut packer = ShelfPacker::new(512, 512);
        let mk = |p: &mut ShelfPacker, w, h| {
            p.insert(&RawRgbaImage {
                width: w,
                height: h,
                rgba: vec![255u8; (w as usize) * (h as usize) * 4],
            })
            .expect("sprite fits")
        };
        let white_pixel = Some(mk(&mut packer, 2, 2));
        let offhand_sp = Some(mk(&mut packer, 29, 24));
        let item_uv = mk(&mut packer, 16, 16);
        let shield_def =
            solara_data::generated_items::by_key("minecraft:shield").expect("shield item exists");
        let mut item_sprites = HashMap::new();
        item_sprites.insert("shield".to_owned(), item_uv);
        let mut hud_atlas = GuiAtlasMap {
            width: 512,
            height: 512,
            hud_hotbar: Some(mk(&mut packer, 182, 22)),
            hud_hotbar_sel: Some(mk(&mut packer, 24, 24)),
            hud_crosshair: Some(mk(&mut packer, 15, 15)),
            hud_xp_bg: Some(mk(&mut packer, 182, 5)),
            hud_xp_fill: Some(mk(&mut packer, 182, 5)),
            heart_container: Some(mk(&mut packer, 9, 9)),
            heart_full: Some(mk(&mut packer, 9, 9)),
            food_empty: Some(mk(&mut packer, 9, 9)),
            food_full: Some(mk(&mut packer, 9, 9)),
            hud_hotbar_offhand_left: offhand_sp,
            white_pixel,
            item_sprites,
            ..Default::default()
        };
        let slot = UiSlotDisplay {
            item_id: shield_def.id,
            count: 1,
            ..Default::default()
        };
        let mut nearest = Vec::new();
        let mut overlay = Vec::new();
        hud_atlas.emit_offhand_hud_quads(&mut nearest, &mut overlay, 1280.0, 720.0, &slot);
        assert_eq!(nearest.len(), 6, "offhand sprite emits 1 quad");
        assert_eq!(overlay.len(), 6, "offhand item icon emits 1 quad");

        // Fallback frame when hotbar_offhand_left is absent emits 3 beveled rects (no sprite).
        hud_atlas.hud_hotbar_offhand_left = None;
        nearest.clear();
        overlay.clear();
        hud_atlas.emit_offhand_hud_quads(&mut nearest, &mut overlay, 1280.0, 720.0, &slot);
        assert_eq!(nearest.len(), 18, "fallback beveled frame emits 3 quads");
        assert_eq!(overlay.len(), 6, "offhand item icon still emits 1 quad");
        // Empty offhand emits nothing.
        nearest.clear();
        overlay.clear();
        hud_atlas.emit_offhand_hud_quads(
            &mut nearest,
            &mut overlay,
            1280.0,
            720.0,
            &UiSlotDisplay::default(),
        );
        assert!(nearest.is_empty() && overlay.is_empty());

        // Death Screen buttons emit 9-slice + label quads and switch hover sprite cleanly.
        hud_atlas.button_normal = Some(mk(&mut packer, 200, 20));
        hud_atlas.button_hover = Some(mk(&mut packer, 200, 20));
        hud_atlas.button_disabled = Some(mk(&mut packer, 200, 20));
        hud_atlas.font_ascii = Some(mk(&mut packer, 128, 128));
        let respawn_rect = client_ui::death_screen_buttons(1280.0, 720.0)[0].rect;
        let mut ds_idle = Vec::new();
        let mut ds_hov = Vec::new();
        assert!(!hud_atlas.emit_death_screen_button_quads(
            &mut ds_idle,
            1280.0,
            720.0,
            20.0,
            [0.0, 0.0]
        ));
        assert!(hud_atlas.emit_death_screen_button_quads(
            &mut ds_idle,
            1280.0,
            720.0,
            0.0,
            [0.0, 0.0]
        ));
        assert!(hud_atlas.emit_death_screen_button_quads(
            &mut ds_hov,
            1280.0,
            720.0,
            0.0,
            [
                respawn_rect[0] + respawn_rect[2] * 0.5,
                respawn_rect[1] + respawn_rect[3] * 0.5,
            ]
        ));
        assert!(!ds_idle.is_empty() && ds_idle.len() == ds_hov.len());
        assert_ne!(ds_idle[0].uv, ds_hov[0].uv);
    }
}
