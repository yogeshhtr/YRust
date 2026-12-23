//! rust-settings: the home grid of pages and the page icons (little cubes). Nothing here moves: every change shows at once.

use super::*;
use crate::glyphs::{GLYPHS, Seg};
use std::collections::HashMap;
use windows_sys::Win32::Graphics::GdiPlus::*;

/// What the pointer is doing.
#[derive(Default)]
pub(super) struct Fx {
    pub pressed: Option<usize>, // the tile under a held button
    pub back_hover: bool,
    wheel: f32, // the part of a wheel step smaller than a pixel
}

thread_local! { pub(super) static FX: RefCell<Fx> = RefCell::new(Fx::default()) }

impl Fx {
    /// A new view appears.
    pub(super) fn enter(&mut self) {
        (self.back_hover, self.pressed) = (false, None);
        draw::forget_scroll();
    }
    /// How far (logical px) a wheel step of `delta` scrolls; touchpads send many tiny ones, so fractions add up.
    pub(super) fn wheel(&mut self, delta: i16) -> i32 {
        self.wheel -= delta as f32 * 100.0 / 120.0;
        let by = self.wheel.trunc();
        self.wheel -= by;
        by as i32
    }
}

/// The tiles of the home grid (device px, not scrolled): four, three or two in a line.
pub(super) fn tiles(n: usize, cw: i32, dpi: i32) -> Vec<RECT> {
    let p = |v: i32| v * dpi / 96;
    let cols = columns(cw, dpi) as i32;
    let w = ((cw - p(48)) / cols).min(p(232));
    let left = (cw - w * cols) / 2;
    (0..n as i32)
        .map(|i| {
            let (x, y) = (left + (i % cols) * w, p(98) + (i / cols) * p(136));
            RECT { left: x + p(7), top: y + p(7), right: x + w - p(7), bottom: y + p(129) }
        })
        .collect()
}

pub(super) fn columns(cw: i32, dpi: i32) -> usize {
    let w = cw * 96 / dpi.max(1);
    if w >= 800 { 4 } else if w >= 560 { 3 } else { 2 }
}

/// The most the home grid can be scrolled (logical px).
pub(super) fn home_max_scroll(n: usize, cw: i32, ch: i32, dpi: i32) -> i32 {
    let end = tiles(n, cw, dpi).last().map_or(0, |r| r.bottom * 96 / dpi.max(1));
    (end + 24 - ch * 96 / dpi.max(1)).max(0)
}

pub(super) fn tile_at(n: usize, cw: i32, dpi: i32, scroll: i32, x: i32, y: i32) -> Option<usize> {
    let y = y + scroll * dpi / 96;
    tiles(n, cw, dpi).iter().position(|r| x >= r.left && x < r.right && y >= r.top && y < r.bottom)
}

/// The back button of a page (device px).
pub(super) fn back_rect(cw: i32, dpi: i32) -> RECT {
    let p = |v: i32| v * dpi / 96;
    let l = col(cw, dpi).0;
    RECT { left: l, top: p(24), right: l + p(40), bottom: p(64) }
}

fn argb(color: u32, a: f32) -> u32 {
    ((a.clamp(0.0, 1.0) * 255.0) as u32) << 24 | (color & 255) << 16 | (color & 0xFF00) | (color >> 16 & 255)
}

unsafe fn rounded(x: f32, y: f32, w: f32, h: f32, d: f32) -> *mut GpPath {
    unsafe {
        let mut path = null_mut();
        GdipCreatePath(FillModeAlternate, &mut path);
        let d = d.min(w).min(h).max(0.1);
        GdipAddPathArc(path, x, y, d, d, 180.0, 90.0);
        GdipAddPathArc(path, x + w - d, y, d, d, 270.0, 90.0);
        GdipAddPathArc(path, x + w - d, y + h - d, d, d, 0.0, 90.0);
        GdipAddPathArc(path, x, y + h - d, d, d, 90.0, 90.0);
        GdipClosePathFigure(path);
        path
    }
}

unsafe fn fill(g: *mut GpGraphics, path: *mut GpPath, color: u32) {
    unsafe {
        let mut br = null_mut();
        GdipCreateSolidFill(color, &mut br);
        GdipFillPath(g, br as *mut GpBrush, path);
        GdipDeleteBrush(br as *mut GpBrush);
    }
}

