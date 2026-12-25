//! Bounded owned RGBA extraction. No GDI handle/pointer crosses this API.
use super::registry::wide;
use windows::{
    core::PCWSTR,
    Win32::{
        Foundation::HANDLE,
        Graphics::Gdi::*,
        UI::{Shell::ExtractIconExW, WindowsAndMessaging::*},
    },
};
#[derive(Clone, Debug)]
pub struct IconRgba {
    pub width: u32,
    pub height: u32,
    pub pixels: Vec<u8>,
}
struct Icon(HICON);
impl Drop for Icon {
    fn drop(&mut self) {
        unsafe {
            let _ = DestroyIcon(self.0);
        }
    }
}
struct Dib {
    dc: HDC,
    bitmap: HBITMAP,
    previous: HGDIOBJ,
    bits: *mut u8,
    len: usize,
}
impl Dib {
    fn new(size: u32) -> Option<Self> {
        unsafe {
            let dc = CreateCompatibleDC(None);
            if dc.is_invalid() {
                return None;
            }
            let info = BITMAPINFO {
                bmiHeader: BITMAPINFOHEADER {
                    biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
                    biWidth: size as i32,
                    biHeight: -(size as i32),
                    biPlanes: 1,
                    biBitCount: 32,
                    biCompression: BI_RGB.0,
                    ..Default::default()
                },
                ..Default::default()
            };
            let mut bits = std::ptr::null_mut();
            let bitmap = match CreateDIBSection(
                dc,
                &info,
                DIB_RGB_COLORS,
                &mut bits,
                HANDLE::default(),
                0,
            ) {
                Ok(bitmap) => bitmap,
                Err(_) => {
                    let _ = DeleteDC(dc);
                    return None;
                }
            };
            let previous = SelectObject(dc, bitmap);
            if previous.is_invalid() || previous.0 as isize == -1 {
                let _ = DeleteObject(bitmap);
                let _ = DeleteDC(dc);
                return None;
            }
            Some(Self {
                dc,
                bitmap,
                previous,
                bits: bits.cast(),
                len: (size * size * 4) as usize,
            })
        }
    }
    fn render(&mut self, icon: HICON, size: u32, background: u8) -> Option<Vec<u8>> {
        unsafe {
            std::ptr::write_bytes(self.bits, background, self.len);
            DrawIconEx(
                self.dc,
                0,
                0,
                icon,
                size as i32,
                size as i32,
                0,
                None,
                DI_NORMAL,
            )
            .ok()?;
            // GDI may batch writes to DIB memory: flush before CPU reads.
            if !GdiFlush().as_bool() {
                return None;
            }
            Some(std::slice::from_raw_parts(self.bits, self.len).to_vec())
        }
    }
}
impl Drop for Dib {
    fn drop(&mut self) {
        unsafe {
            let _ = SelectObject(self.dc, self.previous);
            let _ = DeleteObject(self.bitmap);
            let _ = DeleteDC(self.dc);
        }
    }
}
/// Extract on a bounded worker/cache, not synchronously per visible row.
/// DrawIconEx supplies both legacy AND/XOR-mask and modern alpha handling. Two
/// backgrounds recover ordinary compositing alpha; nonrepresentable XOR icons
/// fail safely rather than showing an opaque black rectangle.
pub fn extract_icon(path: &str, size: u32) -> Option<IconRgba> {
    if !(16..=256).contains(&size) {
        return None;
    }
    let path = wide(path).ok()?;
    let mut raw = HICON::default();
    let count = unsafe { ExtractIconExW(PCWSTR(path.as_ptr()), 0, Some(&mut raw), None, 1) };
    let icon = (!raw.is_invalid()).then(|| Icon(raw));
    if count != 1 {
        return None;
    }
    let icon = icon?;
    let mut dib = Dib::new(size)?;
    let black = dib.render(icon.0, size, 0)?;
    let white = dib.render(icon.0, size, 255)?;
    let mut pixels = Vec::with_capacity(black.len());
    for (b, w) in black
        .as_chunks::<4>()
        .0
        .iter()
        .zip(white.as_chunks::<4>().0.iter())
    {
        if (0..3).any(|i| w[i] < b[i]) {
            return None;
        }
        let transparency = ((w[0] - b[0]) as u32 + (w[1] - b[1]) as u32 + (w[2] - b[2]) as u32) / 3;
        let alpha = 255 - transparency;
        for i in [2, 1, 0] {
            pixels.push(
                (b[i] as u32 * 255 + alpha / 2)
                    .checked_div(alpha)
                    .unwrap_or(0)
                    .min(255) as u8,
            );
        }
        pixels.push(alpha as u8);
    }
    Some(IconRgba {
        width: size,
        height: size,
        pixels,
    })
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn invalid_icons_fail_safely() {
        assert!(extract_icon("bad\0path", 32).is_none());
        assert!(extract_icon("no-such-owned-fixture.exe", 0).is_none());
    }
    #[test]
    fn native_fixture_icon_alpha_and_mask() {
        let temp = crate::scanner::tests::Temp::new();
        // Original 32x32 BGRA fixture: broad opaque/partial/transparent regions
        // avoid asserting source alpha at a resampled one-pixel boundary.
        for alpha in [true, false] {
            let size = 32u32;
            let image_bytes = 40 + size * size * 4 + size * 4;
            let mut ico = vec![0, 0, 1, 0, 1, 0, 32, 32, 0, 0, 1, 0, 32, 0];
            ico.extend(image_bytes.to_le_bytes());
            ico.extend(22u32.to_le_bytes());
            ico.extend(40u32.to_le_bytes());
            ico.extend(size.to_le_bytes());
            ico.extend((size * 2).to_le_bytes());
            ico.extend(1u16.to_le_bytes());
            ico.extend(32u16.to_le_bytes());
            ico.extend([0u8; 24]);
            for _y in 0..size {
                for x in 0..size {
                    if alpha && (8..24).contains(&x) {
                        ico.extend([0, 0, 128, 128]);
                    } else {
                        ico.extend([
                            0,
                            0,
                            if x < 8 { 255 } else { 0 },
                            if alpha && x < 8 { 255 } else { 0 },
                        ]);
                    }
                }
            }
            for _y in 0..size {
                ico.extend([0, 255, 255, 255]);
            }
            let path = temp.0.join(format!("fixture-{alpha}.ico"));
            std::fs::write(&path, ico).unwrap();
            let icon = extract_icon(path.to_str().unwrap(), 32).expect("native fixture icon");
            assert_eq!(icon.pixels.len(), 32 * 32 * 4);
            let opaque = &icon.pixels[(16 * 32 + 3) * 4..][..4];
            let transparent = &icon.pixels[(16 * 32 + 28) * 4..][..4];
            assert!(
                opaque[0] > 240 && opaque[1] < 10 && opaque[2] < 10 && opaque[3] > 240,
                "opaque: {opaque:?}"
            );
            assert!(transparent[3] < 10, "transparent: {transparent:?}");
            if alpha {
                let partial = &icon.pixels[(16 * 32 + 16) * 4..][..4];
                assert!(
                    (115..=140).contains(&partial[3]),
                    "partial alpha: {partial:?}"
                );
            }
        }
    }
}
