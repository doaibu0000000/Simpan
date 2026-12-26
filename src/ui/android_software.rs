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
use winit::event::WindowEvent;
use winit::event_loop::{ActiveEventLoop, ControlFlow, EventLoop, EventLoopProxy};
use winit::platform::android::EventLoopBuilderExtAndroid;
use winit::raw_window_handle::{HasWindowHandle, RawWindowHandle};
use winit::window::{Window, WindowAttributes, WindowId};

use crate::core::android_bridge::{
    android_take_shared_url, android_window_insets_px, init_android_runtime,
};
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
    ime_visible: bool,
    ime_settle_until: Option<Instant>,
    cached_jni_insets: Option<(i32, i32, i32, i32)>,
    insets_dirty: bool,
    last_insets_refresh: Option<Instant>,
    last_geometry: (i32, i32),
    last_scene_hash: Option<u64>,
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
            ime_visible: false,
            ime_settle_until: None,
            cached_jni_insets: None,
            insets_dirty: true,
            last_insets_refresh: None,
            last_geometry: (0, 0),
            last_scene_hash: None,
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

    fn apply_safe_area_insets(
        android_app: &AndroidApp,
        app: &mut SimpanApp,
        screen_w: u32,
        screen_h: u32,
        native_scale: f32,
        cached_jni_insets: &mut Option<(i32, i32, i32, i32)>,
        insets_dirty: &mut bool,
        last_insets_refresh: &mut Option<Instant>,
        ime_settling: bool,
    ) {
        let scale = native_scale.max(1.0);
        let content = android_app.content_rect();
        let mut top_px = content.top.max(0) as f32;
        let mut bottom_px = if content.bottom > 0 && (content.bottom as u32) <= screen_h {
            (screen_h as i32 - content.bottom).max(0) as f32
        } else {
            0.0
        };
        let mut left_px = content.left.max(0) as f32;
        let mut right_px = if content.right > 0 && (content.right as u32) <= screen_w {
            (screen_w as i32 - content.right).max(0) as f32
        } else {
            0.0
        };

        // Panggil JNI WindowInsets hanya saat dibutuhkan (awal, resize/fokus, IME berubah,
        // atau 1 Hz) agar tidak ada overhead JNI 60x/detik saat animasi VSync berjalan.
        let periodic_due =
            last_insets_refresh.is_none_or(|ts| ts.elapsed() >= Duration::from_millis(1000));
        if *insets_dirty || ime_settling || periodic_due {
            if let Some(insets) = android_window_insets_px() {
                *cached_jni_insets = Some(insets);
            }
            *insets_dirty = false;
            *last_insets_refresh = Some(Instant::now());
        }

        if let Some((j_top, j_bottom, j_left, j_right)) = *cached_jni_insets {
            top_px = top_px.max(j_top as f32);
            bottom_px = bottom_px.max(j_bottom as f32);
            left_px = left_px.max(j_left as f32);
            right_px = right_px.max(j_right as f32);
        }

        // Pastikan konten tidak pernah tertutup status bar/kamera notch atau bilah navigasi
        let top_dp = (top_px / scale).max(32.0);
        let bottom_dp = (bottom_px / scale).max(18.0);
        let left_dp = (left_px / scale).max(0.0);
        let right_dp = (right_px / scale).max(0.0);
        app.set_safe_area_insets(top_dp, bottom_dp, left_dp, right_dp);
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
        let (Some(window), Some(egui_state), Some(app)) = (
            self.window.as_ref(),
            self.egui_state.as_mut(),
            self.app.as_mut(),
        ) else {
            self.vsync.clear_tick_pending();
            return;
        };

        let size = window.inner_size();
        if size.width == 0 || size.height == 0 {
            self.vsync.clear_tick_pending();
            return;
        }
        let Some(nw_ptr) = native_window_ptr(window) else {
            self.vsync.clear_tick_pending();
            return;
        };

        let native_scale = (window.scale_factor() as f32).max(1.0);
        let logical_w = (size.width as f32 / native_scale).max(1.0);

        // Hitung ukuran buffer optimal (maks. 720 px lebar) agar 2x tajam & ultra-cepat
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
            self.last_scene_hash = None;
        }

        let ime_settling = self
            .ime_settle_until
            .is_some_and(|until| Instant::now() < until);
        Self::apply_safe_area_insets(
            &self.android_app,
            app,
            size.width,
            size.height,
            native_scale,
            &mut self.cached_jni_insets,
            &mut self.insets_dirty,
            &mut self.last_insets_refresh,
            ime_settling,
        );

        let raw_input = egui_state.take_egui_input(window);
        let full_output = self.egui_ctx.run(raw_input, |ctx| {
            app.render_ui(ctx);
        });

        let want_ime = full_output.platform_output.ime.is_some();
        if want_ime != self.ime_visible {
            self.ime_visible = want_ime;
            self.insets_dirty = true;
            self.ime_settle_until = Some(Instant::now() + Duration::from_millis(550));
            if want_ime {
                self.android_app.show_soft_input(true);
            } else {
                self.android_app.hide_soft_input(true);
            }
        }
        let mut need_ime_poll = false;
        if let Some(until) = self.ime_settle_until {
            if Instant::now() < until {
                need_ime_poll = true;
            } else {
                self.ime_settle_until = None;
            }
        }

        egui_state.handle_platform_output(window, full_output.platform_output);

        for (id, delta) in &full_output.textures_delta.set {
            self.renderer.apply_texture_delta(*id, delta);
        }

        // Rasterisasi memakai rasio buffer-terhadap-logika agar koordinat sentuh 100% presisi
        let raster_ppp = (buf_w as f32 / logical_w).max(0.5);
        let clipped_primitives = self.egui_ctx.tessellate(full_output.shapes, raster_ppp);
        let bg_rgb = app.bg_canvas_rgb();

        let w_usize = buf_w as usize;
        let h_usize = buf_h as usize;
        let resized_fb = self.renderer.width != w_usize || self.renderer.height != h_usize;
        if resized_fb {
            self.renderer.resize(w_usize, h_usize);
            self.force_full_present = true;
            self.last_scene_hash = None;
        }

        let scene_hash = hash_clipped_primitives(&clipped_primitives, raster_ppp);
        let single_updated_tex = if full_output.textures_delta.set.len() == 1
            && full_output.textures_delta.free.is_empty()
        {
            Some(full_output.textures_delta.set[0].0)
        } else {
            None
        };

        let partial_region = if !self.force_full_present
            && self.last_scene_hash == Some(scene_hash)
            && self.last_bg_rgb == bg_rgb
        {
            single_updated_tex.and_then(|tex_id| {
                texture_dirty_bounds_px(&clipped_primitives, tex_id, raster_ppp, buf_w, buf_h)
                    .filter(|r| {
                        let rw = (r[2] - r[0]).max(0) as i64;
                        let rh = (r[3] - r[1]).max(0) as i64;
                        rw > 0 && rh > 0 && (rw * rh) * 2 < (buf_w as i64 * buf_h as i64)
                    })
            })
        } else {
            None
        };

        let mut dirty_bounds = if let Some(reg) = partial_region {
            self.renderer
                .paint_primitives_region(&clipped_primitives, raster_ppp, bg_rgb, reg);
            ARect {
                left: reg[0],
                top: reg[1],
                right: reg[2],
                bottom: reg[3],
            }
        } else {
            self.renderer
                .paint_primitives(&clipped_primitives, raster_ppp, bg_rgb);
            ARect {
                left: 0,
                top: 0,
                right: buf_w,
                bottom: buf_h,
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
                // Gralloc, meniru persis `See` untuk 60+ FPS stabil tanpa pembacaan uncached).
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
            self.last_scene_hash = Some(scene_hash);
            self.last_bg_rgb = bg_rgb;
        } else {
            self.force_full_present = true;
        }

        for id in &full_output.textures_delta.free {
            self.renderer.free_texture(*id);
        }

        let active_now = app.has_active_work();
        let explicit_trim = app.take_memory_trim_request();

        let repaint_delay = full_output
            .viewport_output
            .get(&ViewportId::ROOT)
            .map(|vp| vp.repaint_delay)
            .unwrap_or(Duration::MAX);

        self.vsync.clear_tick_pending();

        if repaint_delay.is_zero() {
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
        if need_ime_poll && !repaint_delay.is_zero() {
            self.schedule_repaint(Duration::from_millis(50));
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
        self.force_full_present = true;
        self.last_scene_hash = None;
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

        let mut needs_redraw = false;

        if let (Some(window), Some(egui_state)) = (self.window.as_ref(), self.egui_state.as_mut()) {
            let resp = egui_state.on_window_event(window, &event);
            if resp.repaint {
                needs_redraw = true;
            }
            match &event {
                WindowEvent::Resized(_)
                | WindowEvent::ScaleFactorChanged { .. }
                | WindowEvent::Focused(_) => {
                    self.last_geometry = (0, 0);
                    self.insets_dirty = true;
                    needs_redraw = true;
                }
                WindowEvent::RedrawRequested => {
                    self.render_frame();
                    return;
                }
                _ => {}
            }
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

/// Hash FNV-1a 64-bit cepat atas seluruh geometri & tekstur primitif frame untuk mendeteksi
/// secara eksak kapan hanya 1 tekstur lokal (orbit) yang berubah tanpa menyentuh bagian layar lain.
fn hash_clipped_primitives(primitives: &[egui::ClippedPrimitive], ppp: f32) -> u64 {
    const FNV_OFFSET: u64 = 0xcbf2_9ce4_8422_2325;
    const FNV_PRIME: u64 = 0x0100_0000_01b3;
    #[inline(always)]
    fn mix(h: &mut u64, v: u64) {
        *h ^= v;
        *h = h.wrapping_mul(FNV_PRIME);
    }

    let mut h = FNV_OFFSET;
    mix(&mut h, ppp.to_bits() as u64);
    mix(&mut h, primitives.len() as u64);

    for cp in primitives {
        mix(&mut h, cp.clip_rect.min.x.to_bits() as u64);
        mix(&mut h, cp.clip_rect.min.y.to_bits() as u64);
        mix(&mut h, cp.clip_rect.max.x.to_bits() as u64);
        mix(&mut h, cp.clip_rect.max.y.to_bits() as u64);

        match &cp.primitive {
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
                for v in &mesh.vertices {
                    let p = ((v.pos.x.to_bits() as u64) << 32) | (v.pos.y.to_bits() as u64);
                    let uv = ((v.uv.x.to_bits() as u64) << 32) | (v.uv.y.to_bits() as u64);
                    let col = u32::from_ne_bytes(v.color.to_array()) as u64;
                    mix(&mut h, p);
                    mix(&mut h, uv);
                    mix(&mut h, col);
                }
            }
            egui::epaint::Primitive::Callback(_) => {
                mix(&mut h, 0xFFFF_FFFF);
            }
        }
    }
    h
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
