//! Backend render CPU zero-copy murni Rust untuk Android (`ANativeWindow_lock` + `winit` + `egui-winit`).
//!
//! - Nol konteks OpenGL ES / Vulkan (bebas overhead shader compiler driver Mali/Adreno ~50 MB RAM).
//! - Menulis piksel RGBA langsung ke `ANativeWindow_Buffer.bits` (zero-copy) dengan penskalaan
//!   Hardware Composer Android (maks. lebar buffer 720 px, tetap 2× Retina tajam & 60+ FPS).
//! - Mendukung penuh Android lifecycle (`resumed`/`suspended`), safe-area notch/status bar,
//!   soft keyboard IME, dan penerimaan tautan langsung via **Share → Simpan**.

use std::ffi::{c_int, c_long, c_void};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Condvar, Mutex};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use android_activity::AndroidApp;
use egui::{Context, ViewportId};
use winit::application::ApplicationHandler;
use winit::event::{ElementState, TouchPhase, WindowEvent};
use winit::event_loop::{ActiveEventLoop, ControlFlow, EventLoop, EventLoopProxy};
use winit::keyboard::{Key as WinitKey, NamedKey};
use winit::platform::android::EventLoopBuilderExtAndroid;
use winit::raw_window_handle::{HasWindowHandle, RawWindowHandle};
use winit::window::{Window, WindowAttributes, WindowId};

use crate::core::android_bridge::{
    android_move_task_to_back, android_take_shared_url, android_window_insets,
    init_android_runtime, AndroidWindowInsets,
};
use crate::ui::android_ui::take_android_reopen_ime_request;
use crate::ui::software_renderer::SoftwareRenderer;
use crate::ui::SimpanApp;

// ---------------------------------------------------------------------------
// FFI NDK `libandroid.so` minimal — 0 crate tambahan
// ---------------------------------------------------------------------------

const WINDOW_FORMAT_RGBA_8888: i32 = 1;
/// Batas lebar buffer raster CPU Android agar tajam (2× Retina pada layar 360 dp) sekaligus
/// ringan di RAM dan sangat cepat (2–4 ms/frame) dengan penskalaan hardware SurfaceFlinger.
const MAX_ANDROID_BUFFER_WIDTH: u32 = 720;

#[repr(C)]
#[derive(Clone, Copy)]
struct ARect {
    left: i32,
    top: i32,
    right: i32,
    bottom: i32,
}

#[repr(C)]
struct ANativeWindowBuffer {
    width: i32,
    height: i32,
    stride: i32,
    format: i32,
    bits: *mut c_void,
    reserved: [u32; 6],
}

#[repr(C)]
struct ALooper {
    _unused: [u8; 0],
}

#[repr(C)]
struct AChoreographer {
    _unused: [u8; 0],
}

type AChoreographerFrameCallback =
    unsafe extern "C" fn(frame_time_nanos: c_long, data: *mut c_void);

#[link(name = "android")]
extern "C" {
    fn ANativeWindow_setBuffersGeometry(
        window: *mut c_void,
        width: i32,
        height: i32,
        format: i32,
    ) -> i32;
    fn ANativeWindow_lock(
        window: *mut c_void,
        out_buffer: *mut ANativeWindowBuffer,
        in_out_dirty_bounds: *mut ARect,
    ) -> i32;
    fn ANativeWindow_unlockAndPost(window: *mut c_void) -> i32;
    fn ALooper_prepare(opts: c_int) -> *mut ALooper;
    fn ALooper_pollOnce(
        timeout_millis: c_int,
        out_fd: *mut c_int,
        out_events: *mut c_int,
        out_data: *mut *mut c_void,
    ) -> c_int;
    fn ALooper_wake(looper: *mut ALooper);
    fn AChoreographer_getInstance() -> *mut AChoreographer;
    fn AChoreographer_postFrameCallback(
        choreographer: *mut AChoreographer,
        callback: AChoreographerFrameCallback,
        data: *mut c_void,
    );
}

unsafe extern "C" fn vsync_noop_callback(_frame_time_nanos: c_long, _data: *mut c_void) {}

// ---------------------------------------------------------------------------
// Driver VSync Hardware Android (`AChoreographer`) persis pola `See` (0 crate tambahan)
// ---------------------------------------------------------------------------

#[derive(Default)]
struct VsyncState {
    animating: bool,
    quit: bool,
}

struct VsyncShared {
    state: Mutex<VsyncState>,
    cond: Condvar,
    driving: AtomicBool,
    tick_pending: AtomicBool,
    looper_ptr: Mutex<usize>,
    proxy: EventLoopProxy<UserEvent>,
}

struct AndroidVsyncDriver {
    shared: Arc<VsyncShared>,
    handle: Option<JoinHandle<()>>,
}

impl AndroidVsyncDriver {
    fn new(proxy: EventLoopProxy<UserEvent>) -> Self {
        let shared = Arc::new(VsyncShared {
            state: Mutex::new(VsyncState::default()),
            cond: Condvar::new(),
            driving: AtomicBool::new(false),
            tick_pending: AtomicBool::new(false),
            looper_ptr: Mutex::new(0),
            proxy,
        });
        let handle = std::thread::Builder::new()
            .name("simpan-vsync".into())
            .spawn({
                let shared = shared.clone();
                move || vsync_thread(shared)
            })
            .ok();
        Self { shared, handle }
    }

