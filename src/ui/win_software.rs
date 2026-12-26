//! Backend render CPU murni Rust untuk Windows (Win32 GDI `SetDIBitsToDevice` + `winit` + `egui-winit`).
//!
//! Menghapus kebutuhan konteks OpenGL (`glow` / `glutin` / WGL) di Windows sehingga driver GPU
//! 3D desktop seperti `nvoglv64.dll` (~38 MB) dan `nvgpucomp64.dll` (~32 MB) beserta buffer
//! command/VRAM driver (~55 MB) **tidak pernah dimuat** ke dalam proses Simpan.
//!
//! Hasilnya:
//! - Pemakaian RAM di Task Manager turun drastis dari ~84 MB menjadi belasan MB.
//! - 0% CPU saat diam (`ControlFlow::Wait`), ~1–3 ms per frame saat aktif.
//! - Tetap berjalan 100% mulus di PC lawas, VM, maupun RDP tanpa driver OpenGL 3.2.
//! - Mipmap CPU bawaan menjaga thumbnail HD 720p tetap super tajam tanpa gerigi.

use std::collections::HashMap;
use std::ffi::c_void;
use std::sync::Arc;
use std::time::{Duration, Instant};

use egui::epaint::{ImageData, ImageDelta, Mesh, Primitive, Vertex};
use egui::{Context, Pos2, TextureFilter, TextureId, TextureOptions, ViewportId};
use winit::application::ApplicationHandler;
use winit::dpi::LogicalSize;
use winit::event::WindowEvent;
use winit::event_loop::{ActiveEventLoop, ControlFlow, EventLoop, EventLoopProxy};
use winit::raw_window_handle::{HasWindowHandle, RawWindowHandle};
use winit::window::{Icon, Window, WindowAttributes, WindowId};

use crate::ui::image_decode::decode_rgba_image;
use crate::ui::SimpanApp;

// ---------------------------------------------------------------------------
// FFI Win32 minimal (gdi32, user32, dwmapi, kernel32) — 0 crate tambahan
// ---------------------------------------------------------------------------

#[repr(C)]
struct BitmapInfoHeader {
    bi_size: u32,
    bi_width: i32,
    bi_height: i32,
    bi_planes: u16,
    bi_bit_count: u16,
    bi_compression: u32,
    bi_size_image: u32,
    bi_x_pels_per_meter: i32,
    bi_y_pels_per_meter: i32,
    bi_clr_used: u32,
    bi_clr_important: u32,
}

#[link(name = "user32")]
extern "system" {
    fn GetDC(hwnd: isize) -> isize;
    fn ReleaseDC(hwnd: isize, hdc: isize) -> i32;
}

#[link(name = "gdi32")]
extern "system" {
    fn SetDIBitsToDevice(
        hdc: isize,
        x_dest: i32,
        y_dest: i32,
        w: u32,
        h: u32,
        x_src: i32,
        y_src: i32,
        start_scan: u32,
        c_lines: u32,
        lpv_bits: *const c_void,
        lpbmi: *const BitmapInfoHeader,
        color_use: u32,
    ) -> i32;
}

#[link(name = "dwmapi")]
extern "system" {
    fn DwmSetWindowAttribute(
        hwnd: isize,
        dw_attribute: u32,
        pv_attribute: *const c_void,
        cb_attribute: u32,
    ) -> i32;
}

#[link(name = "kernel32")]
extern "system" {
    fn GetCurrentProcess() -> isize;
    fn GetProcessHeap() -> isize;
    fn HeapCompact(h_heap: isize, dw_flags: u32) -> usize;
    fn SetProcessWorkingSetSize(
        h_process: isize,
        dw_minimum_working_set_size: usize,
        dw_maximum_working_set_size: usize,
    ) -> i32;
}

fn hwnd_of(window: &Window) -> Option<isize> {
    match window.window_handle().ok()?.as_raw() {
        RawWindowHandle::Win32(h) => Some(h.hwnd.get()),
        _ => None,
    }
}

/// Menyelaraskan warna titlebar Windows 10/11 (gelap atau terang) sesuai tema Simpan.
fn apply_win32_dark_titlebar(window: &Window, dark: bool) {
    let Some(hwnd) = hwnd_of(window) else {
        return;
    };
    let val: i32 = i32::from(dark);
    unsafe {
        // DWMWA_USE_IMMERSIVE_DARK_MODE = 20 (Win11 & Win10 20H1+), fallback 19 (Win10 1903)
        let hr = DwmSetWindowAttribute(hwnd, 20, (&val as *const i32).cast(), 4);
        if hr < 0 {
            let _ = DwmSetWindowAttribute(hwnd, 19, (&val as *const i32).cast(), 4);
        }
    }
}

/// Menyalin framebuffer BGRA top-down langsung ke DC jendela Win32 tanpa GPU driver.
fn present_bgra_to_hwnd(window: &Window, width: usize, height: usize, pixels: &[[u8; 4]]) {
    if width == 0 || height == 0 || pixels.len() < width * height {
        return;
    }
    let Some(hwnd) = hwnd_of(window) else {
        return;
    };
    let bmi = BitmapInfoHeader {
        bi_size: std::mem::size_of::<BitmapInfoHeader>() as u32,
        bi_width: width as i32,
        bi_height: -(height as i32), // top-down DIB
        bi_planes: 1,
        bi_bit_count: 32,
        bi_compression: 0, // BI_RGB
        bi_size_image: 0,
        bi_x_pels_per_meter: 0,
        bi_y_pels_per_meter: 0,
        bi_clr_used: 0,
        bi_clr_important: 0,
    };
    unsafe {
        let hdc = GetDC(hwnd);
        if hdc != 0 {
            let _ = SetDIBitsToDevice(
                hdc,
                0,
                0,
                width as u32,
                height as u32,
                0,
                0,
                0,
                height as u32,
                pixels.as_ptr().cast(),
                &bmi,
                0, // DIB_RGB_COLORS
            );
            let _ = ReleaseDC(hwnd, hdc);
        }
    }
}

