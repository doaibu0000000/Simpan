//! Dekoder & penskala gambar ultra-ringan lintas OS untuk thumbnail HD dan ikon jendela.
//!
//! - **Windows:** Memakai **Windows Imaging Component (`windowscodecs.dll`)** bawaan OS
//!   untuk mendekode JPEG, PNG, BMP, GIF, TIFF, serta WebP dengan penskalaan
//!   `HighQualityCubic` tanpa menanamkan ratusan KB kodek `zune-jpeg` / `moxcms` / `png`
//!   ke dalam biner, dilengkapi fallback murni Rust `image-webp` bila sistem belum memiliki
//!   ekstensi WebP Microsoft.
//! - **macOS & Linux:** Memakai pustaka `image` (PNG, JPEG, WebP) dengan filter `Lanczos3`.

/// Menghitung dimensi target thumbnail proporsional agar sisi terpanjang tidak melebihi
/// `max_edge` tanpa pernah membesarkan (*upscale*) gambar kecil.
pub fn compute_thumbnail_dimensions(src_w: u32, src_h: u32, max_edge: u32) -> (u32, u32) {
    if src_w == 0 || src_h == 0 || max_edge == 0 {
        return (src_w.max(1), src_h.max(1));
    }
    if src_w <= max_edge && src_h <= max_edge {
        return (src_w, src_h);
    }
    let scale = (max_edge as f64 / src_w as f64).min(max_edge as f64 / src_h as f64);
    let dst_w = ((src_w as f64 * scale).round() as u32).max(1);
    let dst_h = ((src_h as f64 * scale).round() as u32).max(1);
    (dst_w, dst_h)
}

/// Mendekode payload gambar dari memori menjadi buffer RGBA8 (`(width, height, rgba_bytes)`),
/// opsional menskalakan turun bila sisi terpanjang melebihi `max_edge`.
pub fn decode_rgba_image(
    bytes: &[u8],
    max_edge: Option<u32>,
) -> Result<(u32, u32, Vec<u8>), String> {
    if bytes.is_empty() {
        return Err("Data gambar kosong.".to_string());
    }

    #[cfg(windows)]
    {
        windows_decode::decode_rgba_windows(bytes, max_edge)
    }

    #[cfg(not(windows))]
    {
        unix_decode::decode_rgba_unix(bytes, max_edge)
    }
}

#[cfg(not(windows))]
mod unix_decode {
    use image::imageops::FilterType;

    use super::compute_thumbnail_dimensions;

    pub fn decode_rgba_unix(
        bytes: &[u8],
        max_edge: Option<u32>,
    ) -> Result<(u32, u32, Vec<u8>), String> {
        let decoded = image::load_from_memory(bytes)
            .map_err(|err| format!("Gagal mendekode gambar: {err}"))?;
        let resized = match max_edge {
            Some(limit) if decoded.width() > limit || decoded.height() > limit => {
                let (w, h) = compute_thumbnail_dimensions(decoded.width(), decoded.height(), limit);
                decoded.resize_exact(w, h, FilterType::Lanczos3)
            }
            _ => decoded,
        };
        let rgba = resized.to_rgba8();
        let (w, h) = rgba.dimensions();
        Ok((w, h, rgba.into_raw()))
    }
}

#[cfg(windows)]
mod windows_decode {
    use std::ffi::c_void;
    use std::io::Cursor;
    use std::ptr;

    use super::compute_thumbnail_dimensions;

    type HResult = i32;

    const COINIT_MULTITHREADED: u32 = 0x0;
    const CLSCTX_INPROC_SERVER: u32 = 0x1;
    const RPC_E_CHANGED_MODE: HResult = -2147417850; // 0x80010106
    const WIC_DECODE_METADATA_CACHE_ON_DEMAND: u32 = 0;
    const WIC_INTERP_FANT: i32 = 3;
    const WIC_INTERP_HIGH_QUALITY_CUBIC: i32 = 4;
    const WIC_DITHER_NONE: i32 = 0;
    const WIC_PALETTE_CUSTOM: i32 = 0;

