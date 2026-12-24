//! Window-local paint buffers: a redraw uses the bitmap and the fonts of the last one again.
use super::*;

#[derive(Default)]
pub(super) struct Surface {
    pub(super) dc: HDC,
    pub(super) bits: *mut u32, // null without `dib`
    bitmap: HBITMAP,
    original: HGDIOBJ,
    wh: (i32, i32, bool),
    fonts: Vec<(&'static str, i32, i32, HFONT)>, // face, size in pixels, weight
}

impl Surface {
    /// A `w` x `h` picture is selected into `dc`; the old one stays when the size is the same. False = no memory for it.
    pub(super) unsafe fn resize(&mut self, output: HDC, w: i32, h: i32, dib: bool) -> bool {
        if w < 1 || h < 1 {
            return false;
        }
        if self.wh == (w, h, dib) {
            return true;
        }
        if self.dc.is_null() {
            self.dc = CreateCompatibleDC(output);
        }
        if self.dc.is_null() {
            return false;
        }
        let (bitmap, bits) = if dib { crate::mac::dib(output, w, h) } else { (CreateCompatibleBitmap(output, w, h), null_mut()) };
        if bitmap.is_null() {
            return false;
        }
        let old = SelectObject(self.dc, bitmap);
        if self.bitmap.is_null() {
            self.original = old;
        } else {
            DeleteObject(self.bitmap);
        }
        (self.bitmap, self.bits, self.wh) = (bitmap, bits, (w, h, dib));
        true
    }

    /// The font, made at its first use and deleted with the surface.
    pub(super) unsafe fn font(&mut self, face: &'static str, px: i32, weight: i32) -> HFONT {
        if let Some(f) = self.fonts.iter().find(|f| (f.0, f.1, f.2) == (face, px, weight)) {
            return f.3;
        }
        let f = CreateFontW(-px, 0, 0, 0, weight, 0, 0, 0, 1, 0, 0, 5, 0, wide(face).as_ptr());
        self.fonts.push((face, px, weight, f));
        f
    }
}

impl Drop for Surface {
    fn drop(&mut self) {
        unsafe {
            if !self.bitmap.is_null() {
                SelectObject(self.dc, self.original);
                DeleteObject(self.bitmap);
            }
            if !self.dc.is_null() {
                DeleteDC(self.dc);
            }
            for f in self.fonts.drain(..) {
                DeleteObject(f.3);
            }
        }
    }
}
