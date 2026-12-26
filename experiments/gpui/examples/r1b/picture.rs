use gpui_kit::{
    Context, Image, ImageFormat, InteractiveElement, IntoElement, ParentElement, Render,
    StatefulInteractiveElement, Styled, Window,
    component::{ActiveTheme, Disableable, button::Button, label::Label},
    div, img, px,
};
use std::sync::Arc;

pub(super) struct Picture {
    full: Arc<Image>,
    square: Arc<Image>,
    cropped: bool,
    zoom: u8,
}

impl Picture {
    #[cfg(test)]
    pub(super) fn preview(&self) -> (u8, bool) {
        (self.zoom, self.cropped)
    }
    pub(super) fn sample_image() -> Option<Arc<Image>> {
        bitmap(false)
            .ok()
            .map(|bytes| Arc::new(Image::from_bytes(ImageFormat::Bmp, bytes)))
    }
    pub(super) fn new() -> Option<Self> {
        let raster = |crop| {
            bitmap(crop)
                .ok()
                .map(|bytes| Arc::new(Image::from_bytes(ImageFormat::Bmp, bytes)))
        };
        Some(Self {
            full: raster(false)?,
            square: raster(true)?,
            cropped: false,
            zoom: 2,
        })
    }
}

impl Render for Picture {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let image = if self.cropped {
            &self.square
        } else {
            &self.full
        };
        let (w, h) = if self.cropped { (48., 48.) } else { (96., 64.) };
        let scale = f32::from(self.zoom);
        div()
            .flex()
            .flex_col()
            .size_full()
            .p_4()
            .gap_3()
            .bg(cx.theme().background)
            .text_color(cx.theme().foreground)
            .child(Label::new(format!(
                "合成画像　{} × {}　{}%（保存されません）",
                w,
                h,
                self.zoom as u16 * 100
            )))
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .gap_2()
                    .child(
                        Button::new("smaller")
                            .label("縮小")
                            .disabled(self.zoom == 1)
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.zoom = this.zoom.saturating_sub(1).max(1);
                                cx.notify();
                            })),
                    )
                    .child(
                        Button::new("larger")
                            .label("拡大")
                            .disabled(self.zoom == 4)
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.zoom = (this.zoom + 1).min(4);
                                cx.notify();
                            })),
                    )
                    .child(
                        Button::new("crop")
                            .label("中央を切り抜く")
                            .disabled(self.cropped)
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.cropped = true;
                                cx.notify();
                            })),
                    )
                    .child(
                        Button::new("cancel")
                            .label("変更を取り消す")
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.cropped = false;
                                this.zoom = 2;
                                cx.notify();
                            })),
                    ),
            )
            .child(
                div()
                    .id("preview")
                    .flex_1()
                    .min_h_0()
                    .overflow_scroll()
                    .child(img(image.clone()).w(px(w * scale)).h(px(h * scale))),
            )
    }
}

const MIB: u64 = 1024 * 1024;
#[derive(Debug, PartialEq, Eq)]
enum Limit {
    Bytes,
    Side,
    Pixels,
    Memory,
}

fn inspect(bytes: u64, width: u64, height: u64) -> Result<(), Limit> {
    if !(1..=64 * MIB).contains(&bytes) {
        return Err(Limit::Bytes);
    }
    if !(1..=16384).contains(&width) || !(1..=16384).contains(&height) {
        return Err(Limit::Side);
    }
    budget(bytes, width * height)
}

fn budget(bytes: u64, pixels: u64) -> Result<(), Limit> {
    if pixels > 64_000_000 {
        return Err(Limit::Pixels);
    }
    // Same two RGBA buffers, two 512-square buffers and WebP reserve as v2.
    if pixels * 8 + 512 * 512 * 8 + 16 * MIB + bytes > 256 * MIB {
        return Err(Limit::Memory);
    }
    Ok(())
}

// Only this generated raster reaches GPUI. No input path or external decoder.
fn bitmap(crop: bool) -> Result<Vec<u8>, Limit> {
    let (w, h, left, bottom) = if crop {
        (48u32, 48u32, 24i32, 8i32)
    } else {
        (96, 64, 0, 0)
    };
    let size = 54 + w * h * 4;
    inspect(size.into(), w.into(), h.into())?;
    let mut bytes = Vec::with_capacity(size as usize);
    bytes.extend_from_slice(b"BM");
    for n in [size, 0, 54, 40, w, h, 0x00200001, 0, size - 54, 0, 0, 0, 0] {
        bytes.extend_from_slice(&n.to_le_bytes());
    }
    for y in bottom..bottom + h as i32 {
        for x in left..left + w as i32 {
            let bgra = if y < 14 {
                [146, 113, 36, 255]
            } else if y < 45 - (x - 29).abs() || y < 34 - (x - 68).abs() {
                [80, 99, 49, 255]
            } else if (x - 58).pow(2) + (y - 43).pow(2) < 64 {
                [58, 190, 255, 255]
            } else {
                [240, 213, 148, 255]
            };
            bytes.extend_from_slice(&bgra);
        }
    }
    Ok(bytes)
}

#[test]
fn preflight_rejects_before_expansion() {
    for (n, accepted) in [
        (64 * MIB - 1, true),
        (64 * MIB, true),
        (64 * MIB + 1, false),
    ] {
        assert_eq!(inspect(n, 1, 1).is_ok(), accepted);
    }
    for (side, accepted) in [(16383, true), (16384, true), (16385, false), (0, false)] {
        assert_eq!(inspect(1, side, 1).is_ok(), accepted);
        assert_eq!(inspect(1, 1, side).is_ok(), accepted);
    }
    for (pixels, reason) in [
        (63_999_999, Limit::Memory),
        (64_000_000, Limit::Memory),
        (64_000_001, Limit::Pixels),
    ] {
        assert_eq!(budget(1, pixels), Err(reason));
    }
    assert_eq!(inspect(1, 8000, 8000), Err(Limit::Memory));
    assert_eq!(inspect(1, 8001, 8000), Err(Limit::Pixels));
    // 28 Mi pixels * 8 + 18 MiB reserve + 14 MiB encoded = 256 MiB.
    for (len, accepted) in [
        (14 * MIB - 1, true),
        (14 * MIB, true),
        (14 * MIB + 1, false),
    ] {
        assert_eq!(inspect(len, 7168, 4096).is_ok(), accepted);
    }
    assert_eq!(inspect(u64::MAX, u64::MAX, u64::MAX), Err(Limit::Bytes));
}
#[test]
fn centre_crop_retains_original_pixels() {
    let full = bitmap(false).unwrap();
    let cropped = bitmap(true).unwrap();
    assert_eq!(full.len(), 54 + 96 * 64 * 4);
    assert_eq!(cropped.len(), 54 + 48 * 48 * 4);
    assert_eq!(
        &cropped[54..54 + 48 * 4],
        &full[54 + (8 * 96 + 24) * 4..54 + (8 * 96 + 72) * 4]
    );
    assert_eq!(bitmap(false).unwrap(), full);
}