    #[repr(C)]
    #[derive(Clone, Copy)]
    struct Guid {
        data1: u32,
        data2: u16,
        data3: u16,
        data4: [u8; 8],
    }

    impl Guid {
        const fn from_u128(v: u128) -> Self {
            Self {
                data1: (v >> 96) as u32,
                data2: (v >> 80) as u16,
                data3: (v >> 64) as u16,
                data4: (v as u64).to_be_bytes(),
            }
        }
    }

    // GUID resmi Microsoft Windows Imaging Component (wincodec.h)
    const CLSID_WIC_IMAGING_FACTORY: Guid = Guid::from_u128(0xcacaf262_9370_4615_a13b_9f5539da4c0a);
    const IID_IWIC_IMAGING_FACTORY: Guid = Guid::from_u128(0xec5ec8a9_c395_4314_9c77_54d7a935ff70);
    const GUID_WIC_PIXEL_FORMAT_32BPP_RGBA: Guid =
        Guid::from_u128(0xf5c7ad2d_6a8d_43dd_a7a8_a29935261ae9);

    #[link(name = "ole32")]
    extern "system" {
        fn CoInitializeEx(pv_reserved: *const c_void, dw_co_init: u32) -> HResult;
        fn CoUninitialize();
        fn CoCreateInstance(
            rclsid: *const Guid,
            p_unk_outer: *mut c_void,
            dw_cls_context: u32,
            riid: *const Guid,
            ppv: *mut *mut c_void,
        ) -> HResult;
    }

    /// Penjaga RAII untuk memastikan `CoUninitialize` hanya dipanggil bila thread ini yang menginisialisasi COM.
    struct ComInitGuard {
        should_uninit: bool,
    }

    impl ComInitGuard {
        fn acquire() -> Result<Self, String> {
            let hr = unsafe { CoInitializeEx(ptr::null(), COINIT_MULTITHREADED) };
            if hr >= 0 {
                Ok(Self {
                    should_uninit: true,
                })
            } else if hr == RPC_E_CHANGED_MODE {
                Ok(Self {
                    should_uninit: false,
                })
            } else {
                Err(format!("Gagal inisialisasi COM WIC (0x{:08x})", hr as u32))
            }
        }
    }

    impl Drop for ComInitGuard {
        fn drop(&mut self) {
            if self.should_uninit {
                unsafe { CoUninitialize() };
            }
        }
    }

    /// Penjaga RAII pointer COM (`IUnknown::Release` di slot vtable #2).
    struct ComPtr(*mut c_void);

    impl ComPtr {
        fn null() -> Self {
            Self(ptr::null_mut())
        }

        fn as_ptr(&self) -> *mut c_void {
            self.0
        }

        fn as_mut_ptr(&mut self) -> *mut *mut c_void {
            &mut self.0
        }

        unsafe fn vtable_entry(&self, index: usize) -> *const c_void {
            let vtbl = *(self.0 as *const *const *const c_void);
            *vtbl.add(index)
        }
    }

    impl Drop for ComPtr {
        fn drop(&mut self) {
            if !self.0.is_null() {
                unsafe {
                    let release: unsafe extern "system" fn(*mut c_void) -> u32 =
                        std::mem::transmute(self.vtable_entry(2));
                    release(self.0);
                }
            }
        }
    }

    fn is_webp_magic(bytes: &[u8]) -> bool {
        bytes.len() >= 12 && &bytes[0..4] == b"RIFF" && &bytes[8..12] == b"WEBP"
    }

    pub fn decode_rgba_windows(
        bytes: &[u8],
        max_edge: Option<u32>,
    ) -> Result<(u32, u32, Vec<u8>), String> {
        match decode_with_wic(bytes, max_edge) {
            Ok(res) => Ok(res),
            Err(wic_err) => {
                if is_webp_magic(bytes) {
                    decode_webp_fallback(bytes, max_edge)
                } else {
                    Err(wic_err)
                }
            }
        }
    }

