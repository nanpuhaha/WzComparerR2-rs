//! 픽셀 버퍼와 페인터 트레이트.
//!
//! 원본은 GDI+ `Bitmap`에 직접 그린다. 이식에서는 얇은 [`Painter`] 트레이트를 두고
//! CPU 구현([`RasterImage`])과 GPU 구현(wgpu, MAP-03)이 같은 호출을 받는다.

use wcr_core::Color;

/// 정수 좌표 사각형.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Rect {
    /// 좌상단 x.
    pub x: i32,
    /// 좌상단 y.
    pub y: i32,
    /// 폭.
    pub width: u32,
    /// 높이.
    pub height: u32,
}

impl Rect {
    /// 사각형을 만든다.
    #[must_use]
    pub const fn new(x: i32, y: i32, width: u32, height: u32) -> Self {
        Self {
            x,
            y,
            width,
            height,
        }
    }
}

/// RGBA8 픽셀 버퍼(비압축).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RasterImage {
    width: u32,
    height: u32,
    pixels: Vec<u8>,
}

impl RasterImage {
    /// 이미지 한 장의 픽셀 수 상한(약 64 MiB — [`Rgba8Image::MAX_PIXELS`](crate::tooltip::Rgba8Image::MAX_PIXELS)와 같다).
    pub const MAX_PIXELS: usize = 16 * 1024 * 1024;

    /// 투명(0,0,0,0) 버퍼를 만든다.
    ///
    /// 크기가 오버플로하거나 [`Self::MAX_PIXELS`]를 넘으면 0×0 빈 버퍼를 돌려준다.
    #[must_use]
    pub fn new(width: u32, height: u32) -> Self {
        let len = (width as usize)
            .checked_mul(height as usize)
            .and_then(|pixels| pixels.checked_mul(4))
            .filter(|len| *len <= Self::MAX_PIXELS * 4)
            .unwrap_or(0);
        if len == 0 {
            return Self {
                width: 0,
                height: 0,
                pixels: Vec::new(),
            };
        }
        Self {
            width,
            height,
            pixels: vec![0; len],
        }
    }

    /// 폭.
    #[must_use]
    pub const fn width(&self) -> u32 {
        self.width
    }

    /// 높이.
    #[must_use]
    pub const fn height(&self) -> u32 {
        self.height
    }

    /// RGBA8 버퍼로 만든다(길이가 `width * height * 4`가 아니면 `None`).
    ///
    /// WZ 캔버스를 디코드한 픽셀을 그대로 받기 위한 입구다(MAP-02/03).
    #[must_use]
    pub fn from_rgba8(width: u32, height: u32, pixels: Vec<u8>) -> Option<Self> {
        let expected = (width as usize)
            .checked_mul(height as usize)?
            .checked_mul(4)?;
        if pixels.len() != expected {
            return None;
        }
        Some(Self {
            width,
            height,
            pixels,
        })
    }

    /// 픽셀 데이터(RGBA8).
    #[must_use]
    pub fn pixels(&self) -> &[u8] {
        &self.pixels
    }

    /// 소유권을 넘겨 픽셀 버퍼를 꺼낸다(불필요한 복사 방지).
    #[must_use]
    pub fn into_pixels(self) -> Vec<u8> {
        self.pixels
    }