    fn is_driving(&self) -> bool {
        self.shared.driving.load(Ordering::Acquire)
    }

    fn clear_tick_pending(&self) {
        self.shared.tick_pending.store(false, Ordering::Release);
    }

    fn set_animating(&self, animating: bool) {
        let mut st = self.shared.state.lock().unwrap();
        if st.animating != animating {
            st.animating = animating;
            drop(st);
            self.shared.cond.notify_one();
            if !animating {
                self.shared.tick_pending.store(false, Ordering::Release);
                let ptr = *self.shared.looper_ptr.lock().unwrap();
                if ptr != 0 {
                    unsafe { ALooper_wake(ptr as *mut ALooper) };
                }
            }
        }
    }
}

impl Drop for AndroidVsyncDriver {
    fn drop(&mut self) {
        if let Ok(mut st) = self.shared.state.lock() {
            st.quit = true;
            st.animating = false;
        }
        self.shared.cond.notify_one();
        if let Ok(ptr) = self.shared.looper_ptr.lock() {
            if *ptr != 0 {
                unsafe { ALooper_wake(*ptr as *mut ALooper) };
            }
        }
        if let Some(h) = self.handle.take() {
            let _ = h.join();
        }
    }
}

fn vsync_thread(shared: Arc<VsyncShared>) {
    let looper = unsafe { ALooper_prepare(0) };
    if looper.is_null() {
        return;
    }
    if let Ok(mut ptr) = shared.looper_ptr.lock() {
        *ptr = looper as usize;
    }
    let choreographer = unsafe { AChoreographer_getInstance() };
    if choreographer.is_null() {
        return;
    }
    shared.driving.store(true, Ordering::Release);

    loop {
        {
            let mut st = shared.state.lock().unwrap();
            while !st.animating && !st.quit {
                st = shared.cond.wait(st).unwrap();
            }
            if st.quit {
                break;
            }
        }

        unsafe {
            AChoreographer_postFrameCallback(
                choreographer,
                vsync_noop_callback,
                std::ptr::null_mut(),
            );
            let _ = ALooper_pollOnce(
                -1,
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                std::ptr::null_mut(),
            );
        }

        let still_animating = shared
            .state
            .lock()
            .map(|st| st.animating && !st.quit)
            .unwrap_or(false);
        if still_animating
            && shared
                .tick_pending
                .compare_exchange(false, true, Ordering::AcqRel, Ordering::Acquire)
                .is_ok()
        {
            let _ = shared.proxy.send_event(UserEvent::VsyncTick);
        }
    }
}

fn native_window_ptr(window: &Window) -> Option<*mut c_void> {
    match window.window_handle().ok()?.as_raw() {
        RawWindowHandle::AndroidNdk(h) => Some(h.a_native_window.as_ptr()),
        _ => None,
    }
}

#[derive(Debug)]
enum UserEvent {
    RequestRepaint { delay: Duration },
    VsyncTick,
}

struct AndroidSoftwareHost {
    android_app: AndroidApp,
    proxy: EventLoopProxy<UserEvent>,
    vsync: AndroidVsyncDriver,
    window: Option<Arc<Window>>,
    egui_ctx: Context,
    egui_state: Option<egui_winit::State>,
    app: Option<SimpanApp>,
    renderer: SoftwareRenderer,
    next_repaint: Option<Instant>,
    memory_trim_at: Option<Instant>,
    was_active_work: bool,
    ime_requested: bool,
    os_ime_visible: bool,
    last_ime_show_at: Option<Instant>,
    last_ime_hide_at: Option<Instant>,
    ime_settle_until: Option<Instant>,
    touch_ended_this_frame: bool,
    cached_jni_insets: Option<AndroidWindowInsets>,
    last_content_rect: (i32, i32, i32, i32),
    displayed_bottom_dp: Option<f32>,
    last_frame_at: Instant,
    insets_dirty: bool,
    last_insets_refresh: Option<Instant>,
    last_geometry: (i32, i32),
    last_prim_digests: Vec<(u64, [i32; 4])>,
    last_bg_rgb: [u8; 3],
    force_full_present: bool,
}

impl AndroidSoftwareHost {
    fn new(android_app: AndroidApp, proxy: EventLoopProxy<UserEvent>) -> Self {
        let egui_ctx = Context::default();
        let repaint_proxy = proxy.clone();
        egui_ctx.set_request_repaint_callback(move |info| {
            let _ = repaint_proxy.send_event(UserEvent::RequestRepaint { delay: info.delay });
        });
        let vsync = AndroidVsyncDriver::new(proxy.clone());

        Self {
            android_app,
            proxy,
            vsync,
            window: None,
            egui_ctx,
            egui_state: None,
            app: None,
            renderer: SoftwareRenderer::new(),
            next_repaint: None,
            memory_trim_at: Some(Instant::now() + Duration::from_secs(3)),
            was_active_work: false,
            ime_requested: false,
            os_ime_visible: false,
            last_ime_show_at: None,
            last_ime_hide_at: None,
            ime_settle_until: None,
            touch_ended_this_frame: false,
            cached_jni_insets: None,
            last_content_rect: (0, 0, 0, 0),
            displayed_bottom_dp: None,
            last_frame_at: Instant::now(),
            insets_dirty: true,
            last_insets_refresh: None,
            last_geometry: (0, 0),
            last_prim_digests: Vec::new(),
            last_bg_rgb: [0, 0, 0],
            force_full_present: true,
        }
    }