/// Memadatkan segmen heap Windows yang sudah dibebaskan lalu mengembalikan halaman RAM
/// sementara hasil startup/unduhan kembali ke OS agar Task Manager selalu seramping mungkin.
fn trim_process_working_set() {
    unsafe {
        let heap = GetProcessHeap();
        if heap != 0 {
            let _ = HeapCompact(heap, 0);
        }
        let _ = SetProcessWorkingSetSize(GetCurrentProcess(), usize::MAX, usize::MAX);
    }
}

// ---------------------------------------------------------------------------
// Tekstur CPU (BGRA premultiplied + mipmap piramida untuk thumbnail HD tajam)
// ---------------------------------------------------------------------------

struct MipLevel {
    width: usize,
    height: usize,
    pixels: Vec<[u8; 4]>,
}

struct CpuTexture {
    mips: Vec<MipLevel>,
    uv_zero: [u8; 4],
    options: TextureOptions,
}

impl CpuTexture {
    fn from_image_data(image: &ImageData, options: TextureOptions) -> Self {
        let ImageData::Color(color_img) = image;
        let width = color_img.size[0];
        let height = color_img.size[1];
        let mut pixels = Vec::with_capacity(color_img.pixels.len());
        for c in &color_img.pixels {
            pixels.push([c.b(), c.g(), c.r(), c.a()]);
        }
        let uv_zero = pixels.first().copied().unwrap_or([255, 255, 255, 255]);
        let mut tex = Self {
            mips: vec![MipLevel {
                width,
                height,
                pixels,
            }],
            uv_zero,
            options,
        };
        tex.rebuild_mipmaps_if_needed();
        tex
    }

    fn update_subrect(&mut self, pos: [usize; 2], image: &ImageData) {
        let ImageData::Color(color_img) = image;
        let [sw, sh] = color_img.size;
        let Some(base) = self.mips.first_mut() else {
            return;
        };
        let [px, py] = pos;
        for y in 0..sh {
            let dy = py + y;
            if dy >= base.height {
                break;
            }
            let src_row = &color_img.pixels[y * sw..(y + 1) * sw];
            let dst_off = dy * base.width + px;
            let copy_w = sw.min(base.width.saturating_sub(px));
            for x in 0..copy_w {
                let c = src_row[x];
                base.pixels[dst_off + x] = [c.b(), c.g(), c.r(), c.a()];
            }
        }
        if let Some(&first) = base.pixels.first() {
            self.uv_zero = first;
        }
        self.rebuild_mipmaps_if_needed();
    }

    fn rebuild_mipmaps_if_needed(&mut self) {
        self.mips.truncate(1);
        if self.options.mipmap_mode.is_none() {
            return;
        }
        // Cukup 1 tingkat mipmap (½ ukuran) bila sisi terpanjang > 180 px: hemat RAM & tetap tajam.
        for _ in 0..2 {
            let prev = self.mips.last().expect("mip 0 selalu ada");
            if prev.width.max(prev.height) <= 180 {
                break;
            }
            let nw = (prev.width / 2).max(1);
            let nh = (prev.height / 2).max(1);
            let mut next = vec![[0u8; 4]; nw * nh];
            for y in 0..nh {
                let sy0 = (y * 2).min(prev.height - 1);
                let sy1 = (sy0 + 1).min(prev.height - 1);
                for x in 0..nw {
                    let sx0 = (x * 2).min(prev.width - 1);
                    let sx1 = (sx0 + 1).min(prev.width - 1);
                    let p00 = prev.pixels[sy0 * prev.width + sx0];
                    let p10 = prev.pixels[sy0 * prev.width + sx1];
                    let p01 = prev.pixels[sy1 * prev.width + sx0];
                    let p11 = prev.pixels[sy1 * prev.width + sx1];
                    next[y * nw + x] = [
                        ((p00[0] as u16 + p10[0] as u16 + p01[0] as u16 + p11[0] as u16 + 2) >> 2)
                            as u8,
                        ((p00[1] as u16 + p10[1] as u16 + p01[1] as u16 + p11[1] as u16 + 2) >> 2)
                            as u8,
                        ((p00[2] as u16 + p10[2] as u16 + p01[2] as u16 + p11[2] as u16 + 2) >> 2)
                            as u8,
                        ((p00[3] as u16 + p10[3] as u16 + p01[3] as u16 + p11[3] as u16 + 2) >> 2)
                            as u8,
                    ];
                }
            }
            self.mips.push(MipLevel {
                width: nw,
                height: nh,
                pixels: next,
            });
        }
    }

    #[inline(always)]
    fn base_size(&self) -> (f32, f32) {
        let b = &self.mips[0];
        (b.width as f32, b.height as f32)
    }

    #[inline(always)]
    fn select_mip(&self, texel_step: f32) -> &MipLevel {
        if self.mips.len() <= 1 || texel_step <= 1.35 {
            return &self.mips[0];
        }
        let level = (texel_step.log2().floor().max(0.0) as usize).min(self.mips.len() - 1);
        &self.mips[level]
    }