    /// 픽셀 수가 0인가.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.pixels.is_empty()
    }

    /// 전체를 한 색으로 채운다.
    pub fn fill(&mut self, color: Color) {
        for chunk in self.pixels.as_chunks_mut::<4>().0 {
            *chunk = [color.r, color.g, color.b, color.a];
        }
    }

    /// 픽셀 하나를 읽는다. 범위를 벗어나면 `None`.
    #[must_use]
    pub fn pixel(&self, x: i32, y: i32) -> Option<[u8; 4]> {
        let index = self.index(x, y)?;
        Some([
            self.pixels[index],
            self.pixels[index + 1],
            self.pixels[index + 2],
            self.pixels[index + 3],
        ])
    }

    /// 픽셀 하나를 쓴다. 범위를 벗어나면 `false`.
    pub fn set_pixel(&mut self, x: i32, y: i32, color: Color) -> bool {
        let Some(index) = self.index(x, y) else {
            return false;
        };
        self.pixels[index] = color.r;
        self.pixels[index + 1] = color.g;
        self.pixels[index + 2] = color.b;
        self.pixels[index + 3] = color.a;
        true
    }

    fn index(&self, x: i32, y: i32) -> Option<usize> {
        if x < 0 || y < 0 || x as u32 >= self.width || y as u32 >= self.height {
            return None;
        }
        Some((y as usize * self.width as usize + x as usize) * 4)
    }

    /// 다른 그림을 `(left, top)`에 그대로 복사한다(알파 합성 없음 — 캡처 블록 이어 붙이기).
    ///
    /// 대상 밖으로 나가는 부분은 잘라낸다. 복사한 픽셀 수를 돌려준다.
    pub fn copy_from(&mut self, source: &Self, left: i32, top: i32) -> usize {
        if self.is_empty() || source.is_empty() {
            return 0;
        }
        let dst_x0 = i64::from(left).max(0);
        let dst_y0 = i64::from(top).max(0);
        let dst_x1 = (i64::from(left) + i64::from(source.width)).min(i64::from(self.width));
        let dst_y1 = (i64::from(top) + i64::from(source.height)).min(i64::from(self.height));
        if dst_x0 >= dst_x1 || dst_y0 >= dst_y1 {
            return 0;
        }
        let copy_cols = (dst_x1 - dst_x0) as usize;
        let src_x0 = (dst_x0 - i64::from(left)) as usize;
        let mut copied = 0_usize;
        for dst_y in dst_y0..dst_y1 {
            let src_y = (dst_y - i64::from(top)) as usize;
            let src_start = (src_y * source.width as usize + src_x0) * 4;
            let dst_start = (dst_y as usize * self.width as usize + dst_x0 as usize) * 4;
            let bytes = copy_cols * 4;
            self.pixels[dst_start..dst_start + bytes]
                .copy_from_slice(&source.pixels[src_start..src_start + bytes]);
            copied += copy_cols;
        }
        copied
    }
}

/// 그리기 인터페이스.
pub trait Painter {
    /// 사각형을 채운다(클리핑 포함).
    fn fill_rect(&mut self, rect: Rect, color: Color);

    /// 이미지를 (x, y)에 알파 합성으로 그린다.
    fn draw_image(&mut self, x: i32, y: i32, image: &RasterImage);

    /// 글자를 그린다(글리프 래스터화는 백엔드 몫 — CPU 구현은 자리표시).
    fn draw_text(&mut self, x: i32, y: i32, text: &str, size: f32, color: Color);
}

impl Painter for RasterImage {
    fn fill_rect(&mut self, rect: Rect, color: Color) {
        if self.is_empty() {
            return;
        }
        let x0 = i64::from(rect.x).max(0);
        let y0 = i64::from(rect.y).max(0);
        let x1 = (i64::from(rect.x) + i64::from(rect.width)).min(i64::from(self.width));
        let y1 = (i64::from(rect.y) + i64::from(rect.height)).min(i64::from(self.height));
        if x0 >= x1 || y0 >= y1 {
            return;
        }
        let rgba = [color.r, color.g, color.b, color.a];
        for py in y0..y1 {
            let start = (py as usize * self.width as usize + x0 as usize) * 4;
            let end = (py as usize * self.width as usize + x1 as usize) * 4;
            for chunk in self.pixels[start..end].as_chunks_mut::<4>().0 {
                *chunk = rgba;
            }
        }
    }

    fn draw_image(&mut self, x: i32, y: i32, image: &RasterImage) {
        if self.is_empty() || image.is_empty() {
            return;
        }
        let dst_x0 = i64::from(x).max(0);
        let dst_y0 = i64::from(y).max(0);
        let dst_x1 = (i64::from(x) + i64::from(image.width)).min(i64::from(self.width));
        let dst_y1 = (i64::from(y) + i64::from(image.height)).min(i64::from(self.height));
        if dst_x0 >= dst_x1 || dst_y0 >= dst_y1 {
            return;
        }
        for dst_y in dst_y0..dst_y1 {
            let src_y = (dst_y - i64::from(y)) as usize;
            for dst_x in dst_x0..dst_x1 {
                let src_x = (dst_x - i64::from(x)) as usize;
                let src_index = (src_y * image.width as usize + src_x) * 4;
                let src = [
                    image.pixels[src_index],
                    image.pixels[src_index + 1],
                    image.pixels[src_index + 2],
                    image.pixels[src_index + 3],
                ];
                let sa = u32::from(src[3]);
                if sa == 0 {
                    continue;
                }
                let dst_index = (dst_y as usize * self.width as usize + dst_x as usize) * 4;
                let dst = [
                    self.pixels[dst_index],
                    self.pixels[dst_index + 1],
                    self.pixels[dst_index + 2],
                    self.pixels[dst_index + 3],
                ];
                let da = u32::from(dst[3]);
                let inv = 255 - sa;
                let out_a = (sa + da * inv / 255).min(255);
                if out_a == 0 {
                    self.pixels[dst_index..dst_index + 4].copy_from_slice(&[0, 0, 0, 0]);
                    continue;
                }
                let mix = |src_c: u8, dst_c: u8| -> u8 {
                    let numerator = u32::from(src_c) * sa + u32::from(dst_c) * da * inv / 255;
                    ((numerator + out_a / 2) / out_a).min(255) as u8
                };
                self.pixels[dst_index] = mix(src[0], dst[0]);
                self.pixels[dst_index + 1] = mix(src[1], dst[1]);
                self.pixels[dst_index + 2] = mix(src[2], dst[2]);
                self.pixels[dst_index + 3] = out_a as u8;
            }
        }
    }

