//! Anti-aliased drawing with GDI+ (built into Windows) into a per-pixel-alpha
//! layered window. Coordinates are in 96-dpi units; the canvas scales for DPI.

use std::ffi::c_void;
use std::mem::{size_of, zeroed};
use std::ptr::null_mut;

use windows_sys::Win32::Foundation::*;
use windows_sys::Win32::Graphics::Gdi::*;
use windows_sys::Win32::Graphics::GdiPlus::*;
use windows_sys::Win32::UI::Shell::SHCreateMemStream;
use windows_sys::Win32::UI::WindowsAndMessaging::*;

const PIXEL_FORMAT_32BPP_PARGB: i32 = 0x000E_200B;

pub fn startup() {
    unsafe {
        let mut token = 0usize;
        let input = GdiplusStartupInput {
            GdiplusVersion: 1,
            DebugEventCallback: 0,
            SuppressBackgroundThread: 0,
            SuppressExternalCodecs: 0,
        };
        GdiplusStartup(&mut token, &input, null_mut());
    }
}

thread_local! {
    /// Decoded embedded images, keyed by the address of their bytes (decoded once, kept forever).
    static IMAGES: std::cell::RefCell<Vec<(usize, *mut GpBitmap)>> = const { std::cell::RefCell::new(Vec::new()) };
}

fn cached_image(png: &'static [u8]) -> *mut GpBitmap {
    let key = png.as_ptr() as usize;
    IMAGES.with(|cache| {
        if let Some(&(_, img)) = cache.borrow().iter().find(|(k, _)| *k == key) {
            return img;
        }
        let mut img = null_mut();
        unsafe {
            // The stream must outlive the bitmap; both live for the whole run.
            let stream = SHCreateMemStream(png.as_ptr(), png.len() as u32);
            if !stream.is_null() {
                GdipCreateBitmapFromStream(stream, &mut img);
            }
        }
        cache.borrow_mut().push((key, img));
        img
    })
}

#[derive(Clone, Copy)]
pub enum Align {
    Left,
    Center,
    Right,
}

pub struct Canvas {
    dc: HDC,
    bmp: HBITMAP,
    old: HGDIOBJ,
    img: *mut GpBitmap,
    g: *mut GpGraphics,
    w: i32,
    h: i32,
}

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(Some(0)).collect()
}

impl Canvas {
    /// `w`, `h` in device pixels.
    pub fn new(w: i32, h: i32, scale: f32) -> Canvas {
        unsafe {
            let screen = GetDC(null_mut());
            let dc = CreateCompatibleDC(screen);
            ReleaseDC(null_mut(), screen);

            let mut bi: BITMAPINFO = zeroed();
            bi.bmiHeader.biSize = size_of::<BITMAPINFOHEADER>() as u32;
            bi.bmiHeader.biWidth = w;
            bi.bmiHeader.biHeight = -h; // top-down
            bi.bmiHeader.biPlanes = 1;
            bi.bmiHeader.biBitCount = 32;
            bi.bmiHeader.biCompression = BI_RGB as _;
            let mut bits: *mut c_void = null_mut();
            let bmp = CreateDIBSection(dc, &bi, DIB_RGB_COLORS, &mut bits, null_mut(), 0);
            let old = SelectObject(dc, bmp);

            // GDI+ draws straight into the DIB's memory with premultiplied alpha.
            let mut img = null_mut();
            GdipCreateBitmapFromScan0(w, h, w * 4, PIXEL_FORMAT_32BPP_PARGB as _, bits as _, &mut img);
            let mut g = null_mut();
            GdipGetImageGraphicsContext(img as *mut GpImage, &mut g);
            GdipSetSmoothingMode(g, SmoothingModeAntiAlias);
            GdipSetTextRenderingHint(g, TextRenderingHintAntiAliasGridFit);
            GdipScaleWorldTransform(g, scale, scale, MatrixOrderPrepend);
            GdipGraphicsClear(g, 0);

            Canvas { dc, bmp, old, img, g, w, h }
        }
    }

    fn brush(color: u32) -> *mut GpBrush {
        let mut b = null_mut();
        unsafe { GdipCreateSolidFill(color, &mut b) };
        b as *mut GpBrush
    }

    fn pen(color: u32, width: f32) -> *mut GpPen {
        let mut p = null_mut();
        unsafe {
            GdipCreatePen1(color, width, UnitWorld, &mut p);
            GdipSetPenStartCap(p, LineCapRound);
            GdipSetPenEndCap(p, LineCapRound);
        }
        p
    }

    pub fn round_rect(&self, x: f32, y: f32, w: f32, h: f32, r: f32, fill: u32, border: u32) {
        unsafe {
            let mut path = null_mut();
            GdipCreatePath(FillModeAlternate, &mut path);
            let d = r * 2.0;
            GdipAddPathArc(path, x, y, d, d, 180.0, 90.0);
            GdipAddPathArc(path, x + w - d, y, d, d, 270.0, 90.0);
            GdipAddPathArc(path, x + w - d, y + h - d, d, d, 0.0, 90.0);
            GdipAddPathArc(path, x, y + h - d, d, d, 90.0, 90.0);
            GdipClosePathFigure(path);
            let b = Self::brush(fill);
            GdipFillPath(self.g, b, path);
            GdipDeleteBrush(b);
            if border != 0 {
                let p = Self::pen(border, 1.0);
                GdipDrawPath(self.g, p, path);
                GdipDeletePen(p);
            }
            GdipDeletePath(path);
        }
    }