/// A top-to-bottom gradient over `y0..y1`.
unsafe fn shade(g: *mut GpGraphics, path: *mut GpPath, y0: f32, y1: f32, top: u32, bottom: u32) {
    unsafe {
        let mut br = null_mut();
        let (a, b) = (PointF { X: 0.0, Y: y0 }, PointF { X: 0.0, Y: y1 });
        if GdipCreateLineBrush(&a, &b, top, bottom, WrapModeTileFlipXY, &mut br) == Ok {
            GdipFillPath(g, br as *mut GpBrush, path);
            GdipDeleteBrush(br as *mut GpBrush);
        }
    }
}

unsafe fn glyph_path(segs: &[Seg], x: f32, y: f32, k: f32) -> *mut GpPath {
    unsafe {
        let mut path = null_mut();
        GdipCreatePath(FillModeAlternate, &mut path);
        let at = |px: f32, py: f32| (x + px * k, y + py * k);
        let mut pen = (0.0, 0.0);
        for s in segs {
            match *s {
                Seg::M(px, py) => {
                    GdipStartPathFigure(path);
                    pen = at(px, py);
                }
                Seg::L(px, py) => {
                    let to = at(px, py);
                    GdipAddPathLine(path, pen.0, pen.1, to.0, to.1);
                    pen = to;
                }
                Seg::C(ax, ay, bx, by, px, py) => {
                    let (a, b, to) = (at(ax, ay), at(bx, by), at(px, py));
                    GdipAddPathBezier(path, pen.0, pen.1, a.0, a.1, b.0, b.1, to.0, to.1);
                    pen = to;
                }
                Seg::Z => {
                    GdipClosePathFigure(path);
                }
            }
        }
        path
    }
}

/// The glyph of page `i` in one colour, `k` px per grid unit; strokes in `lines`.
unsafe fn glyph(g: *mut GpGraphics, i: usize, x: f32, y: f32, k: f32, ink: u32, lines: u32) {
    unsafe {
        let Some(gl) = GLYPHS.get(i) else { return };
        let width = if gl.body.is_empty() { 2.3 } else { 1.8 } * k;
        for (segs, color, filled) in [(gl.body, ink, true), (gl.detail, lines, false)] {
            if segs.is_empty() {
                continue;
            }
            let path = glyph_path(segs, x, y, k);
            if filled {
                fill(g, path, color);
            }
            let mut pen = null_mut();
            GdipCreatePen1(color, width, UnitPixel, &mut pen);
            GdipSetPenLineCap197819(pen, LineCapRound, LineCapRound, DashCapRound);
            GdipSetPenLineJoin(pen, LineJoinRound);
            GdipDrawPath(g, pen, path);
            GdipDeletePen(pen);
            GdipDeletePath(path);
        }
    }
}

/// A raised cube face: two darker slabs under it give the thickness; `press` pushes the face down into them.
unsafe fn cube(g: *mut GpGraphics, i: usize, x: f32, y: f32, s: f32, alpha: f32, press: f32) {
    unsafe {
        let tile = ICONS.get(i).map_or(0x808080, |t| t.1);
        let u = s / 48.0;
        let slab = |x0: f32, y0: f32, color: u32| {
            let p = rounded(x + x0 * u, y + y0 * u, 40.0 * u, 38.0 * u, 20.0 * u);
            fill(g, p, argb(color, alpha));
            p
        };
        GdipDeletePath(slab(5.0, 9.0, mix(tile, 0, 0.45)));
        GdipDeletePath(slab(3.0 + press, 5.0 + 2.0 * press, mix(tile, 0, 0.25)));
        let (fx, fy) = (2.0 + 2.5 * press, 1.0 + 5.0 * press);
        let face = slab(fx, fy, tile);
        shade(g, face, y, y + s, argb(0xFFFFFF, 0.14 * alpha), argb(0, 0.08 * alpha));
        let mut pen = null_mut();
        GdipCreatePen1(argb(mix(tile, 0xFF_FFFF, 0.45), alpha), u.max(1.0), UnitPixel, &mut pen);
        GdipDrawPath(g, pen, face);
        GdipDeletePen(pen);
        GdipDeletePath(face);
        let k = u * 1.1;
        let white = argb(0xFF_FFFF, alpha);
        let cut = GLYPHS.get(i).is_some_and(|gl| gl.cut);
        glyph(g, i, x + (fx + 20.0) * u - 12.0 * k, y + (fy + 19.0) * u - 12.0 * k, k, white, if cut { argb(tile, alpha) } else { white });
    }
}