    fn decode_with_wic(bytes: &[u8], max_edge: Option<u32>) -> Result<(u32, u32, Vec<u8>), String> {
        let len_u32 = u32::try_from(bytes.len())
            .map_err(|_| "Ukuran gambar melampaui batas WIC.".to_string())?;
        let _com = ComInitGuard::acquire()?;

        unsafe {
            // 1. Buat IWICImagingFactory
            let mut factory = ComPtr::null();
            let hr = CoCreateInstance(
                &CLSID_WIC_IMAGING_FACTORY,
                ptr::null_mut(),
                CLSCTX_INPROC_SERVER,
                &IID_IWIC_IMAGING_FACTORY,
                factory.as_mut_ptr(),
            );
            if hr < 0 || factory.as_ptr().is_null() {
                return Err(format!("WIC factory gagal dibuat (0x{:08x})", hr as u32));
            }

            // 2. IWICImagingFactory::CreateStream (vtable #14)
            let mut stream = ComPtr::null();
            let create_stream: unsafe extern "system" fn(*mut c_void, *mut *mut c_void) -> HResult =
                std::mem::transmute(factory.vtable_entry(14));
            let hr = create_stream(factory.as_ptr(), stream.as_mut_ptr());
            if hr < 0 || stream.as_ptr().is_null() {
                return Err(format!("WIC CreateStream gagal (0x{:08x})", hr as u32));
            }

            // 3. IWICStream::InitializeFromMemory (vtable #16)
            let init_mem: unsafe extern "system" fn(*mut c_void, *const u8, u32) -> HResult =
                std::mem::transmute(stream.vtable_entry(16));
            let hr = init_mem(stream.as_ptr(), bytes.as_ptr(), len_u32);
            if hr < 0 {
                return Err(format!(
                    "WIC InitializeFromMemory gagal (0x{:08x})",
                    hr as u32
                ));
            }

            // 4. IWICImagingFactory::CreateDecoderFromStream (vtable #4)
            let mut decoder = ComPtr::null();
            let create_decoder: unsafe extern "system" fn(
                *mut c_void,
                *mut c_void,
                *const Guid,
                u32,
                *mut *mut c_void,
            ) -> HResult = std::mem::transmute(factory.vtable_entry(4));
            let hr = create_decoder(
                factory.as_ptr(),
                stream.as_ptr(),
                ptr::null(),
                WIC_DECODE_METADATA_CACHE_ON_DEMAND,
                decoder.as_mut_ptr(),
            );
            if hr < 0 || decoder.as_ptr().is_null() {
                return Err(format!(
                    "WIC CreateDecoderFromStream gagal (0x{:08x})",
                    hr as u32
                ));
            }

            // 5. IWICBitmapDecoder::GetFrame (vtable #13)
            let mut frame = ComPtr::null();
            let get_frame: unsafe extern "system" fn(
                *mut c_void,
                u32,
                *mut *mut c_void,
            ) -> HResult = std::mem::transmute(decoder.vtable_entry(13));
            let hr = get_frame(decoder.as_ptr(), 0, frame.as_mut_ptr());
            if hr < 0 || frame.as_ptr().is_null() {
                return Err(format!("WIC GetFrame gagal (0x{:08x})", hr as u32));
            }

            // 6. IWICBitmapSource::GetSize (vtable #3)
            let mut src_w: u32 = 0;
            let mut src_h: u32 = 0;
            let get_size: unsafe extern "system" fn(*mut c_void, *mut u32, *mut u32) -> HResult =
                std::mem::transmute(frame.vtable_entry(3));
            let hr = get_size(frame.as_ptr(), &mut src_w, &mut src_h);
            if hr < 0 || src_w == 0 || src_h == 0 {
                return Err("Dimensi gambar WIC tidak valid.".to_string());
            }

            // 7. Skala proporsional bila melebihi batas max_edge
            let (dst_w, dst_h) = match max_edge {
                Some(limit) => compute_thumbnail_dimensions(src_w, src_h, limit),
                None => (src_w, src_h),
            };

            let mut scaler = ComPtr::null();
            let source_ptr = if dst_w != src_w || dst_h != src_h {
                // IWICImagingFactory::CreateBitmapScaler (vtable #11)
                let create_scaler: unsafe extern "system" fn(
                    *mut c_void,
                    *mut *mut c_void,
                ) -> HResult = std::mem::transmute(factory.vtable_entry(11));
                let hr = create_scaler(factory.as_ptr(), scaler.as_mut_ptr());
                if hr < 0 || scaler.as_ptr().is_null() {
                    return Err(format!(
                        "WIC CreateBitmapScaler gagal (0x{:08x})",
                        hr as u32
                    ));
                }

                // IWICBitmapScaler::Initialize (vtable #8)
                let init_scaler: unsafe extern "system" fn(
                    *mut c_void,
                    *mut c_void,
                    u32,
                    u32,
                    i32,
                ) -> HResult = std::mem::transmute(scaler.vtable_entry(8));
                let mut hr = init_scaler(
                    scaler.as_ptr(),
                    frame.as_ptr(),
                    dst_w,
                    dst_h,
                    WIC_INTERP_HIGH_QUALITY_CUBIC,
                );
                if hr < 0 {
                    hr = init_scaler(
                        scaler.as_ptr(),
                        frame.as_ptr(),
                        dst_w,
                        dst_h,
                        WIC_INTERP_FANT,
                    );
                }
                if hr < 0 {
                    return Err(format!("WIC Scaler Initialize gagal (0x{:08x})", hr as u32));
                }
                scaler.as_ptr()
            } else {
                frame.as_ptr()
            };

            // 8. IWICImagingFactory::CreateFormatConverter (vtable #10) -> 32bpp RGBA
            let mut converter = ComPtr::null();
            let create_conv: unsafe extern "system" fn(*mut c_void, *mut *mut c_void) -> HResult =
                std::mem::transmute(factory.vtable_entry(10));
            let hr = create_conv(factory.as_ptr(), converter.as_mut_ptr());
            if hr < 0 || converter.as_ptr().is_null() {
                return Err(format!(
                    "WIC CreateFormatConverter gagal (0x{:08x})",
                    hr as u32
                ));
            }

            // IWICFormatConverter::Initialize (vtable #8)
            let init_conv: unsafe extern "system" fn(
                *mut c_void,
                *mut c_void,
                *const Guid,
                i32,
                *mut c_void,
                f64,
                i32,
            ) -> HResult = std::mem::transmute(converter.vtable_entry(8));
            let hr = init_conv(
                converter.as_ptr(),
                source_ptr,
                &GUID_WIC_PIXEL_FORMAT_32BPP_RGBA,
                WIC_DITHER_NONE,
                ptr::null_mut(),
                0.0,
                WIC_PALETTE_CUSTOM,
            );
            if hr < 0 {
                return Err(format!(
                    "WIC FormatConverter Initialize gagal (0x{:08x})",
                    hr as u32
                ));
            }

            // 9. IWICBitmapSource::CopyPixels (vtable #7)
            let stride = dst_w
                .checked_mul(4)
                .ok_or_else(|| "Overflow stride gambar.".to_string())?;
            let buf_len = stride
                .checked_mul(dst_h)
                .ok_or_else(|| "Overflow ukuran buffer gambar.".to_string())?;
            let mut rgba = vec![0u8; buf_len as usize];

            let copy_pixels: unsafe extern "system" fn(
                *mut c_void,
                *const c_void,
                u32,
                u32,
                *mut u8,
            ) -> HResult = std::mem::transmute(converter.vtable_entry(7));
            let hr = copy_pixels(
                converter.as_ptr(),
                ptr::null(),
                stride,
                buf_len,
                rgba.as_mut_ptr(),
            );
            if hr < 0 {
                return Err(format!("WIC CopyPixels gagal (0x{:08x})", hr as u32));
            }

            Ok((dst_w, dst_h, rgba))
        }
    }