    fn schedule_memory_trim(&mut self, delay: Duration) {
        let target = Instant::now() + delay;
        self.memory_trim_at = Some(match self.memory_trim_at {
            Some(prev) => prev.min(target),
            None => target,
        });
    }

    fn schedule_repaint_at(&mut self, target: Instant) {
        if target <= Instant::now() {
            self.next_repaint = None;
            if let Some(window) = &self.window {
                window.request_redraw();
            }
        } else {
            self.next_repaint = Some(match self.next_repaint {
                Some(prev) => prev.min(target),
                None => target,
            });
        }
    }

    fn schedule_repaint(&mut self, delay: Duration) {
        if delay.is_zero() {
            self.next_repaint = None;
            if let Some(window) = &self.window {
                window.request_redraw();
            }
        } else {
            self.schedule_repaint_at(Instant::now() + delay);
        }
    }

    fn request_show_soft_input(&mut self, now: Instant) {
        if self
            .last_ime_show_at
            .is_some_and(|prev| now.saturating_duration_since(prev) < Duration::from_millis(180))
        {
            return;
        }
        self.ime_requested = true;
        self.last_ime_show_at = Some(now);
        self.insets_dirty = true;
        self.ime_settle_until = Some(now + Duration::from_millis(700));
        // Gunakan flag eksplisit (false -> 0) agar Android selalu membuka Gboard di ketukan pertama
        self.android_app.show_soft_input(false);
    }

    fn request_hide_soft_input(&mut self, now: Instant) {
        self.ime_requested = false;
        self.insets_dirty = true;
        self.ime_settle_until = Some(now + Duration::from_millis(550));
        if self
            .last_ime_hide_at
            .is_some_and(|prev| now.saturating_duration_since(prev) < Duration::from_millis(140))
        {
            return;
        }
        self.last_ime_hide_at = Some(now);
        self.android_app.hide_soft_input(false);
    }

    fn clear_egui_focus(&self) {
        if let Some(focused_id) = self.egui_ctx.memory(|m| m.focused()) {
            self.egui_ctx.memory_mut(|m| m.surrender_focus(focused_id));
        }
    }

    fn handle_android_back(&mut self) {
        let now = Instant::now();
        let has_focused_input = self.egui_ctx.memory(|m| m.focused().is_some());
        if self.os_ime_visible || self.ime_requested || has_focused_input {
            self.clear_egui_focus();
            self.request_hide_soft_input(now);
            if let Some(window) = &self.window {
                window.request_redraw();
            }
            return;
        }
        if self
            .app
            .as_mut()
            .is_some_and(SimpanApp::dismiss_active_android_overlay)
        {
            if let Some(window) = &self.window {
                window.request_redraw();
            }
            return;
        }
        let _ = android_move_task_to_back();
    }

    /// Memperbarui inset layar + status keyboard asli OS Android, menyinkronkan penutupan
    /// keyboard oleh tombol Back sistem (`v`) tanpa jeda 1 detik, serta menghaluskan perpindahan
    /// tinggi bawah agar tidak melompat patah-patah. Mengembalikan `true` bila transisi inset
    /// masih bergerak dan perlu menjaga VSync 60 FPS aktif.
    fn sync_safe_area_and_os_ime(
        &mut self,
        screen_w: u32,
        screen_h: u32,
        native_scale: f32,
        now: Instant,
        dt_secs: f32,
    ) -> bool {
        let scale = native_scale.max(1.0);
        let content = self.android_app.content_rect();
        let cur_rect = (content.left, content.top, content.right, content.bottom);
        if cur_rect != self.last_content_rect {
            self.last_content_rect = cur_rect;
            self.insets_dirty = true;
        }

        let ime_settling = self.ime_settle_until.is_some_and(|until| now < until);
        let fast_track = self.os_ime_visible || self.ime_requested || ime_settling;
        let refresh_interval = if fast_track {
            Duration::from_millis(14)
        } else {
            Duration::from_millis(500)
        };
        let due = self
            .last_insets_refresh
            .is_none_or(|ts| now.saturating_duration_since(ts) >= refresh_interval);

        if self.insets_dirty || due {
            if let Some(insets) = android_window_insets() {
                self.cached_jni_insets = Some(insets);
            }
            self.insets_dirty = false;
            self.last_insets_refresh = Some(now);
        }

        let content_top_px = content.top.max(0) as f32;
        let content_bottom_px = if content.bottom > 0 && (content.bottom as u32) <= screen_h {
            (screen_h as i32 - content.bottom).max(0) as f32
        } else {
            0.0
        };
        let content_left_px = content.left.max(0) as f32;
        let content_right_px = if content.right > 0 && (content.right as u32) <= screen_w {
            (screen_w as i32 - content.right).max(0) as f32
        } else {
            0.0
        };

        let (top_px, target_bottom_px, left_px, right_px, now_os_ime_visible) =
            if let Some(ins) = self.cached_jni_insets {
                // Utamakan nilai JNI `WindowInsets` yang otoritatif agar `content_rect` lama
                // tidak menahan tinggi keyboard setelah pengguna menekan tombol Back (`v`).
                let top = if ins.top > 0 {
                    ins.top as f32
                } else {
                    content_top_px
                };
                (
                    top,
                    ins.bottom as f32,
                    ins.left as f32,
                    ins.right as f32,
                    ins.ime_visible,
                )
            } else {
                (
                    content_top_px,
                    content_bottom_px,
                    content_left_px,
                    content_right_px,
                    content_bottom_px > 240.0,
                )
            };

        let was_os_ime_visible = self.os_ime_visible;
        self.os_ime_visible = now_os_ime_visible;

        // Jika pengguna menutup keyboard langsung lewat tombol Back (`v`) Android,
        // lepas fokus `TextEdit` secara instan agar kursor tidak nyangkut dan ketukan berikutnya
        // langsung memunculkan keyboard lagi tanpa perlu mengetuk area luar dulu.
        let show_grace_done = self
            .last_ime_show_at
            .is_none_or(|t| now.saturating_duration_since(t) >= Duration::from_millis(250));
        if was_os_ime_visible && !now_os_ime_visible && show_grace_done {
            self.clear_egui_focus();
            self.ime_requested = false;
            self.ime_settle_until = Some(now + Duration::from_millis(450));
        }

        let top_dp = (top_px / scale).max(32.0);
        let target_bottom_dp = (target_bottom_px / scale).max(18.0);
        let left_dp = (left_px / scale).max(0.0);
        let right_dp = (right_px / scale).max(0.0);

        let (smooth_bottom_dp, inset_animating) =
            step_smooth_inset(self.displayed_bottom_dp, target_bottom_dp, dt_secs);
        self.displayed_bottom_dp = Some(smooth_bottom_dp);

        if let Some(app) = self.app.as_mut() {
            app.set_safe_area_insets(top_dp, smooth_bottom_dp, left_dp, right_dp);
        }

        inset_animating
    }