    #[inline(always)]
    fn sample_level_bilinear(&self, mip: &MipLevel, u: f32, v: f32) -> [u8; 4] {
        if u == 0.0 && v == 0.0 {
            return self.uv_zero;
        }
        let w = mip.width as i32;
        let h = mip.height as i32;
        if w <= 0 || h <= 0 {
            return [255, 255, 255, 255];
        }

        let sx = u * (w as f32) - 0.5;
        let sy = v * (h as f32) - 0.5;
        let x0 = sx.floor() as i32;
        let y0 = sy.floor() as i32;
        let fx = ((sx - x0 as f32) * 256.0) as u32;
        let fy = ((sy - y0 as f32) * 256.0) as u32;

        let x0c = x0.clamp(0, w - 1) as usize;
        let y0c = y0.clamp(0, h - 1) as usize;
        let c00 = mip.pixels[y0c * mip.width + x0c];

        if self.options.magnification == TextureFilter::Nearest || (fx == 0 && fy == 0) {
            return c00;
        }

        let x1c = (x0 + 1).clamp(0, w - 1) as usize;
        let y1c = (y0 + 1).clamp(0, h - 1) as usize;
        let c10 = mip.pixels[y0c * mip.width + x1c];
        let c01 = mip.pixels[y1c * mip.width + x0c];
        let c11 = mip.pixels[y1c * mip.width + x1c];

        let ifx = 256 - fx;
        let ify = 256 - fy;
        let w00 = ifx * ify;
        let w10 = fx * ify;
        let w01 = ifx * fy;
        let w11 = fx * fy;

        [
            ((c00[0] as u32 * w00
                + c10[0] as u32 * w10
                + c01[0] as u32 * w01
                + c11[0] as u32 * w11
                + 32768)
                >> 16) as u8,
            ((c00[1] as u32 * w00
                + c10[1] as u32 * w10
                + c01[1] as u32 * w01
                + c11[1] as u32 * w11
                + 32768)
                >> 16) as u8,
            ((c00[2] as u32 * w00
                + c10[2] as u32 * w10
                + c01[2] as u32 * w01
                + c11[2] as u32 * w11
                + 32768)
                >> 16) as u8,
            ((c00[3] as u32 * w00
                + c10[3] as u32 * w10
                + c01[3] as u32 * w01
                + c11[3] as u32 * w11
                + 32768)
                >> 16) as u8,
        ]
    }
}

// ---------------------------------------------------------------------------
// Rasterizer Software CPU untuk egui Mesh (BGRA premultiplied Porter-Duff Over)
// ---------------------------------------------------------------------------

#[inline(always)]
fn div255(x: u32) -> u8 {
    (((x + 128) * 257) >> 16) as u8
}

#[inline(always)]
fn mul_bgra(a: [u8; 4], b: [u8; 4]) -> [u8; 4] {
    if b == [255, 255, 255, 255] {
        return a;
    }
    if a == [255, 255, 255, 255] {
        return b;
    }
    [
        div255(a[0] as u32 * b[0] as u32),
        div255(a[1] as u32 * b[1] as u32),
        div255(a[2] as u32 * b[2] as u32),
        div255(a[3] as u32 * b[3] as u32),
    ]
}

/// Blending Porter-Duff Source-Over premultiplied: `dst = src + dst * (1 - src.a)`.
#[inline(always)]
fn blend_over(src: [u8; 4], dst: [u8; 4]) -> [u8; 4] {
    let sa = src[3];
    if sa == 255 {
        return src;
    }
    if sa == 0 && src[0] == 0 && src[1] == 0 && src[2] == 0 {
        return dst;
    }
    let inv_a = 255 - sa as u32;
    [
        src[0].saturating_add(div255(dst[0] as u32 * inv_a)),
        src[1].saturating_add(div255(dst[1] as u32 * inv_a)),
        src[2].saturating_add(div255(dst[2] as u32 * inv_a)),
        sa.saturating_add(div255(dst[3] as u32 * inv_a)),
    ]
}

#[inline(always)]
fn vertex_bgra(v: &Vertex) -> [u8; 4] {
    [v.color.b(), v.color.g(), v.color.r(), v.color.a()]
}

#[inline(always)]
fn edge_fn(ax: f32, ay: f32, bx: f32, by: f32, px: f32, py: f32) -> f32 {
    (bx - ax) * (py - ay) - (by - ay) * (px - ax)
}

#[inline(always)]
fn is_top_left(ax: f32, ay: f32, bx: f32, by: f32) -> bool {
    let dy = by - ay;
    let dx = bx - ax;
    dy < 0.0 || (dy == 0.0 && dx > 0.0)
}

struct SoftwareRenderer {
    width: usize,
    height: usize,
    framebuffer: Vec<[u8; 4]>,
    textures: HashMap<TextureId, CpuTexture>,
}

impl SoftwareRenderer {
    fn new() -> Self {
        Self {
            width: 0,
            height: 0,
            framebuffer: Vec::new(),
            textures: HashMap::new(),
        }
    }

    fn resize(&mut self, width: usize, height: usize) {
        if self.width != width || self.height != height {
            self.width = width;
            self.height = height;
            self.framebuffer
                .resize(width * height, [0x1C, 0x1C, 0x1C, 0xFF]);
            // Lepaskan kelebihan kapasitas bila jendela dikecilkan
            if self.framebuffer.capacity() > width * height + 262_144 {
                self.framebuffer.shrink_to_fit();
            }
        }
    }

    fn release_framebuffer(&mut self) {
        self.width = 0;
        self.height = 0;
        self.framebuffer = Vec::new();
    }

    fn apply_texture_delta(&mut self, id: TextureId, delta: &ImageDelta) {
        if let Some(pos) = delta.pos {
            if let Some(tex) = self.textures.get_mut(&id) {
                tex.update_subrect(pos, &delta.image);
                return;
            }
        }
        let tex = CpuTexture::from_image_data(&delta.image, delta.options);
        self.textures.insert(id, tex);
    }

    fn free_texture(&mut self, id: TextureId) {
        self.textures.remove(&id);
    }

    fn clear(&mut self, rgb: [u8; 3]) {
        self.framebuffer.fill([rgb[2], rgb[1], rgb[0], 0xFF]);
    }

    fn paint_primitives(
        &mut self,
        primitives: &[egui::ClippedPrimitive],
        pixels_per_point: f32,
        clear_rgb: [u8; 3],
    ) {
        if self.width == 0 || self.height == 0 {
            return;
        }
        self.clear(clear_rgb);

        let fb_w = self.width as i32;
        let fb_h = self.height as i32;

        for cp in primitives {
            let Primitive::Mesh(mesh) = &cp.primitive else {
                continue;
            };
            let min_x = (cp.clip_rect.min.x * pixels_per_point)
                .floor()
                .clamp(0.0, fb_w as f32) as i32;
            let min_y = (cp.clip_rect.min.y * pixels_per_point)
                .floor()
                .clamp(0.0, fb_h as f32) as i32;
            let max_x = (cp.clip_rect.max.x * pixels_per_point)
                .ceil()
                .clamp(0.0, fb_w as f32) as i32;
            let max_y = (cp.clip_rect.max.y * pixels_per_point)
                .ceil()
                .clamp(0.0, fb_h as f32) as i32;

            if min_x >= max_x || min_y >= max_y {
                continue;
            }

            let Some(tex) = self.textures.get(&mesh.texture_id) else {
                continue;
            };
            draw_mesh(
                &mut self.framebuffer,
                self.width,
                mesh,
                tex,
                pixels_per_point,
                [min_x, min_y, max_x, max_y],
            );
        }
    }
}