    fn decode_webp_fallback(
        bytes: &[u8],
        max_edge: Option<u32>,
    ) -> Result<(u32, u32, Vec<u8>), String> {
        let mut decoder = image_webp::WebPDecoder::new(Cursor::new(bytes))
            .map_err(|err| format!("Gagal membuka gambar WebP: {err}"))?;
        let (src_w, src_h) = decoder.dimensions();
        let has_alpha = decoder.has_alpha();
        let out_size = decoder
            .output_buffer_size()
            .ok_or_else(|| "Ukuran output WebP terlalu besar.".to_string())?;
        let mut raw = vec![0u8; out_size];
        decoder
            .read_image(&mut raw)
            .map_err(|err| format!("Gagal mendekode gambar WebP: {err}"))?;

        let rgba = if has_alpha {
            raw
        } else {
            let mut expanded = Vec::with_capacity((src_w as usize) * (src_h as usize) * 4);
            for rgb in raw.as_chunks::<3>().0 {
                expanded.extend_from_slice(&[rgb[0], rgb[1], rgb[2], 255]);
            }
            expanded
        };

        let (dst_w, dst_h) = match max_edge {
            Some(limit) => compute_thumbnail_dimensions(src_w, src_h, limit),
            None => (src_w, src_h),
        };

        if dst_w == src_w && dst_h == src_h {
            Ok((src_w, src_h, rgba))
        } else {
            Ok((
                dst_w,
                dst_h,
                downscale_rgba_area(&rgba, src_w, src_h, dst_w, dst_h),
            ))
        }
    }