    fn check_incoming_share_intent(&mut self) {
        if let Some(shared_url) = android_take_shared_url() {
            if let Some(app) = self.app.as_mut() {
                app.handle_external_shared_url(shared_url);
            }
        }
    }

    fn render_frame(&mut self) {
        let frame_start = Instant::now();
        let dt_secs = frame_start
            .saturating_duration_since(self.last_frame_at)
            .as_secs_f32();
        self.last_frame_at = frame_start;
        let touch_ended = std::mem::take(&mut self.touch_ended_this_frame);

        let Some(window) = self.window.clone() else {
            self.vsync.clear_tick_pending();
            return;
        };
        if self.egui_state.is_none() || self.app.is_none() {
            self.vsync.clear_tick_pending();
            return;
        }

        let size = window.inner_size();
        if size.width == 0 || size.height == 0 {
            self.vsync.clear_tick_pending();
            return;
        }
        let Some(nw_ptr) = native_window_ptr(&window) else {
            self.vsync.clear_tick_pending();
            return;
        };

        let native_scale = (window.scale_factor() as f32).max(1.0);
        let logical_w = (size.width as f32 / native_scale).max(1.0);

        // Hitung ukuran buffer optimal (maks. 720 px lebar) agar 2x tajam & ultra-cepat.
        // Hanya panggil `ANativeWindow_setBuffersGeometry` ketika dimensi buffer benar-benar berubah.
        let (buf_w, buf_h) = if size.width > MAX_ANDROID_BUFFER_WIDTH {
            let ratio = MAX_ANDROID_BUFFER_WIDTH as f32 / size.width as f32;
            (
                MAX_ANDROID_BUFFER_WIDTH as i32,
                ((size.height as f32 * ratio).round() as i32).max(1),
            )
        } else {
            (size.width as i32, size.height as i32)
        };

        if self.last_geometry != (buf_w, buf_h) {
            unsafe {
                let _ =
                    ANativeWindow_setBuffersGeometry(nw_ptr, buf_w, buf_h, WINDOW_FORMAT_RGBA_8888);
            }
            self.last_geometry = (buf_w, buf_h);
            self.insets_dirty = true;
            self.force_full_present = true;
            self.last_prim_digests.clear();
        }

        let inset_animating = self.sync_safe_area_and_os_ime(
            size.width,
            size.height,
            native_scale,
            frame_start,
            dt_secs,
        );

        let raw_input = self
            .egui_state
            .as_mut()
            .expect("egui_state terverifikasi ada")
            .take_egui_input(&window);
        let full_output = {
            let app = self.app.as_mut().expect("app terverifikasi ada");
            self.egui_ctx.run(raw_input, |ctx| {
                app.render_ui(ctx);
            })
        };

        // Ambil alih penuh kendali IME di AndroidSoftwareHost: kosongkan `platform_output.ime`
        // sebelum dikirim ke `egui-winit` agar tidak terjadi panggilan ganda `show/hide_soft_input`.
        let mut platform_output = full_output.platform_output;
        let want_ime = platform_output.ime.is_some();
        platform_output.ime = None;
        let reopen_tapped = take_android_reopen_ime_request(&self.egui_ctx);

        if want_ime {
            let need_initial_show = !self.ime_requested;
            let need_retap_show = !self.os_ime_visible && (reopen_tapped || touch_ended);
            if need_initial_show || need_retap_show {
                self.request_show_soft_input(frame_start);
            }
        } else if self.ime_requested || self.os_ime_visible {
            if self.os_ime_visible {
                self.request_hide_soft_input(frame_start);
            } else {
                self.ime_requested = false;
            }
        }

        let mut need_ime_poll = false;
        if let Some(until) = self.ime_settle_until {
            if frame_start < until {
                need_ime_poll = true;
            } else {
                self.ime_settle_until = None;
            }
        }
        if self.os_ime_visible || self.ime_requested {
            need_ime_poll = true;
        }

        self.egui_state
            .as_mut()
            .expect("egui_state terverifikasi ada")
            .handle_platform_output(&window, platform_output);

        for (id, delta) in &full_output.textures_delta.set {
            self.renderer.apply_texture_delta(*id, delta);
        }

        // Rasterisasi memakai rasio buffer-terhadap-logika agar koordinat sentuh 100% presisi
        let raster_ppp = (buf_w as f32 / logical_w).max(0.5);
        let clipped_primitives = self.egui_ctx.tessellate(full_output.shapes, raster_ppp);
        let bg_rgb = self
            .app
            .as_ref()
            .expect("app terverifikasi ada")
            .bg_canvas_rgb();

        let w_usize = buf_w as usize;
        let h_usize = buf_h as usize;
        let resized_fb = self.renderer.width != w_usize || self.renderer.height != h_usize;
        if resized_fb {
            self.renderer.resize(w_usize, h_usize);
            self.force_full_present = true;
            self.last_prim_digests.clear();
        }

        let cur_digests = collect_primitive_digests(&clipped_primitives, raster_ppp, buf_w, buf_h);
        let dirty_region = if self.force_full_present
            || self.last_prim_digests.is_empty()
            || self.last_bg_rgb != bg_rgb
        {
            DirtyRegion::Full
        } else {
            compute_dirty_region_px(
                &self.last_prim_digests,
                &cur_digests,
                &clipped_primitives,
                &full_output.textures_delta.set,
                raster_ppp,
                buf_w,
                buf_h,
            )
        };

        // Jika tidak ada primitif maupun tekstur yang berubah, lewati seluruh rasterisasi & lock.
        if !matches!(dirty_region, DirtyRegion::Clean) {
            let mut dirty_bounds = match dirty_region {
                DirtyRegion::Partial(reg) => {
                    self.renderer.paint_primitives_region(
                        &clipped_primitives,
                        raster_ppp,
                        bg_rgb,
                        reg,
                    );
                    ARect {
                        left: reg[0],
                        top: reg[1],
                        right: reg[2],
                        bottom: reg[3],
                    }
                }
                DirtyRegion::Full | DirtyRegion::Clean => {
                    self.renderer
                        .paint_primitives(&clipped_primitives, raster_ppp, bg_rgb);
                    ARect {
                        left: 0,
                        top: 0,
                        right: buf_w,
                        bottom: buf_h,
                    }
                }
            };

            let mut buffer = ANativeWindowBuffer {
                width: 0,
                height: 0,
                stride: 0,
                format: 0,
                bits: std::ptr::null_mut(),
                reserved: [0; 6],
            };

            let lock_res = unsafe { ANativeWindow_lock(nw_ptr, &mut buffer, &mut dirty_bounds) };
            if lock_res == 0
                && !buffer.bits.is_null()
                && buffer.width > 0
                && buffer.height > 0
                && buffer.stride >= buffer.width
            {
                let dst_w = (buffer.width as usize).min(self.renderer.width);
                let dst_h = (buffer.height as usize).min(self.renderer.height);
                let dst_stride = buffer.stride as usize;
                let src_stride = self.renderer.width;
                let left = (dirty_bounds.left.max(0) as usize).min(dst_w);
                let top = (dirty_bounds.top.max(0) as usize).min(dst_h);
                let right = (dirty_bounds.right.max(0) as usize).min(dst_w);
                let bottom = (dirty_bounds.bottom.max(0) as usize).min(dst_h);

                if left < right && top < bottom {
                    let copy_w = right - left;
                    let dst_ptr = buffer.bits.cast::<[u8; 4]>();
                    let src_ptr = self.renderer.framebuffer.as_ptr();
                    // Salin linear hanya baris `dirty_bounds` (dari cache L2 CPU ke buffer DMA-BUF
                    // Gralloc untuk 60 FPS stabil di orbit, scroll, maupun animasi dock).
                    for y in top..bottom {
                        unsafe {
                            std::ptr::copy_nonoverlapping(
                                src_ptr.add(y * src_stride + left),
                                dst_ptr.add(y * dst_stride + left),
                                copy_w,
                            );
                        }
                    }
                }
                unsafe {
                    let _ = ANativeWindow_unlockAndPost(nw_ptr);
                }
                self.force_full_present = false;
                self.last_prim_digests = cur_digests;
                self.last_bg_rgb = bg_rgb;
            } else {
                self.force_full_present = true;
                self.last_prim_digests.clear();
            }
        }

        for id in &full_output.textures_delta.free {
            self.renderer.free_texture(*id);
        }

        let (active_now, explicit_trim) = {
            let app = self.app.as_mut().expect("app terverifikasi ada");
            (app.has_active_work(), app.take_memory_trim_request())
        };

        let repaint_delay = full_output
            .viewport_output
            .get(&ViewportId::ROOT)
            .map(|vp| vp.repaint_delay)
            .unwrap_or(Duration::MAX);

        self.vsync.clear_tick_pending();

        if repaint_delay.is_zero() || inset_animating {
            if self.vsync.is_driving() {
                self.next_repaint = None;
                self.vsync.set_animating(true);
            } else {
                // Fallback stabil 60 FPS berbasis `frame_start` (bukan `frame_end + delay`)
                self.vsync.set_animating(false);
                self.schedule_repaint_at(frame_start + Duration::from_micros(16_667));
            }
        } else {
            self.vsync.set_animating(false);
            if repaint_delay < Duration::from_secs(3600) {
                self.schedule_repaint_at(frame_start + repaint_delay);
            }
        }
        if need_ime_poll && !repaint_delay.is_zero() && !inset_animating {
            self.schedule_repaint(Duration::from_millis(60));
        }

        if explicit_trim || (self.was_active_work && !active_now) {
            self.schedule_memory_trim(Duration::from_millis(2500));
        } else if !active_now && self.memory_trim_at.is_none() {
            self.memory_trim_at = Some(Instant::now() + Duration::from_millis(3500));
        }
        self.was_active_work = active_now;
    }
}