struct AxisAlignedQuad {
    rect: [f32; 4],
    uv_rect: [f32; 4],
    color: [u8; 4],
    uv_varies: bool,
}

/// Memeriksa apakah 2 segitiga berurutan membentuk persegi panjang sejajar sumbu (axis-aligned quad)
/// dengan warna vertex seragam — jalur cepat untuk 90%+ widget, teks, dan thumbnail `egui`.
#[allow(clippy::too_many_arguments)]
fn try_extract_axis_aligned_quad(
    v0: &Vertex,
    v1: &Vertex,
    v2: &Vertex,
    v3: &Vertex,
    v4: &Vertex,
    v5: &Vertex,
    ppp: f32,
) -> Option<AxisAlignedQuad> {
    let c0 = vertex_bgra(v0);
    if vertex_bgra(v1) != c0
        || vertex_bgra(v2) != c0
        || vertex_bgra(v3) != c0
        || vertex_bgra(v4) != c0
        || vertex_bgra(v5) != c0
    {
        return None;
    }

    let verts = [v0, v1, v2, v3, v4, v5];
    let mut min_x = f32::INFINITY;
    let mut min_y = f32::INFINITY;
    let mut max_x = f32::NEG_INFINITY;
    let mut max_y = f32::NEG_INFINITY;
    for v in verts {
        let px = v.pos.x * ppp;
        let py = v.pos.y * ppp;
        min_x = min_x.min(px);
        min_y = min_y.min(py);
        max_x = max_x.max(px);
        max_y = max_y.max(py);
    }

    if max_x - min_x <= 0.0 || max_y - min_y <= 0.0 {
        return None;
    }

    // Pastikan setiap vertex berada tepat di salah satu dari 4 sudut kotak, dan semua 4 sudut muncul
    let eps = 0.01;
    let mut corner_uv: [Option<Pos2>; 4] = [None; 4]; // 0=TL, 1=TR, 2=BL, 3=BR
    for v in verts {
        let px = v.pos.x * ppp;
        let py = v.pos.y * ppp;
        let is_left = (px - min_x).abs() <= eps;
        let is_right = (px - max_x).abs() <= eps;
        let is_top = (py - min_y).abs() <= eps;
        let is_bottom = (py - max_y).abs() <= eps;
        let idx = match (is_left, is_right, is_top, is_bottom) {
            (true, false, true, false) => 0,
            (false, true, true, false) => 1,
            (true, false, false, true) => 2,
            (false, true, false, true) => 3,
            _ => return None,
        };
        if let Some(prev_uv) = corner_uv[idx] {
            if (prev_uv.x - v.uv.x).abs() > 1e-5 || (prev_uv.y - v.uv.y).abs() > 1e-5 {
                return None;
            }
        } else {
            corner_uv[idx] = Some(v.uv);
        }
    }

    let uv_tl = corner_uv[0]?;
    let uv_tr = corner_uv[1]?;
    let uv_bl = corner_uv[2]?;
    let uv_br = corner_uv[3]?;

    // Verifikasi pemetaan UV tidak terputar (axis-aligned UV)
    if (uv_tl.y - uv_tr.y).abs() > 1e-5
        || (uv_bl.y - uv_br.y).abs() > 1e-5
        || (uv_tl.x - uv_bl.x).abs() > 1e-5
        || (uv_tr.x - uv_br.x).abs() > 1e-5
    {
        return None;
    }

    // Verifikasi kedua segitiga benar-benar menutupi seluruh luas kotak (bukan segitiga tumpang tindih)
    let a1 = edge_fn(
        v0.pos.x * ppp,
        v0.pos.y * ppp,
        v1.pos.x * ppp,
        v1.pos.y * ppp,
        v2.pos.x * ppp,
        v2.pos.y * ppp,
    )
    .abs();
    let a2 = edge_fn(
        v3.pos.x * ppp,
        v3.pos.y * ppp,
        v4.pos.x * ppp,
        v4.pos.y * ppp,
        v5.pos.x * ppp,
        v5.pos.y * ppp,
    )
    .abs();
    let expected = 2.0 * (max_x - min_x) * (max_y - min_y);
    if ((a1 + a2) - expected).abs() > 0.5 {
        return None;
    }

    let uv_varies = (uv_tl.x - uv_tr.x).abs() > 1e-6 || (uv_tl.y - uv_bl.y).abs() > 1e-6;
    Some(AxisAlignedQuad {
        rect: [min_x, min_y, max_x, max_y],
        uv_rect: [uv_tl.x, uv_tl.y, uv_br.x, uv_br.y],
        color: c0,
        uv_varies,
    })
}

