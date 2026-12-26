//! Backend render CPU zero-copy murni Rust untuk Android (`ANativeWindow_lock` + `winit` + `egui-winit`).
//!
//! - Nol konteks OpenGL ES / Vulkan (bebas overhead shader compiler driver Mali/Adreno ~50 MB RAM).
//! - Menulis piksel RGBA langsung ke `ANativeWindow_Buffer.bits` (zero-copy) dengan penskalaan
//!   Hardware Composer Android (maks. lebar buffer 720 px, tetap 2× Retina tajam & 60+ FPS).
//! - Mendukung penuh Android lifecycle (`resumed`/`suspended`), safe-area notch/status bar,
//!   soft keyboard IME, dan penerimaan tautan langsung via **Share → Simpan**.

use std::ffi::c_void;
use std::sync::Arc;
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
struct ANativeWindowBuffer {
    width: i32,
    height: i32,
    stride: i32,
    format: i32,
    bits: *mut c_void,
    reserved: [u32; 6],
}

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
        in_out_dirty_bounds: *mut c_void,
    ) -> i32;
    fn ANativeWindow_unlockAndPost(window: *mut c_void) -> i32;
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
}

struct AndroidSoftwareHost {
    android_app: AndroidApp,
    proxy: EventLoopProxy<UserEvent>,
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
    last_geometry: (i32, i32),
}

impl AndroidSoftwareHost {
    fn new(android_app: AndroidApp, proxy: EventLoopProxy<UserEvent>) -> Self {
        let egui_ctx = Context::default();
        let repaint_proxy = proxy.clone();
        egui_ctx.set_request_repaint_callback(move |info| {
            let _ = repaint_proxy.send_event(UserEvent::RequestRepaint { delay: info.delay });
        });

        Self {
            android_app,
            proxy,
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
            last_geometry: (0, 0),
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

    fn apply_safe_area_insets(
        android_app: &AndroidApp,
        app: &mut SimpanApp,
        screen_w: u32,
        screen_h: u32,
        native_scale: f32,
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

        // Pada Android 11-16 edge-to-edge, `WindowInsets.Type.systemBars() | displayCutout() | ime()`
        // melaporkan tinggi akurat status bar, bilah navigasi, DAN keyboard lunak (IME).
        if let Some((j_top, j_bottom, j_left, j_right)) = android_window_insets_px() {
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
        let Some(nw_ptr) = native_window_ptr(window) else {
            return;
        };

        let native_scale = (window.scale_factor() as f32).max(1.0);
        let logical_w = (size.width as f32 / native_scale).max(1.0);

        // Hitung ukuran buffer optimal (maks. 720 px lebar) agar 2× tajam & ultra-cepat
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
        }

        Self::apply_safe_area_insets(
            &self.android_app,
            app,
            size.width,
            size.height,
            native_scale,
        );

        let raw_input = egui_state.take_egui_input(window);
        let full_output = self.egui_ctx.run(raw_input, |ctx| {
            app.render_ui(ctx);
        });

        let want_ime = full_output.platform_output.ime.is_some();
        if want_ime != self.ime_visible {
            self.ime_visible = want_ime;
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

        let mut buffer = ANativeWindowBuffer {
            width: 0,
            height: 0,
            stride: 0,
            format: 0,
            bits: std::ptr::null_mut(),
            reserved: [0; 6],
        };

        let lock_res = unsafe { ANativeWindow_lock(nw_ptr, &mut buffer, std::ptr::null_mut()) };
        if lock_res == 0
            && !buffer.bits.is_null()
            && buffer.width > 0
            && buffer.height > 0
            && buffer.stride >= buffer.width
        {
            let w = buffer.width as usize;
            let h = buffer.height as usize;
            let stride = buffer.stride as usize;
            let total_px = stride.saturating_mul(h);
            // SAFETY: `ANativeWindow_lock` menjamin `buffer.bits` valid untuk `stride * height`
            // piksel 32-bit RGBA hingga `ANativeWindow_unlockAndPost` dipanggil.
            let slice =
                unsafe { std::slice::from_raw_parts_mut(buffer.bits.cast::<[u8; 4]>(), total_px) };
            self.renderer.paint_primitives_into(
                slice,
                w,
                h,
                stride,
                &clipped_primitives,
                raster_ppp,
                bg_rgb,
            );
            unsafe {
                let _ = ANativeWindow_unlockAndPost(nw_ptr);
            }
        }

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
        if need_ime_poll {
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
        // Lepas surface Android yang dihancurkan OS, tapi biarkan `SimpanApp` & antrean aktif hidup!
        self.window = None;
        self.egui_state = None;
        self.last_geometry = (0, 0);
        if let Some(app) = self.app.as_mut() {
            let _ = app.compact_idle_caches();
        }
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