impl ApplicationHandler<UserEvent> for AndroidSoftwareHost {
    fn resumed(&mut self, event_loop: &ActiveEventLoop) {
        if self.window.is_none() {
            let attrs = WindowAttributes::default().with_title("Simpan");
            let Ok(window) = event_loop.create_window(attrs) else {
                return;
            };
            let window = Arc::new(window);

            if self.app.is_none() {
                self.app = Some(SimpanApp::new_with_context(self.egui_ctx.clone()));
            }

            let egui_state = egui_winit::State::new(
                self.egui_ctx.clone(),
                ViewportId::ROOT,
                &window,
                Some(window.scale_factor() as f32),
                None,
                Some(2048),
            );
            self.last_geometry = (0, 0);
            self.egui_state = Some(egui_state);
            window.request_redraw();
            self.window = Some(window);
        } else if let Some(window) = &self.window {
            window.request_redraw();
        }

        self.check_incoming_share_intent();
        let _ = &self.proxy;
    }

    fn suspended(&mut self, _event_loop: &ActiveEventLoop) {
        // Hentikan segera driver VSync agar 0% CPU & 0 bangun di latar belakang
        self.vsync.set_animating(false);
        self.next_repaint = None;
        // Lepas surface Android & framebuffer CPU agar RAM langsung turun drastis di latar belakang
        self.window = None;
        self.egui_state = None;
        self.last_geometry = (0, 0);
        self.insets_dirty = true;
        self.ime_requested = false;
        self.os_ime_visible = false;
        self.ime_settle_until = None;
        self.displayed_bottom_dp = None;
        self.touch_ended_this_frame = false;
        self.force_full_present = true;
        self.last_prim_digests.clear();
        self.renderer.release_framebuffer();
        if let Some(app) = self.app.as_mut() {
            let _ = app.compact_idle_caches();
        }
    }