    /// Full track circle plus a clockwise arc from 12 o'clock covering `frac` (0..1).
    pub fn ring(&self, cx: f32, cy: f32, r: f32, width: f32, track: u32, color: u32, frac: f64) {
        unsafe {
            let p = Self::pen(track, width);
            GdipDrawArc(self.g, p, cx - r, cy - r, r * 2.0, r * 2.0, 0.0, 360.0);
            GdipDeletePen(p);
            if frac > 0.0 {
                let p = Self::pen(color, width);
                GdipDrawArc(self.g, p, cx - r, cy - r, r * 2.0, r * 2.0, -90.0, 360.0 * frac.min(1.0) as f32);
                GdipDeletePen(p);
            }
        }
    }

    pub fn circle(&self, cx: f32, cy: f32, r: f32, color: u32) {
        unsafe {
            let b = Self::brush(color);
            GdipFillEllipse(self.g, b, cx - r, cy - r, r * 2.0, r * 2.0);
            GdipDeleteBrush(b);
        }
    }

    /// Draw an embedded PNG scaled into a circle of radius `r`, on a filled disc.
    pub fn image_circle(&self, png: &'static [u8], cx: f32, cy: f32, r: f32, backdrop: u32) {
        self.circle(cx, cy, r, backdrop);
        let img = cached_image(png);
        if img.is_null() {
            return;
        }
        unsafe {
            let mut path = null_mut();
            GdipCreatePath(FillModeAlternate, &mut path);
            GdipAddPathEllipse(path, cx - r, cy - r, r * 2.0, r * 2.0);
            GdipSetClipPath(self.g, path, CombineModeReplace);
            GdipSetInterpolationMode(self.g, InterpolationModeHighQualityBicubic);
            // Inset so a rim of the backdrop shows around the image.
            let ir = r * 0.82;
            GdipDrawImageRect(self.g, img as *mut GpImage, cx - ir, cy - ir, ir * 2.0, ir * 2.0);
            GdipResetClip(self.g);
            GdipDeletePath(path);
        }
    }

    pub fn line(&self,x1: f32, y1: f32, x2: f32, y2: f32, width: f32, color: u32) {
        unsafe {
            let p = Self::pen(color, width);
            GdipDrawLine(self.g, p, x1, y1, x2, y2);
            GdipDeletePen(p);
        }
    }

    /// Rounded progress bar of height `h`.
    pub fn bar(&self, x: f32, y: f32, w: f32, h: f32, frac: f64, track: u32, color: u32) {
        let (x0, x1, cy) = (x + h / 2.0, x + w - h / 2.0, y + h / 2.0);
        self.line(x0, cy, x1, cy, h, track);
        if frac > 0.0 {
            self.line(x0, cy, x0 + (x1 - x0) * frac.min(1.0) as f32, cy, h, color);
        }
    }

    #[allow(clippy::too_many_arguments)]
    pub fn text(&self, s: &str, x: f32, y: f32, w: f32, h: f32, size: f32, bold: bool, color: u32, align: Align) {
        unsafe {
            let face = wide(if bold { "Segoe UI Semibold" } else { "Segoe UI" });
            let mut family = null_mut();
            GdipCreateFontFamilyFromName(face.as_ptr(), null_mut(), &mut family);
            let mut font = null_mut();
            GdipCreateFont(family, size, FontStyleRegular, UnitPixel, &mut font);
            let mut fmt = null_mut();
            GdipCreateStringFormat(StringFormatFlagsNoWrap, 0, &mut fmt);
            GdipSetStringFormatAlign(
                fmt,
                match align {
                    Align::Left => StringAlignmentNear,
                    Align::Center => StringAlignmentCenter,
                    Align::Right => StringAlignmentFar,
                },
            );
            GdipSetStringFormatLineAlign(fmt, StringAlignmentCenter);
            GdipSetStringFormatTrimming(fmt, StringTrimmingEllipsisCharacter);
            let b = Self::brush(color);
            let text: Vec<u16> = s.encode_utf16().collect();
            let rect = RectF { X: x, Y: y, Width: w, Height: h };
            GdipDrawString(self.g, text.as_ptr(), text.len() as i32, font, &rect, fmt, b);
            GdipDeleteBrush(b);
            GdipDeleteStringFormat(fmt);
            GdipDeleteFont(font);
            GdipDeleteFontFamily(family);
        }
    }

    /// Push the pixels to a layered window, moving/resizing it to (x, y, w, h).
    pub fn present(mut self, hwnd: HWND, x: i32, y: i32) {
        unsafe {
            GdipDeleteGraphics(self.g);
            self.g = null_mut();
            GdipDisposeImage(self.img as *mut GpImage);
            self.img = null_mut();

            let dst = POINT { x, y };
            let size = SIZE { cx: self.w, cy: self.h };
            let src = POINT { x: 0, y: 0 };
            let blend = BLENDFUNCTION {
                BlendOp: AC_SRC_OVER as u8,
                BlendFlags: 0,
                SourceConstantAlpha: 255,
                AlphaFormat: AC_SRC_ALPHA as u8,
            };
            UpdateLayeredWindow(hwnd, null_mut(), &dst, &size, self.dc, &src, 0, &blend, ULW_ALPHA);
        }
    }
}

impl Drop for Canvas {
    fn drop(&mut self) {
        unsafe {
            if !self.g.is_null() {
                GdipDeleteGraphics(self.g);
            }
            if !self.img.is_null() {
                GdipDisposeImage(self.img as *mut GpImage);
            }
            SelectObject(self.dc, self.old);
            DeleteObject(self.bmp);
            DeleteDC(self.dc);
        }
    }
}
