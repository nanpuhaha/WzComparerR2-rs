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
    /// 투명(0,0,0,0) 버퍼를 만든다.
    ///
    /// 크기는 `width * height * 4`이며, 오버플로 시 `usize::MAX`를 넘기지 않도록
    /// 곱셈을 `saturating_mul`로 계산한다.
    #[must_use]
    pub fn new(width: u32, height: u32) -> Self {
        let len = (width as usize)
            .saturating_mul(height as usize)
            .saturating_mul(4);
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
        let mut copied = 0;
        for y in 0..source.height {
            let target_y = top.saturating_add(y as i32);
            if target_y < 0 || target_y as u32 >= self.height {
                continue;
            }
            for x in 0..source.width {
                let target_x = left.saturating_add(x as i32);
                if target_x < 0 || target_x as u32 >= self.width {
                    continue;
                }
                let Some(source_index) = source.index(x as i32, y as i32) else {
                    continue;
                };
                let Some(target_index) = self.index(target_x, target_y) else {
                    continue;
                };
                self.pixels[target_index..target_index + 4]
                    .copy_from_slice(&source.pixels[source_index..source_index + 4]);
                copied += 1;
            }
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
        for dy in 0..rect.height {
            for dx in 0..rect.width {
                let x = rect.x.saturating_add(dx as i32);
                let y = rect.y.saturating_add(dy as i32);
                self.set_pixel(x, y, color);
            }
        }
    }

    fn draw_image(&mut self, x: i32, y: i32, image: &RasterImage) {
        for src_y in 0..image.height {
            for src_x in 0..image.width {
                let dst_x = x.saturating_add(src_x as i32);
                let dst_y = y.saturating_add(src_y as i32);
                let Some(src) = image.pixel(src_x as i32, src_y as i32) else {
                    continue;
                };
                // 알파 0은 건너뛰고, 그 외에는 소스 알파로 단순 합성한다(프리멀티플라이 아님).
                if src[3] == 0 {
                    continue;
                }
                let alpha = u16::from(src[3]);
                let inv = 255 - alpha;
                let blend = |src_c: u8, dst_c: u8| -> u8 {
                    ((u16::from(src_c) * alpha + u16::from(dst_c) * inv) / 255) as u8
                };
                let dst = self.pixel(dst_x, dst_y).unwrap_or([0, 0, 0, 0]);
                let out = Color {
                    r: blend(src[0], dst[0]),
                    g: blend(src[1], dst[1]),
                    b: blend(src[2], dst[2]),
                    a: 255,
                };
                self.set_pixel(dst_x, dst_y, out);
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
}