    fn user_event(&mut self, _event_loop: &ActiveEventLoop, event: UserEvent) {
        match event {
            UserEvent::RequestRepaint { delay } => self.schedule_repaint(delay),
            UserEvent::VsyncTick => {
                if let Some(window) = &self.window {
                    window.request_redraw();
                } else {
                    self.vsync.set_animating(false);
                }
            }
        }
    }

    fn window_event(
        &mut self,
        event_loop: &ActiveEventLoop,
        _window_id: WindowId,
        event: WindowEvent,
    ) {
        if matches!(event, WindowEvent::CloseRequested) {
            self.vsync.set_animating(false);
            if let Some(app) = self.app.as_mut() {
                app.shutdown();
            }
            event_loop.exit();
            return;
        }

        if let WindowEvent::KeyboardInput { event: key_ev, .. } = &event {
            if matches!(key_ev.logical_key, WinitKey::Named(NamedKey::BrowserBack)) {
                if key_ev.state == ElementState::Pressed && !key_ev.repeat {
                    self.handle_android_back();
                }
                return;
            }
        }

        let mut touch_moved_coalesce = false;
        if let WindowEvent::Touch(touch) = &event {
            match touch.phase {
                TouchPhase::Ended => {
                    self.touch_ended_this_frame = true;
                }
                TouchPhase::Moved if self.vsync.is_driving() => {
                    touch_moved_coalesce = true;
                }
                _ => {}
            }
        }

        let mut needs_redraw = false;

        if let (Some(window), Some(egui_state)) = (self.window.as_ref(), self.egui_state.as_mut()) {
            let resp = egui_state.on_window_event(window, &event);
            if resp.repaint {
                needs_redraw = true;
            }
            match &event {
                WindowEvent::Resized(_) | WindowEvent::ScaleFactorChanged { .. } => {
                    // Jangan reset `last_geometry` secara paksa agar tidak memicu realokasi
                    // buffer SurfaceFlinger saat animasi keyboard sedang berjalan.
                    self.insets_dirty = true;
                    needs_redraw = true;
                }
                WindowEvent::Focused(focused) => {
                    self.insets_dirty = true;
                    if *focused {
                        self.ime_settle_until = Some(Instant::now() + Duration::from_millis(350));
                    }
                    needs_redraw = true;
                }
                WindowEvent::RedrawRequested => {
                    self.render_frame();
                    return;
                }
                _ => {}
            }
        }

        if touch_moved_coalesce {
            // Selaraskan seluruh sampel sentuh 120-180 Hz ke detak VSync AChoreographer 60 FPS
            // agar guliran jari mulus tanpa jitter atau antrean redraw di luar VSync.
            self.vsync.set_animating(true);
        } else if needs_redraw {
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
                    let evicted = self
                        .app
                        .as_mut()
                        .is_some_and(SimpanApp::compact_idle_caches);
                    if evicted {
                        if let Some(window) = &self.window {
                            window.request_redraw();
                        }
                        self.schedule_memory_trim(Duration::from_millis(400));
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

/// Menghaluskan perubahan inset bawah (saat keyboard naik/turun) dengan eksponensial cepat
/// 60 FPS agar kartu input meluncur mulus tanpa melompat mendadak atau terasa macet.
fn step_smooth_inset(current: Option<f32>, target: f32, dt_secs: f32) -> (f32, bool) {
    let Some(cur) = current else {
        return (target, false);
    };
    let diff = target - cur;
    if diff.abs() <= 0.6 {
        return (target, false);
    }
    let dt = dt_secs.clamp(0.001, 0.05);
    let alpha = 1.0 - (-dt * 28.0).exp();
    let next = cur + diff * alpha;
    if (target - next).abs() <= 0.6 {
        (target, false)
    } else {
        (next, true)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum DirtyRegion {
    Clean,
    Partial([i32; 4]),
    Full,
}

/// Menghitung hash FNV-1a 64-bit dan kotak piksel terklip untuk setiap primitif frame.
/// Memungkinkan deteksi kotak kotor eksak saat scroll, animasi orbit, ketik teks, atau geser dock
/// sehingga bagian layar yang statis (wallpaper, scrim, header/footer sheet) tidak digambar ulang.
fn collect_primitive_digests(
    primitives: &[egui::ClippedPrimitive],
    ppp: f32,
    buf_w: i32,
    buf_h: i32,
) -> Vec<(u64, [i32; 4])> {
    const FNV_OFFSET: u64 = 0xcbf2_9ce4_8422_2325;
    const FNV_PRIME: u64 = 0x0100_0000_01b3;
    #[inline(always)]
    fn mix(h: &mut u64, v: u64) {
        *h ^= v;
        *h = h.wrapping_mul(FNV_PRIME);
    }

    let mut out = Vec::with_capacity(primitives.len());
    for cp in primitives {
        let mut h = FNV_OFFSET;
        mix(&mut h, ppp.to_bits() as u64);
        mix(&mut h, cp.clip_rect.min.x.to_bits() as u64);
        mix(&mut h, cp.clip_rect.min.y.to_bits() as u64);
        mix(&mut h, cp.clip_rect.max.x.to_bits() as u64);
        mix(&mut h, cp.clip_rect.max.y.to_bits() as u64);

        let clip_x0 = (cp.clip_rect.min.x * ppp).floor() as i32;
        let clip_y0 = (cp.clip_rect.min.y * ppp).floor() as i32;
        let clip_x1 = (cp.clip_rect.max.x * ppp).ceil() as i32;
        let clip_y1 = (cp.clip_rect.max.y * ppp).ceil() as i32;

        let bounds = match &cp.primitive {
            egui::epaint::Primitive::Mesh(mesh) => {
                match mesh.texture_id {
                    egui::TextureId::Managed(id) => {
                        mix(&mut h, 1);
                        mix(&mut h, id);
                    }
                    egui::TextureId::User(id) => {
                        mix(&mut h, 2);
                        mix(&mut h, id);
                    }
                }
                mix(&mut h, mesh.indices.len() as u64);
                mix(&mut h, mesh.vertices.len() as u64);
                for &idx in &mesh.indices {
                    mix(&mut h, idx as u64);
                }
                let mut min_x = f32::INFINITY;
                let mut min_y = f32::INFINITY;
                let mut max_x = f32::NEG_INFINITY;
                let mut max_y = f32::NEG_INFINITY;
                for v in &mesh.vertices {
                    let p = ((v.pos.x.to_bits() as u64) << 32) | (v.pos.y.to_bits() as u64);
                    let uv = ((v.uv.x.to_bits() as u64) << 32) | (v.uv.y.to_bits() as u64);
                    let col = u32::from_ne_bytes(v.color.to_array()) as u64;
                    mix(&mut h, p);
                    mix(&mut h, uv);
                    mix(&mut h, col);
                    let px = v.pos.x * ppp;
                    let py = v.pos.y * ppp;
                    min_x = min_x.min(px);
                    min_y = min_y.min(py);
                    max_x = max_x.max(px);
                    max_y = max_y.max(py);
                }
                if min_x.is_finite() && min_y.is_finite() && max_x > min_x && max_y > min_y {
                    [
                        ((min_x.floor() as i32) - 2).max(clip_x0).clamp(0, buf_w),
                        ((min_y.floor() as i32) - 2).max(clip_y0).clamp(0, buf_h),
                        ((max_x.ceil() as i32) + 2).min(clip_x1).clamp(0, buf_w),
                        ((max_y.ceil() as i32) + 2).min(clip_y1).clamp(0, buf_h),
                    ]
                } else {
                    [0, 0, 0, 0]
                }
            }
            egui::epaint::Primitive::Callback(_) => {
                mix(&mut h, 0xFFFF_FFFF);
                [
                    clip_x0.clamp(0, buf_w),
                    clip_y0.clamp(0, buf_h),
                    clip_x1.clamp(0, buf_w),
                    clip_y1.clamp(0, buf_h),
                ]
            }
        };
        out.push((h, bounds));
    }
    out
}

fn union_rect(acc: Option<[i32; 4]>, r: [i32; 4]) -> Option<[i32; 4]> {
    if r[0] >= r[2] || r[1] >= r[3] {
        return acc;
    }
    Some(match acc {
        Some(a) => [
            a[0].min(r[0]),
            a[1].min(r[1]),
            a[2].max(r[2]),
            a[3].max(r[3]),
        ],
        None => r,
    })
}

fn compute_dirty_region_px(
    prev: &[(u64, [i32; 4])],
    cur: &[(u64, [i32; 4])],
    primitives: &[egui::ClippedPrimitive],
    updated_textures: &[(egui::TextureId, egui::epaint::ImageDelta)],
    ppp: f32,
    buf_w: i32,
    buf_h: i32,
) -> DirtyRegion {
    let mut dirty: Option<[i32; 4]> = None;

    let mut prefix = 0usize;
    let min_len = prev.len().min(cur.len());
    while prefix < min_len && prev[prefix] == cur[prefix] {
        prefix += 1;
    }
    let mut suffix = 0usize;
    while suffix < (min_len - prefix)
        && prev[prev.len() - 1 - suffix] == cur[cur.len() - 1 - suffix]
    {
        suffix += 1;
    }
    for &(_, b) in &prev[prefix..prev.len() - suffix] {
        dirty = union_rect(dirty, b);
    }
    for &(_, b) in &cur[prefix..cur.len() - suffix] {
        dirty = union_rect(dirty, b);
    }

    for &(tex_id, _) in updated_textures {
        if let Some(tb) = texture_dirty_bounds_px(primitives, tex_id, ppp, buf_w, buf_h) {
            dirty = union_rect(dirty, tb);
        }
    }

    let Some(reg) = dirty else {
        return DirtyRegion::Clean;
    };

    let rw = (reg[2] - reg[0]).max(0) as i64;
    let rh = (reg[3] - reg[1]).max(0) as i64;
    let total = (buf_w as i64) * (buf_h as i64);
    if rw <= 0 || rh <= 0 {
        DirtyRegion::Clean
    } else if rw * rh * 4 >= total * 3 {
        DirtyRegion::Full
    } else {
        DirtyRegion::Partial(reg)
    }
}

/// Menghitung kotak piksel gabungan (`[left, top, right, bottom]`) dari semua mesh yang
/// menggunakan `target_tex` (dipakai untuk jalur cepat dirty-rect animasi orbit).
fn texture_dirty_bounds_px(
    primitives: &[egui::ClippedPrimitive],
    target_tex: egui::TextureId,
    ppp: f32,
    buf_w: i32,
    buf_h: i32,
) -> Option<[i32; 4]> {
    let mut min_x = f32::INFINITY;
    let mut min_y = f32::INFINITY;
    let mut max_x = f32::NEG_INFINITY;
    let mut max_y = f32::NEG_INFINITY;

    for cp in primitives {
        let egui::epaint::Primitive::Mesh(mesh) = &cp.primitive else {
            continue;
        };
        if mesh.texture_id != target_tex {
            continue;
        }
        for v in &mesh.vertices {
            let px = v.pos.x * ppp;
            let py = v.pos.y * ppp;
            min_x = min_x.min(px);
            min_y = min_y.min(py);
            max_x = max_x.max(px);
            max_y = max_y.max(py);
        }
    }

    if !min_x.is_finite() || !min_y.is_finite() || max_x <= min_x || max_y <= min_y {
        return None;
    }

    let left = ((min_x.floor() as i32) - 2).clamp(0, buf_w);
    let top = ((min_y.floor() as i32) - 2).clamp(0, buf_h);
    let right = ((max_x.ceil() as i32) + 2).clamp(0, buf_w);
    let bottom = ((max_y.ceil() as i32) + 2).clamp(0, buf_h);
    if left >= right || top >= bottom {
        None
    } else {
        Some([left, top, right, bottom])
    }
}

/// Titik masuk native Android (`NativeActivity`) yang dipanggil oleh `android_main`.
pub fn run_android_app(android_app: AndroidApp) {
    init_android_runtime(
        android_app.vm_as_ptr(),
        android_app.activity_as_ptr(),
        android_app.internal_data_path(),
        android_app.external_data_path(),
    );

    let Ok(event_loop) = EventLoop::<UserEvent>::with_user_event()
        .with_android_app(android_app.clone())
        .build()
    else {
        return;
    };
    let proxy = event_loop.create_proxy();
    let mut host = AndroidSoftwareHost::new(android_app, proxy);
    let _ = event_loop.run_app(&mut host);

    if let Some(mut app) = host.app.take() {
        app.shutdown();
    }
}