const PX_PARGB: i32 = 0x000E_200B;
const CUBE_CACHE_MAX: usize = 64;

type CubeKey = (usize, i32, u8);

struct CachedCube {
    gp: *mut GpBitmap,
    _buf: Box<[u32]>,
    px: i32,
}

impl Drop for CachedCube {
    fn drop(&mut self) {
        if !self.gp.is_null() {
            unsafe { GdipDisposeImage(self.gp as *mut GpImage) };
        }
    }
}

thread_local! {
    static CUBE_CACHE: RefCell<HashMap<CubeKey, CachedCube>> = RefCell::new(HashMap::new());
}

/// Releases cached GDI+ cube bitmaps before shutdown.
pub(super) fn clear_cache() {
    CUBE_CACHE.with_borrow_mut(HashMap::clear);
}

/// Quantized square bitmap size for caching a cube rendered at `s` px so it is not rebuilt on every paint.
pub(super) fn cube_cache_px(s: f32) -> i32 {
    if s <= 64.0 { 64 } else if s <= 128.0 { 128 } else { 256 }
}

/// Quantized press depth (0..=8) for cube cache keys.
pub(super) fn press_bucket(press: f32) -> u8 {
    (press.clamp(0.0, 1.0) * 8.0).round() as u8
}

unsafe fn cached_cube(i: usize, s: f32, press: f32) -> Option<(*mut GpBitmap, i32)> {
    let px = cube_cache_px(s);
    let press_q = press_bucket(press);
    let key = (i, px, press_q);
    CUBE_CACHE.with_borrow_mut(|m| {
        if let Some(c) = m.get(&key) {
            return Some((c.gp, c.px));
        }
        if m.len() >= CUBE_CACHE_MAX {
            m.clear();
        }
        let mut buf = vec![0u32; (px * px) as usize].into_boxed_slice();
        let mut bmp: *mut GpBitmap = null_mut();
        if unsafe { GdipCreateBitmapFromScan0(px, px, px * 4, PX_PARGB, buf.as_mut_ptr() as *mut u8, &mut bmp) } != Ok || bmp.is_null() {
            return None;
        }
        let mut g: *mut GpGraphics = null_mut();
        if unsafe { GdipGetImageGraphicsContext(bmp as *mut GpImage, &mut g) } != Ok || g.is_null() {
            unsafe { GdipDisposeImage(bmp as *mut GpImage) };
            return None;
        }
        unsafe {
            GdipSetSmoothingMode(g, SmoothingModeAntiAlias);
            GdipSetPixelOffsetMode(g, PixelOffsetModeHalf);
            cube(g, i, 0.0, 0.0, px as f32, 1.0, press_q as f32 / 8.0);
            GdipDeleteGraphics(g);
        }
        m.insert(key, CachedCube { gp: bmp, _buf: buf, px });
        Some((bmp, px))
    })
}

unsafe fn alpha_attrs(alpha: f32) -> *mut GpImageAttributes {
    if alpha >= 0.999 {
        return null_mut();
    }
    let mut attrs: *mut GpImageAttributes = null_mut();
    if unsafe { GdipCreateImageAttributes(&mut attrs) } != Ok || attrs.is_null() {
        return null_mut();
    }
    let mut m: ColorMatrix = unsafe { std::mem::zeroed() };
    m.m[0] = 1.0;
    m.m[6] = 1.0;
    m.m[12] = 1.0;
    m.m[18] = alpha.clamp(0.0, 1.0);
    m.m[24] = 1.0;
    if unsafe { GdipSetImageAttributesColorMatrix(attrs, ColorAdjustTypeBitmap, 1, &m, null(), ColorMatrixFlagsDefault) } != Ok {
        unsafe { GdipDisposeImageAttributes(attrs) };
        return null_mut();
    }
    attrs
}

/// Runs `f` on a shared anti-aliased GDI+ canvas for `dc`, always releasing the graphics handle afterwards.
pub(super) unsafe fn with_canvas(dc: HDC, f: impl FnOnce(*mut GpGraphics)) {
    unsafe {
        let mut g = null_mut();
        if GdipCreateFromHDC(dc, &mut g) != Ok || g.is_null() {
            return;
        }
        GdipSetSmoothingMode(g, SmoothingModeAntiAlias);
        GdipSetPixelOffsetMode(g, PixelOffsetModeHalf);
        f(g);
        GdipDeleteGraphics(g);
    }
}