    fn draw_text(&mut self, _x: i32, _y: i32, _text: &str, _size: f32, _color: Color) {
        // CHR-10: swash 글리프 캐시 + 폭 측정으로 교체한다.
    }
}

#[cfg(test)]
mod tests {
    use wcr_core::Color;

    use super::{Painter, RasterImage, Rect};

    #[test]
    fn fill_and_read_pixels() {
        let mut image = RasterImage::new(4, 4);
        assert_eq!(image.pixel(0, 0), Some([0, 0, 0, 0]));

        image.fill(Color::rgb(10, 20, 30));
        assert_eq!(image.pixel(3, 3), Some([10, 20, 30, 255]));
        assert_eq!(image.pixel(4, 0), None);
        assert_eq!(image.pixel(-1, 0), None);
        assert_eq!(image.pixels().len(), 64);
    }

    #[test]
    fn fill_rect_clips_outside() {
        let mut image = RasterImage::new(4, 4);
        image.fill_rect(Rect::new(-2, -2, 4, 4), Color::WHITE);
        assert_eq!(image.pixel(0, 0), Some([255, 255, 255, 255]));
        assert_eq!(image.pixel(2, 2), Some([0, 0, 0, 0]));
    }

    #[test]
    fn draw_image_blends_alpha() {
        let mut dst = RasterImage::new(2, 2);
        dst.fill(Color::rgb(0, 0, 0));

        let mut src = RasterImage::new(1, 1);
        src.set_pixel(0, 0, Color::rgb(255, 255, 255));

        dst.draw_image(1, 1, &src);
        assert_eq!(dst.pixel(1, 1), Some([255, 255, 255, 255]));
        assert_eq!(dst.pixel(0, 0), Some([0, 0, 0, 255]));
    }

    #[test]
    fn set_pixel_out_of_bounds_returns_false() {
        let mut image = RasterImage::new(1, 1);
        assert!(!image.set_pixel(5, 5, Color::WHITE));
        assert!(image.set_pixel(0, 0, Color::WHITE));
    }

    #[test]
    fn oversized_raster_image_returns_empty_without_oom() {
        let huge = RasterImage::new(100_000, 100_000);
        assert_eq!((huge.width(), huge.height()), (0, 0));
        assert!(huge.is_empty());
    }

    #[test]
    fn fill_rect_clips_huge_and_wrapping_coordinates() {
        let mut image = RasterImage::new(4, 4);
        // dx > i32::MAX 래핑이 (0, 0)을 오염시키거나 수십억 회 루프를 돌지 않아야 한다.
        image.fill_rect(Rect::new(i32::MAX, 0, u32::MAX, 1), Color::WHITE);
        assert_eq!(image.pixel(0, 0), Some([0, 0, 0, 0]));

        image.fill_rect(Rect::new(-1_000_000_000, 1, 2_000_000_000, 1), Color::WHITE);
        assert_eq!(image.pixel(0, 1), Some([255, 255, 255, 255]));
        assert_eq!(image.pixel(3, 1), Some([255, 255, 255, 255]));
        assert_eq!(image.pixel(0, 0), Some([0, 0, 0, 0]));
    }

    #[test]
    fn draw_image_uses_straight_alpha_porter_duff() {
        let mut dst = RasterImage::new(1, 1);
        let mut src = RasterImage::new(1, 1);
        src.set_pixel(
            0,
            0,
            Color {
                r: 200,
                g: 100,
                b: 50,
                a: 128,
            },
        );
        dst.draw_image(0, 0, &src);
        // 투명 바탕 위에 그리면 직관적 straight alpha가 유지되어야 한다(알파 255 고정 금지).
        assert_eq!(dst.pixel(0, 0), Some([200, 100, 50, 128]));
    }
}