fn draw_mesh(
    fb: &mut [[u8; 4]],
    fb_w: usize,
    mesh: &Mesh,
    tex: &CpuTexture,
    ppp: f32,
    clip: [i32; 4],
) {
    let indices = &mesh.indices;
    let vertices = &mesh.vertices;
    if indices.len() < 3 || vertices.is_empty() {
        return;
    }

    let [cx0, cy0, cx1, cy1] = clip;
    let mut i = 0usize;

    while i + 2 < indices.len() {
        let i0 = indices[i] as usize;
        let i1 = indices[i + 1] as usize;
        let i2 = indices[i + 2] as usize;
        if i0 >= vertices.len() || i1 >= vertices.len() || i2 >= vertices.len() {
            i += 3;
            continue;
        }

        // Jalur cepat 1 & 2: gabungkan pasangan segitiga persegi panjang sejajar sumbu
        if i + 5 < indices.len() {
            let i3 = indices[i + 3] as usize;
            let i4 = indices[i + 4] as usize;
            let i5 = indices[i + 5] as usize;
            if i3 < vertices.len() && i4 < vertices.len() && i5 < vertices.len() {
                if let Some(quad) = try_extract_axis_aligned_quad(
                    &vertices[i0],
                    &vertices[i1],
                    &vertices[i2],
                    &vertices[i3],
                    &vertices[i4],
                    &vertices[i5],
                    ppp,
                ) {
                    draw_axis_aligned_quad(
                        fb,
                        fb_w,
                        quad.rect,
                        quad.uv_rect,
                        quad.color,
                        quad.uv_varies,
                        tex,
                        clip,
                    );
                    i += 6;
                    continue;
                }
            }
        }

        // Jalur umum 3: rasterisasi segitiga barycentric (sudut bulat, ikon vektor, bayangan)
        draw_triangle(
            fb,
            fb_w,
            &vertices[i0],
            &vertices[i1],
            &vertices[i2],
            tex,
            ppp,
            [cx0, cy0, cx1, cy1],
        );
        i += 3;
    }
}