/// Fills a rounded (or sharp when `d <= 0`) rect on an existing GDI+ canvas with opacity `a` (0..1); skips empty rects and zero alpha.
pub(super) unsafe fn fill_rounded_on(g: *mut GpGraphics, r: RECT, color: u32, a: f32, d: i32) {
    if a <= 0.0 || r.right <= r.left || r.bottom <= r.top {
        return;
    }
    unsafe {
        if d <= 0 {
            let mut br = null_mut();
            if GdipCreateSolidFill(argb(color, a), &mut br) == Ok && !br.is_null() {
                GdipFillRectangle(g, br as *mut GpBrush, r.left as f32, r.top as f32, (r.right - r.left) as f32, (r.bottom - r.top) as f32);
                GdipDeleteBrush(br as *mut GpBrush);
            }
            return;
        }
        let p = rounded(r.left as f32, r.top as f32, (r.right - r.left) as f32, (r.bottom - r.top) as f32, d as f32);
        fill(g, p, argb(color, a));
        GdipDeletePath(p);
    }
}

/// Draws the icon of page `i` onto an existing GDI+ canvas (cached bitmap for 3D cubes; direct glyph for monochrome square styles).
pub(super) unsafe fn icon_on(g: *mut GpGraphics, i: usize, cx: f32, cy: f32, s: f32, alpha: f32, press: f32, mono: Option<u32>) {
    if alpha <= 0.0 || s <= 0.0 {
        return;
    }
    unsafe {
        if let Some(ink) = mono {
            let k = s * 0.62 / 24.0;
            let c = argb(ink, alpha);
            glyph(g, i, cx - 12.0 * k, cy - 12.0 * k, k, c, c);
        } else if let Some((bmp, px)) = cached_cube(i, s, press) {
            let attrs = alpha_attrs(alpha);
            GdipSetInterpolationMode(g, InterpolationModeHighQualityBilinear);
            GdipDrawImageRectRect(g, bmp as *mut GpImage, cx - s / 2.0, cy - s / 2.0, s, s, 0.0, 0.0, px as f32, px as f32, UnitPixel, attrs, 0, null_mut());
            if !attrs.is_null() {
                GdipDisposeImageAttributes(attrs);
            }
        } else {
            cube(g, i, cx - s / 2.0, cy - s / 2.0, s, alpha, press);
        }
    }
}

/// The icon of page `i`, `s` px wide around (cx, cy): a small cube; square styles get the bare glyph in `mono`.
pub(super) unsafe fn icon(dc: HDC, i: usize, cx: f32, cy: f32, s: f32, alpha: f32, press: f32, mono: Option<u32>) {
    if alpha <= 0.0 || s <= 0.0 {
        return;
    }
    unsafe {
        with_canvas(dc, |g| icon_on(g, i, cx, cy, s, alpha, press, mono));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn home_tiles_are_hit_where_they_are_drawn() {
        for (cw, dpi, cols) in [(940, 96, 4), (700, 96, 3), (1410, 144, 4), (400, 96, 2)] {
            let t = tiles(11, cw, dpi);
            assert_eq!(columns(cw, dpi), cols);
            for (i, r) in t.iter().enumerate() {
                assert!(r.left >= 0 && r.right <= cw);
                assert_eq!(tile_at(11, cw, dpi, 0, (r.left + r.right) / 2, (r.top + r.bottom) / 2), Some(i));
                assert!(t[i + 1..].iter().all(|o| o.left >= r.right || o.top >= r.bottom || o.right <= r.left));
            }
        }
        assert_eq!(home_max_scroll(11, 940, 620, 96), 0);
        assert!(home_max_scroll(11, 400, 620, 96) > 0);
    }

    #[test]
    fn cube_cache_quantizers_stay_in_range() {
        assert_eq!(cube_cache_px(38.0), 64);
        assert_eq!(cube_cache_px(64.0), 64);
        assert_eq!(cube_cache_px(80.0), 128);
        assert_eq!(cube_cache_px(140.0), 256);
        assert_eq!(press_bucket(-0.5), 0);
        assert_eq!(press_bucket(0.0), 0);
        assert_eq!(press_bucket(0.5), 4);
        assert_eq!(press_bucket(2.0), 8);
    }

    #[test]
    fn small_wheel_steps_add_up() {
        let mut fx = Fx::default();
        assert_eq!(fx.wheel(-120), 100);
        let small: i32 = (0..120).map(|_| fx.wheel(-1)).sum();
        assert!((99..=100).contains(&small), "{small}"); // the last pixel may still be a rounding error away
    }
}