    /// Downscaler area-averaging murni Rust yang halus dan tajam untuk fallback WebP.
    fn downscale_rgba_area(src: &[u8], src_w: u32, src_h: u32, dst_w: u32, dst_h: u32) -> Vec<u8> {
        let mut dst = vec![0u8; (dst_w as usize) * (dst_h as usize) * 4];
        let x_ratio = src_w as f32 / dst_w as f32;
        let y_ratio = src_h as f32 / dst_h as f32;

        for dy in 0..dst_h {
            let sy0 = (dy as f32 * y_ratio).floor() as u32;
            let sy1 = (((dy + 1) as f32 * y_ratio).ceil() as u32).clamp(sy0 + 1, src_h);
            for dx in 0..dst_w {
                let sx0 = (dx as f32 * x_ratio).floor() as u32;
                let sx1 = (((dx + 1) as f32 * x_ratio).ceil() as u32).clamp(sx0 + 1, src_w);
                let mut sum = [0u32; 4];
                let mut count = 0u32;
                for sy in sy0..sy1 {
                    let row_off = (sy as usize) * (src_w as usize) * 4;
                    for sx in sx0..sx1 {
                        let idx = row_off + (sx as usize) * 4;
                        sum[0] += src[idx] as u32;
                        sum[1] += src[idx + 1] as u32;
                        sum[2] += src[idx + 2] as u32;
                        sum[3] += src[idx + 3] as u32;
                        count += 1;
                    }
                }
                let out_idx = ((dy as usize) * (dst_w as usize) + (dx as usize)) * 4;
                let denom = count.max(1);
                dst[out_idx] = (sum[0] / denom) as u8;
                dst[out_idx + 1] = (sum[1] / denom) as u8;
                dst[out_idx + 2] = (sum[2] / denom) as u8;
                dst[out_idx + 3] = (sum[3] / denom) as u8;
            }
        }
        dst
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn compute_thumbnail_dimensions_preserves_portrait_and_landscape_hd() {
        assert_eq!(compute_thumbnail_dimensions(576, 1024, 720), (405, 720));
        assert_eq!(compute_thumbnail_dimensions(1280, 720, 720), (720, 405));
        assert_eq!(compute_thumbnail_dimensions(480, 360, 720), (480, 360));
    }

    #[test]
    fn decodes_embedded_app_window_icon_png_cleanly() {
        let icon_bytes = include_bytes!("../../assets/icon_window.png");
        let (w, h, rgba) = decode_rgba_image(icon_bytes, None).expect("icon PNG wajib terdekode");
        assert_eq!((w, h), (48, 48));
        assert_eq!(rgba.len(), 48 * 48 * 4);
    }

    #[test]
    fn decodes_and_scales_png_respecting_max_edge() {
        let icon_bytes = include_bytes!("../../assets/icon_window.png");
        let (w, h, rgba) =
            decode_rgba_image(icon_bytes, Some(24)).expect("skala WIC/image wajib berhasil");
        assert_eq!((w, h), (24, 24));
        assert_eq!(rgba.len(), 24 * 24 * 4);
    }
}