#[allow(clippy::too_many_arguments)]
fn draw_axis_aligned_quad(
    fb: &mut [[u8; 4]],
    fb_w: usize,
    rect: [f32; 4],
    uv_rect: [f32; 4],
    col: [u8; 4],
    uv_varies: bool,
    tex: &CpuTexture,
    clip: [i32; 4],
) {
    let [rx0, ry0, rx1, ry1] = rect;
    let [cx0, cy0, cx1, cy1] = clip;

    // Aturan pusat piksel (x + 0.5 in [rx0, rx1)) identik dengan rasterizer GPU/top-left
    let x_start = ((rx0 - 0.5).ceil() as i32).max(cx0);
    let x_end = ((rx1 - 0.5).ceil() as i32).min(cx1);
    let y_start = ((ry0 - 0.5).ceil() as i32).max(cy0);
    let y_end = ((ry1 - 0.5).ceil() as i32).min(cy1);

    if x_start >= x_end || y_start >= y_end {
        return;
    }

    if !uv_varies {
        // Jalur super cepat: warna datar solid atau transparan
        let texel = tex.sample_level_bilinear(&tex.mips[0], uv_rect[0], uv_rect[1]);
        let solid = mul_bgra(col, texel);
        if solid == [0, 0, 0, 0] {
            return;
        }
        let xs = x_start as usize;
        let xe = x_end as usize;
        if solid[3] == 255 {
            for y in y_start..y_end {
                let row_off = (y as usize) * fb_w;
                fb[row_off + xs..row_off + xe].fill(solid);
            }
        } else {
            for y in y_start..y_end {
                let row_off = (y as usize) * fb_w;
                for px in &mut fb[row_off + xs..row_off + xe] {
                    *px = blend_over(solid, *px);
                }
            }
        }
        return;
    }

    // Jalur cepat bertekstur (glyph teks font atlas & gambar thumbnail bermipmap)
    let rw = rx1 - rx0;
    let rh = ry1 - ry0;
    let du_dx = (uv_rect[2] - uv_rect[0]) / rw;
    let dv_dy = (uv_rect[3] - uv_rect[1]) / rh;
    let (tw, th) = tex.base_size();
    let texel_step = (du_dx * tw).abs().max((dv_dy * th).abs());
    let mip = tex.select_mip(texel_step);

    let is_white_tint = col == [255, 255, 255, 255];

    for y in y_start..y_end {
        let py = y as f32 + 0.5;
        let v = uv_rect[1] + (py - ry0) * dv_dy;
        let row_off = (y as usize) * fb_w;
        let mut u = uv_rect[0] + ((x_start as f32 + 0.5) - rx0) * du_dx;

        for x in x_start..x_end {
            let texel = tex.sample_level_bilinear(mip, u, v);
            let src = if is_white_tint {
                texel
            } else {
                mul_bgra(col, texel)
            };
            if src != [0, 0, 0, 0] {
                let idx = row_off + (x as usize);
                fb[idx] = blend_over(src, fb[idx]);
            }
            u += du_dx;
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn draw_triangle(
    fb: &mut [[u8; 4]],
    fb_w: usize,
    va: &Vertex,
    vb: &Vertex,
    vc: &Vertex,
    tex: &CpuTexture,
    ppp: f32,
    clip: [i32; 4],
) {
    let x0 = va.pos.x * ppp;
    let y0 = va.pos.y * ppp;
    let mut x1 = vb.pos.x * ppp;
    let mut y1 = vb.pos.y * ppp;
    let mut x2 = vc.pos.x * ppp;
    let mut y2 = vc.pos.y * ppp;

    let c0 = vertex_bgra(va);
    let mut c1 = vertex_bgra(vb);
    let mut c2 = vertex_bgra(vc);

    let u0 = va.uv.x;
    let v0 = va.uv.y;
    let mut u1 = vb.uv.x;
    let mut v1 = vb.uv.y;
    let mut u2 = vc.uv.x;
    let mut v2 = vc.uv.y;

    let mut area = edge_fn(x0, y0, x1, y1, x2, y2);
    if area.abs() < 1e-4 {
        return;
    }
    if area < 0.0 {
        std::mem::swap(&mut x1, &mut x2);
        std::mem::swap(&mut y1, &mut y2);
        std::mem::swap(&mut c1, &mut c2);
        std::mem::swap(&mut u1, &mut u2);
        std::mem::swap(&mut v1, &mut v2);
        area = -area;
    }

    let [cx0, cy0, cx1, cy1] = clip;
    let min_x = (x0.min(x1).min(x2).floor() as i32).max(cx0);
    let max_x = (x0.max(x1).max(x2).ceil() as i32).min(cx1);
    let min_y = (y0.min(y1).min(y2).floor() as i32).max(cy0);
    let max_y = (y0.max(y1).max(y2).ceil() as i32).min(cy1);

    if min_x >= max_x || min_y >= max_y {
        return;
    }

    let inv_area = 1.0 / area;
    let col_varies = c0 != c1 || c0 != c2;
    let uv_varies = (u0 - u1).abs() > 1e-6
        || (u0 - u2).abs() > 1e-6
        || (v0 - v1).abs() > 1e-6
        || (v0 - v2).abs() > 1e-6;

    let const_tex = if !uv_varies {
        tex.sample_level_bilinear(&tex.mips[0], u0, v0)
    } else {
        [255, 255, 255, 255]
    };

    // Pilih tingkat mipmap berdasarkan turunan UV terhadap layar (untuk thumbnail bersudut bulat)
    let mip = if uv_varies && tex.mips.len() > 1 {
        let (tw, th) = tex.base_size();
        let du_dx = ((y1 - y2) * (u0 - u2) + (y2 - y0) * (u1 - u2)) * inv_area;
        let dv_dx = ((y1 - y2) * (v0 - v2) + (y2 - y0) * (v1 - v2)) * inv_area;
        let du_dy = ((x2 - x1) * (u0 - u2) + (x0 - x2) * (u1 - u2)) * inv_area;
        let dv_dy = ((x2 - x1) * (v0 - v2) + (x0 - x2) * (v1 - v2)) * inv_area;
        let step_x = (du_dx * tw).hypot(dv_dx * th);
        let step_y = (du_dy * tw).hypot(dv_dy * th);
        tex.select_mip(step_x.max(step_y))
    } else {
        &tex.mips[0]
    };

    // Bias aturan top-left agar sisi bersama antar segitiga tidak menggandakan alpha
    let b0 = if is_top_left(x1, y1, x2, y2) {
        0.0
    } else {
        -1e-5
    };
    let b1 = if is_top_left(x2, y2, x0, y0) {
        0.0
    } else {
        -1e-5
    };
    let b2 = if is_top_left(x0, y0, x1, y1) {
        0.0
    } else {
        -1e-5
    };

    let step_w0_x = -(y2 - y1);
    let step_w1_x = -(y0 - y2);
    let step_w2_x = -(y1 - y0);

    let step_w0_y = x2 - x1;
    let step_w1_y = x0 - x2;
    let step_w2_y = x1 - x0;

    let start_px = min_x as f32 + 0.5;
    let start_py = min_y as f32 + 0.5;

    let mut row_w0 = edge_fn(x1, y1, x2, y2, start_px, start_py);
    let mut row_w1 = edge_fn(x2, y2, x0, y0, start_px, start_py);
    let mut row_w2 = edge_fn(x0, y0, x1, y1, start_px, start_py);

    let const_src = if !col_varies && !uv_varies {
        mul_bgra(c0, const_tex)
    } else {
        [0, 0, 0, 0]
    };

    for y in min_y..max_y {
        let mut w0 = row_w0;
        let mut w1 = row_w1;
        let mut w2 = row_w2;
        let row_off = (y as usize) * fb_w;

        for x in min_x..max_x {
            if w0 + b0 >= 0.0 && w1 + b1 >= 0.0 && w2 + b2 >= 0.0 {
                let src = if !col_varies && !uv_varies {
                    const_src
                } else {
                    let l0 = w0 * inv_area;
                    let l1 = w1 * inv_area;
                    let l2 = w2 * inv_area;

                    let vc = if col_varies {
                        [
                            (c0[0] as f32 * l0 + c1[0] as f32 * l1 + c2[0] as f32 * l2 + 0.5)
                                .clamp(0.0, 255.0) as u8,
                            (c0[1] as f32 * l0 + c1[1] as f32 * l1 + c2[1] as f32 * l2 + 0.5)
                                .clamp(0.0, 255.0) as u8,
                            (c0[2] as f32 * l0 + c1[2] as f32 * l1 + c2[2] as f32 * l2 + 0.5)
                                .clamp(0.0, 255.0) as u8,
                            (c0[3] as f32 * l0 + c1[3] as f32 * l1 + c2[3] as f32 * l2 + 0.5)
                                .clamp(0.0, 255.0) as u8,
                        ]
                    } else {
                        c0
                    };

                    let tc = if uv_varies {
                        let u = u0 * l0 + u1 * l1 + u2 * l2;
                        let v = v0 * l0 + v1 * l1 + v2 * l2;
                        tex.sample_level_bilinear(mip, u, v)
                    } else {
                        const_tex
                    };

                    mul_bgra(vc, tc)
                };

                if src != [0, 0, 0, 0] {
                    let idx = row_off + (x as usize);
                    fb[idx] = blend_over(src, fb[idx]);
                }
            }
            w0 += step_w0_x;
            w1 += step_w1_x;
            w2 += step_w2_x;
        }

        row_w0 += step_w0_y;
        row_w1 += step_w1_y;
        row_w2 += step_w2_y;
    }
}

// ---------------------------------------------------------------------------
// Host Jendela `winit` + `egui-winit` Tanpa GPU Driver
// ---------------------------------------------------------------------------

#[derive(Debug)]
enum UserEvent {
    RequestRepaint { delay: Duration },
}

struct WindowsSoftwareHost {
    proxy: EventLoopProxy<UserEvent>,
    icon_png: &'static [u8],
    window: Option<Arc<Window>>,
    egui_ctx: Context,
    egui_state: Option<egui_winit::State>,
    app: Option<SimpanApp>,
    renderer: SoftwareRenderer,
    next_repaint: Option<Instant>,
    last_dark_titlebar: Option<bool>,
    memory_trim_at: Option<Instant>,
    was_active_work: bool,
}

impl WindowsSoftwareHost {
    fn new(proxy: EventLoopProxy<UserEvent>, icon_png: &'static [u8]) -> Self {
        let egui_ctx = Context::default();
        let repaint_proxy = proxy.clone();
        egui_ctx.set_request_repaint_callback(move |info| {
            let _ = repaint_proxy.send_event(UserEvent::RequestRepaint { delay: info.delay });
        });

        Self {
            proxy,
            icon_png,
            window: None,
            egui_ctx,
            egui_state: None,
            app: None,
            renderer: SoftwareRenderer::new(),
            next_repaint: None,
            last_dark_titlebar: None,
            memory_trim_at: Some(Instant::now() + Duration::from_secs(2)),
            was_active_work: false,
        }
    }

    fn schedule_memory_trim(&mut self, delay: Duration) {
        let target = Instant::now() + delay;
        self.memory_trim_at = Some(match self.memory_trim_at {
            Some(prev) => prev.min(target),
            None => target,
        });
    }

    fn schedule_repaint(&mut self, delay: Duration) {
        if delay.is_zero() {
            self.next_repaint = None;
            if let Some(window) = &self.window {
                window.request_redraw();
            }
        } else {
            let target = Instant::now() + delay;
            self.next_repaint = Some(match self.next_repaint {
                Some(prev) => prev.min(target),
                None => target,
            });
        }
    }

    fn render_frame(&mut self) {
        let (Some(window), Some(egui_state), Some(app)) = (
            self.window.as_ref(),
            self.egui_state.as_mut(),
            self.app.as_mut(),
        ) else {
            return;
        };

        let size = window.inner_size();
        if size.width == 0 || size.height == 0 {
            return;
        }

        let raw_input = egui_state.take_egui_input(window);
        let full_output = self.egui_ctx.run(raw_input, |ctx| {
            app.render_ui(ctx);
        });

        // Selaraskan warna titlebar Win10/11 bila pengguna mengubah tema Gelap <-> Terang
        let is_dark = app.is_dark_theme();
        if self.last_dark_titlebar != Some(is_dark) {
            apply_win32_dark_titlebar(window, is_dark);
            self.last_dark_titlebar = Some(is_dark);
        }

        egui_state.handle_platform_output(window, full_output.platform_output);

        for (id, delta) in &full_output.textures_delta.set {
            self.renderer.apply_texture_delta(*id, delta);
        }

        let pixels_per_point = full_output.pixels_per_point;
        let clipped_primitives = self
            .egui_ctx
            .tessellate(full_output.shapes, pixels_per_point);

        let w = size.width as usize;
        let h = size.height as usize;
        self.renderer.resize(w, h);
        self.renderer
            .paint_primitives(&clipped_primitives, pixels_per_point, app.bg_canvas_rgb());
        present_bgra_to_hwnd(window, w, h, &self.renderer.framebuffer);

        for id in &full_output.textures_delta.free {
            self.renderer.free_texture(*id);
        }

        let active_now = app.has_active_work();
        let explicit_trim = app.take_memory_trim_request();

        if let Some(vp) = full_output.viewport_output.get(&ViewportId::ROOT) {
            if vp.repaint_delay.is_zero() {
                window.request_redraw();
            } else if vp.repaint_delay < Duration::from_secs(3600) {
                self.schedule_repaint(vp.repaint_delay);
            }
        }

        // Jadwalkan pembersihan pool TLS + pemadatan heap + trim RAM otomatis begitu seluruh
        // unduhan selesai (2,5 detik kemudian agar thread blocking Tokio juga sudah tuntas berhenti)
        // atau ketika pengguna berhenti berinteraksi (idle 3,5 detik).
        if explicit_trim || (self.was_active_work && !active_now) {
            self.schedule_memory_trim(Duration::from_millis(2500));
        } else if !active_now && self.memory_trim_at.is_none() {
            self.memory_trim_at = Some(Instant::now() + Duration::from_millis(3500));
        }
        self.was_active_work = active_now;
    }
}

impl ApplicationHandler<UserEvent> for WindowsSoftwareHost {
    fn resumed(&mut self, event_loop: &ActiveEventLoop) {
        if self.window.is_some() {
            return;
        }

        let mut attrs = WindowAttributes::default()
            .with_title("Simpan")
            .with_inner_size(LogicalSize::new(720.0_f64, 780.0_f64))
            .with_min_inner_size(LogicalSize::new(560.0_f64, 520.0_f64));

        if let Ok((w, h, rgba)) = decode_rgba_image(self.icon_png, None) {
            if let Ok(icon) = Icon::from_rgba(rgba, w, h) {
                attrs = attrs.with_window_icon(Some(icon));
            }
        }

        let window = Arc::new(
            event_loop
                .create_window(attrs)
                .expect("gagal membuat jendela utama Simpan"),
        );

        let app = SimpanApp::new_with_context(self.egui_ctx.clone());
        let is_dark = app.is_dark_theme();
        apply_win32_dark_titlebar(&window, is_dark);
        self.last_dark_titlebar = Some(is_dark);

        let egui_state = egui_winit::State::new(
            self.egui_ctx.clone(),
            ViewportId::ROOT,
            &window,
            Some(window.scale_factor() as f32),
            None,
            Some(2048),
        );

        window.request_redraw();
        self.window = Some(window);
        self.egui_state = Some(egui_state);
        self.app = Some(app);
        let _ = &self.proxy;
    }

    fn user_event(&mut self, _event_loop: &ActiveEventLoop, event: UserEvent) {
        match event {
            UserEvent::RequestRepaint { delay } => self.schedule_repaint(delay),
        }
    }

    fn window_event(
        &mut self,
        event_loop: &ActiveEventLoop,
        _window_id: WindowId,
        event: WindowEvent,
    ) {
        if matches!(event, WindowEvent::CloseRequested) {
            if let Some(app) = self.app.as_mut() {
                app.shutdown();
            }
            event_loop.exit();
            return;
        }

        let mut needs_redraw = false;
        let mut trimmed_on_minimize = false;

        if let (Some(window), Some(egui_state)) = (self.window.as_ref(), self.egui_state.as_mut()) {
            let resp = egui_state.on_window_event(window, &event);
            if resp.repaint {
                needs_redraw = true;
            }
            match &event {
                WindowEvent::Resized(new_size) => {
                    if new_size.width == 0 || new_size.height == 0 {
                        trimmed_on_minimize = true;
                    } else {
                        needs_redraw = true;
                    }
                }
                WindowEvent::ScaleFactorChanged { .. } | WindowEvent::Focused(_) => {
                    needs_redraw = true;
                }
                WindowEvent::RedrawRequested => {
                    self.render_frame();
                    return;
                }
                _ => {}
            }
        }

        if trimmed_on_minimize {
            self.renderer.release_framebuffer();
            if let Some(app) = self.app.as_mut() {
                app.compact_idle_caches();
            }
            trim_process_working_set();
        }
        if needs_redraw {
            if let Some(window) = &self.window {
                window.request_redraw();
            }
        }
    }

    fn about_to_wait(&mut self, event_loop: &ActiveEventLoop) {
        let now = Instant::now();

        if let Some(trim_at) = self.memory_trim_at {
            if now >= trim_at {
                self.memory_trim_at = None;
                let still_active = self.app.as_ref().is_some_and(SimpanApp::has_active_work);
                if !still_active {
                    let evicted_textures = self
                        .app
                        .as_mut()
                        .is_some_and(SimpanApp::compact_idle_caches);
                    if evicted_textures {
                        // Minta 1 redraw agar `egui` mengirim `textures_delta.free` ke `SoftwareRenderer`,
                        // lalu jadwalkan trim lanjutan 400 ms kemudian setelah memori piksel dilepas.
                        if let Some(window) = &self.window {
                            window.request_redraw();
                        }
                        self.schedule_memory_trim(Duration::from_millis(400));
                    } else {
                        if self.next_repaint.is_none() {
                            self.renderer.release_framebuffer();
                        }
                        trim_process_working_set();
                    }
                }
            }
        }

        if let Some(due) = self.next_repaint {
            if now >= due {
                self.next_repaint = None;
                if let Some(window) = &self.window {
                    window.request_redraw();
                }
            }
        }

        let wake = match (self.next_repaint, self.memory_trim_at) {
            (Some(a), Some(b)) => Some(a.min(b)),
            (Some(a), None) => Some(a),
            (None, Some(b)) => Some(b),
            (None, None) => None,
        };

        if let Some(t) = wake {
            event_loop.set_control_flow(ControlFlow::WaitUntil(t));
        } else {
            event_loop.set_control_flow(ControlFlow::Wait);
        }
    }
}

/// Menjalankan aplikasi desktop Simpan di Windows menggunakan backend CPU Win32 GDI murni
/// (tanpa OpenGL / tanpa driver GPU 3D di memori).
pub fn run_windows_app(icon_png: &'static [u8]) -> Result<(), String> {
    let event_loop = EventLoop::<UserEvent>::with_user_event()
        .build()
        .map_err(|err| format!("Gagal memulai event loop Windows: {err}"))?;
    let proxy = event_loop.create_proxy();
    let mut host = WindowsSoftwareHost::new(proxy, icon_png);
    event_loop
        .run_app(&mut host)
        .map_err(|err| format!("Event loop Windows berhenti dengan galat: {err}"))?;

    if let Some(mut app) = host.app.take() {
        app.shutdown();
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use egui::{pos2, Color32, ColorImage};

    #[test]
    fn premultiplied_porter_duff_over_blends_accurately() {
        // Opaque source overwrites destination directly
        assert_eq!(
            blend_over([10, 20, 30, 255], [90, 90, 90, 255]),
            [10, 20, 30, 255]
        );
        // Transparent zero leaves destination untouched
        assert_eq!(
            blend_over([0, 0, 0, 0], [40, 50, 60, 255]),
            [40, 50, 60, 255]
        );
        // 50% premultiplied white over black -> ~128 gray
        let mid = blend_over([128, 128, 128, 128], [0, 0, 0, 255]);
        assert_eq!(mid, [128, 128, 128, 255]);
    }

    #[test]
    fn software_renderer_paints_solid_axis_aligned_quad_without_seams() {
        let mut r = SoftwareRenderer::new();
        r.resize(16, 16);
        let white_img = ColorImage::filled([2, 2], Color32::WHITE);
        r.apply_texture_delta(
            TextureId::Managed(0),
            &ImageDelta::full(white_img, TextureOptions::LINEAR),
        );

        let mut mesh = Mesh::with_texture(TextureId::Managed(0));
        let cyan = Color32::from_rgb(0x00, 0xC1, 0xCD);
        mesh.vertices = vec![
            Vertex {
                pos: pos2(2.0, 2.0),
                uv: pos2(0.0, 0.0),
                color: cyan,
            },
            Vertex {
                pos: pos2(10.0, 2.0),
                uv: pos2(0.0, 0.0),
                color: cyan,
            },
            Vertex {
                pos: pos2(2.0, 10.0),
                uv: pos2(0.0, 0.0),
                color: cyan,
            },
            Vertex {
                pos: pos2(10.0, 10.0),
                uv: pos2(0.0, 0.0),
                color: cyan,
            },
        ];
        mesh.indices = vec![0, 1, 2, 1, 3, 2];

        let prim = egui::ClippedPrimitive {
            clip_rect: egui::Rect::from_min_max(pos2(0.0, 0.0), pos2(16.0, 16.0)),
            primitive: Primitive::Mesh(mesh),
        };
        r.paint_primitives(&[prim], 1.0, [0x1C, 0x1C, 0x1C]);

        // Inside quad: cyan in BGRA ([0xCD, 0xC1, 0x00, 0xFF])
        assert_eq!(r.framebuffer[5 * 16 + 5], [0xCD, 0xC1, 0x00, 0xFF]);
        // Outside quad: canvas dark gray
        assert_eq!(r.framebuffer[0], [0x1C, 0x1C, 0x1C, 0xFF]);
    }

    #[test]
    fn cpu_texture_generates_mipmap_pyramid_for_hd_thumbnails() {
        let img = ColorImage::filled([256, 128], Color32::from_rgb(200, 100, 50));
        let opts = TextureOptions {
            mipmap_mode: Some(TextureFilter::Linear),
            ..TextureOptions::LINEAR
        };
        let tex = CpuTexture::from_image_data(&ImageData::Color(Arc::new(img)), opts);
        assert_eq!(tex.mips.len(), 2);
        assert_eq!((tex.mips[0].width, tex.mips[0].height), (256, 128));
        assert_eq!((tex.mips[1].width, tex.mips[1].height), (128, 64));
    }
}
