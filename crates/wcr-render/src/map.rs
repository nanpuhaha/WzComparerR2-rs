//! 맵 합성기 (MAP-01/MAP-03/MAP-04) — 원본 `FrmMapRender2.SceneRendering.cs`의 CPU 대응.
//!
//! WZ에서 읽은 [`MapData`]와 스프라이트 해석기([`SpriteSource`])를 받아 **RGBA8 한 장**으로
//! 그린다. 결정적이라 같은 입력이면 같은 픽셀이 나오고, GPU 없이 테스트할 수 있다. 앱은 이
//! 결과를 텍스처로 올려 보여 주고 같은 버퍼를 PNG로 저장한다.
//!
//! # 그리기 순서 (원본 `MapScene` 컨테이너 순회와 같다)
//!
//! ```text
//! 1. 뒤쪽 배경   back (front == false), Index 순     ← 타일/시차 이동 포함
//! 2. 층 0..7     obj (z, Index 순) → tile (frame z, Index 순)
//! 3. 앞쪽 배경   back (front == true), Index 순
//! 4. 디버그      발판 선 · 포탈 표식 · 지도 경계(옵션)
//! ```
//!
//! 원본은 층마다 `Obj` 컨테이너를 `Tile`보다 먼저 그린다(같은 결과를 낸다). 여기서도 그 순서를
//! 지킨다. 배경의 시차 이동은 원본 `GetMeshBack`의 식을 그대로 옮겼다:
//! 스크롤 모드가 아니면 `위치 += 카메라중심 * (100 + rx) / 100`(rx=0이면 화면 고정, -100이면
//! 월드 고정), 스크롤 모드면 `rx * 기준거리 * 시간 / 20000`을 타일 간격으로 나눈 나머지만큼 민다.
//!
//! # 아직 없는 것(Slice 2+)
//!
//! 프레임 애니메이션(지금은 `time_ms`로 프레임을 고르는 일은 해석기 몫이고, 앱은 0프레임을 준다),
//! 가산 혼합(`blend`), 스파인, 몹/NPC, 물·조명 셰이더, 파티클, 미니맵 오버레이.

use std::sync::Arc;

use wcr_core::Color;
use wcr_core::map::{Back, MapData, MapRect, Obj, Tile, TileMode};

use crate::painter::RasterImage;

/// 해석된 스프라이트 한 장.
#[derive(Debug, Clone)]
pub struct SpriteFrame {
    /// 픽셀(여러 배치가 공유할 수 있게 `Arc`).
    pub image: Arc<RasterImage>,
    /// 기준점(원본 프레임의 `origin`) — 이 점이 배치 좌표에 온다.
    pub origin: (i32, i32),
    /// 원본 프레임의 `z`(타일 그리기 순서).
    pub z: i32,
}

impl SpriteFrame {
    /// 그림을 만든다.
    #[must_use]
    pub fn new(image: Arc<RasterImage>, origin: (i32, i32)) -> Self {
        Self {
            image,
            origin,
            z: 0,
        }
    }
}

/// 스프라이트 키 → 그림. 앱이 WZ에서 읽어 캐시한다(테스트는 단색 그림을 준다).
pub trait SpriteSource {
    /// `key`의 `time_ms` 시점 프레임. 없으면 `None`(그 항목은 건너뛰고 통계에 남는다).
    fn frame(&mut self, key: &str, time_ms: u32) -> Option<SpriteFrame>;
}

/// 카메라(원본 `Camera`의 이동·확대 부분).
#[derive(Debug, Clone, PartialEq)]
pub struct MapCamera {
    center: (f32, f32),
    zoom: f32,
    width: u32,
    height: u32,
    world: MapRect,
    clamp: bool,
}

/// 확대 허용 범위(원본은 1.1^zoomLevel, 여기서는 연속 값).
///
/// 하한이 0.1이면 5830px 폭의 실제 맵(헤네시스)이 583px보다 좁은 패널에서 `fit_all`로도
/// 다 들어오지 않는다(400px 패널은 0.069배가 필요하다). 그래서 0.02까지 허용한다.
pub const MIN_ZOOM: f32 = 0.02;
/// 확대 허용 범위.
pub const MAX_ZOOM: f32 = 4.0;

impl MapCamera {
    /// 월드를 화면에 맞춘다(중심 = 월드 중심, 배율 1). 월드가 비었으면 (0,0) 중심.
    #[must_use]
    pub fn fit(world: MapRect, width: u32, height: u32) -> Self {
        let center = if world.is_empty() {
            (0.0, 0.0)
        } else {
            world.center()
        };
        Self {
            center,
            zoom: 1.0,
            width,
            height,
            world,
            clamp: true,
        }
    }

    /// 지도 전체가 화면에 들어오게 맞춘다(경계가 비었으면 [`MapCamera::fit`]과 같다).
    ///
    /// 원본은 배율을 사용자가 고르지만, 미리보기는 처음에 지도 전체가 보이는 편이 낫다.
    /// 너무 작은 지도를 늘리지는 않는다(최대 1배).
    #[must_use]
    pub fn fit_all(world: MapRect, width: u32, height: u32) -> Self {
        let mut camera = Self::fit(world, width, height);
        if !world.is_empty() {
            let zoom_x = width.max(1) as f32 / world.width() as f32;
            let zoom_y = height.max(1) as f32 / world.height() as f32;
            camera.zoom = zoom_x.min(zoom_y).clamp(MIN_ZOOM, 1.0);
        }
        camera
    }

    /// 값을 직접 지정한다(배율은 범위로 자른다).
    #[must_use]
    pub fn new(center: (f32, f32), zoom: f32, width: u32, height: u32, world: MapRect) -> Self {
        Self {
            center,
            zoom: zoom.clamp(MIN_ZOOM, MAX_ZOOM),
            width,
            height,
            world,
            clamp: true,
        }
    }

    /// 화면 폭.
    #[must_use]
    pub const fn width(&self) -> u32 {
        self.width
    }

    /// 화면 높이.
    #[must_use]
    pub const fn height(&self) -> u32 {
        self.height
    }

    /// 배율.
    #[must_use]
    pub const fn zoom(&self) -> f32 {
        self.zoom
    }

    /// 월드 중심.
    #[must_use]
    pub const fn center(&self) -> (f32, f32) {
        self.center
    }

    /// 지도 경계.
    #[must_use]
    pub const fn world(&self) -> MapRect {
        self.world
    }

    /// 경계 밖으로 나가지 않게 할 것인가.
    pub fn set_clamp(&mut self, clamp: bool) {
        self.clamp = clamp;
    }

    /// 화면 크기 변경(가능하면 월드 안으로 다시 붙인다).
    pub fn set_viewport(&mut self, width: u32, height: u32) {
        self.width = width.max(1);
        self.height = height.max(1);
        self.clamp_to_world();
    }

    /// 월드 중심을 옮긴다(경계가 켜져 있으면 붙인다).
    pub fn set_center(&mut self, x: f32, y: f32) {
        self.center = (x, y);
        self.clamp_to_world();
    }

    /// 화면 픽셀만큼 끌어 옮긴다(오른쪽으로 끌면 지도가 오른쪽으로 간다 → 중심은 왼쪽으로).
    pub fn pan_screen(&mut self, dx: f32, dy: f32) {
        self.center.0 -= dx / self.zoom;
        self.center.1 -= dy / self.zoom;
        self.clamp_to_world();
    }

    /// 배율을 지정한다(커서 아래 월드 점은 유지하지 않는다).
    pub fn set_zoom(&mut self, zoom: f32) {
        self.zoom = zoom.clamp(MIN_ZOOM, MAX_ZOOM);
        self.clamp_to_world();
    }

    /// 화면의 한 점을 고정한 채 배율을 바꾼다(휠 확대).
    pub fn zoom_at(&mut self, screen: (f32, f32), factor: f32) {
        let before = self.screen_to_world(screen.0, screen.1);
        self.zoom = (self.zoom * factor).clamp(MIN_ZOOM, MAX_ZOOM);
        let after = self.screen_to_world(screen.0, screen.1);
        self.center.0 += before.0 - after.0;
        self.center.1 += before.1 - after.1;
        self.clamp_to_world();
    }

    /// 화면 좌표 → 월드.
    #[must_use]
    pub fn screen_to_world(&self, x: f32, y: f32) -> (f32, f32) {
        (
            self.center.0 + (x - self.width as f32 / 2.0) / self.zoom,
            self.center.1 + (y - self.height as f32 / 2.0) / self.zoom,
        )
    }

    /// 월드 좌표 → 화면(소수).
    #[must_use]
    pub fn world_to_screen(&self, x: f32, y: f32) -> (f32, f32) {
        (
            (x - self.center.0) * self.zoom + self.width as f32 / 2.0,
            (y - self.center.1) * self.zoom + self.height as f32 / 2.0,
        )
    }

    /// 지금 보이는 월드 사각형.
    #[must_use]
    pub fn visible_world(&self) -> MapRect {
        let (left, top) = self.screen_to_world(0.0, 0.0);
        let (right, bottom) = self.screen_to_world(self.width as f32, self.height as f32);
        MapRect::new(
            left.floor() as i32,
            top.floor() as i32,
            right.ceil() as i32,
            bottom.ceil() as i32,
        )
    }

    /// 월드 밖으로 나가지 않게 중심을 붙인다(월드가 화면보다 작으면 가운데).
    pub fn clamp_to_world(&mut self) {
        if !self.clamp || self.world.is_empty() {
            return;
        }
        let half_w = self.width as f32 / 2.0 / self.zoom;
        let half_h = self.height as f32 / 2.0 / self.zoom;
        let (world_w, world_h) = (self.world.width() as f32, self.world.height() as f32);
        self.center.0 = if world_w <= half_w * 2.0 {
            (self.world.left as f32 + self.world.right as f32) / 2.0
        } else {
            self.center.0.clamp(
                self.world.left as f32 + half_w,
                self.world.right as f32 - half_w,
            )
        };
        self.center.1 = if world_h <= half_h * 2.0 {
            (self.world.top as f32 + self.world.bottom as f32) / 2.0
        } else {
            self.center.1.clamp(
                self.world.top as f32 + half_h,
                self.world.bottom as f32 - half_h,
            )
        };
    }
}

/// 무엇을 그릴지.
#[derive(Debug, Clone, PartialEq)]
pub struct MapViewOptions {
    /// 뒤쪽 배경.
    pub show_back: bool,
    /// 앞쪽 배경.
    pub show_front: bool,
    /// 오브젝트.
    pub show_objects: bool,
    /// 타일.
    pub show_tiles: bool,
    /// 포탈 표식(디버그).
    pub show_portals: bool,
    /// 발판 선(디버그).
    pub show_footholds: bool,
    /// 지도 경계 사각형(디버그).
    pub show_bounds: bool,
    /// 배경색(기본 투명 — 앱이 어두운 배경 위에 얹는다).
    pub background: Color,
    /// 화면 모드(원본 `Camera.DisplayMode`, `screenMode` 판정에 쓴다).
    pub display_mode: i32,
    /// 애니메이션 시각(ms).
    pub time_ms: u32,
}

impl Default for MapViewOptions {
    fn default() -> Self {
        Self {
            show_back: true,
            show_front: true,
            show_objects: true,
            show_tiles: true,
            show_portals: false,
            show_footholds: false,
            show_bounds: false,
            background: Color {
                r: 0,
                g: 0,
                b: 0,
                a: 0,
            },
            display_mode: 0,
            time_ms: 0,
        }
    }
}

/// 그린 결과의 통계(탭 표시·골든).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct MapViewStats {
    /// 뒤쪽 배경 수.
    pub backs: usize,
    /// 앞쪽 배경 수.
    pub fronts: usize,
    /// 오브젝트 수.
    pub objects: usize,
    /// 타일 수.
    pub tiles: usize,
    /// 포탈 표식 수.
    pub portals: usize,
    /// 발판 선 수.
    pub footholds: usize,
    /// 화면 밖이라 건너뛴 항목 수.
    pub culled: usize,
    /// 스프라이트를 찾지 못한 항목 수.
    pub missing: usize,
    /// 찾지 못한 키(최대 8개, 진단용).
    pub missing_keys: Vec<String>,
    /// 몹·NPC 수(그리지 않는다 — Slice 2).
    pub life: usize,
}

/// 맵을 그린다.
///
/// 반환값의 이미지는 `camera.width × camera.height` RGBA8이다.
pub fn render_map(
    data: &MapData,
    camera: &MapCamera,
    sprites: &mut dyn SpriteSource,
    options: &MapViewOptions,
) -> (RasterImage, MapViewStats) {
    let mut frame = RasterImage::new(camera.width(), camera.height());
    if options.background.a > 0 {
        frame.fill(options.background);
    }
    let mut stats = MapViewStats {
        life: data.life.len(),
        ..MapViewStats::default()
    };
    let mut painter = FramePainter {
        camera,
        frame: &mut frame,
        stats: &mut stats,
    };
    painter.draw(data, sprites, options);
    (frame, stats)
}

/// 그리기 도중 상태(빌림을 한 곳에 모은다).
struct FramePainter<'a> {
    camera: &'a MapCamera,
    frame: &'a mut RasterImage,
    stats: &'a mut MapViewStats,
}

impl FramePainter<'_> {
    fn draw(&mut self, data: &MapData, sprites: &mut dyn SpriteSource, options: &MapViewOptions) {
        if options.show_back {
            for back in ordered_backs(data, false) {
                if self.draw_back(back, sprites, options) {
                    self.stats.backs += 1;
                }
            }
        }
        for layer in &data.layers {
            if options.show_objects {
                let mut objects: Vec<&Obj> = layer
                    .objects
                    .iter()
                    .filter(|obj| !obj.hide && !obj.light)
                    .collect();
                objects.sort_by_key(|obj| (obj.z, obj.index));
                for obj in objects {
                    if self.draw_object(obj, sprites, options) {
                        self.stats.objects += 1;
                    }
                }
            }
            if options.show_tiles {
                let mut tiles: Vec<&Tile> = layer.tiles.iter().collect();
                tiles.sort_by_key(|tile| {
                    (tile_z(layer, tile, sprites, options.time_ms), tile.index)
                });
                for tile in tiles {
                    if self.draw_tile(layer, tile, sprites, options) {
                        self.stats.tiles += 1;
                    }
                }
            }
        }
        if options.show_front {
            for back in ordered_backs(data, true) {
                if self.draw_back(back, sprites, options) {
                    self.stats.fronts += 1;
                }
            }
        }
        if options.show_footholds {
            for group in &data.footholds {
                for foothold in &group.footholds {
                    let (x1, y1) = self
                        .camera
                        .world_to_screen(foothold.x1 as f32, foothold.y1 as f32);
                    let (x2, y2) = self
                        .camera
                        .world_to_screen(foothold.x2 as f32, foothold.y2 as f32);
                    self.frame.draw_line(
                        x1.round() as i32,
                        y1.round() as i32,
                        x2.round() as i32,
                        y2.round() as i32,
                        Color {
                            r: 80,
                            g: 220,
                            b: 120,
                            a: 220,
                        },
                    );
                    self.stats.footholds += 1;
                }
            }
        }
        if options.show_portals {
            for portal in &data.portals {
                let (x, y) = self
                    .camera
                    .world_to_screen(portal.x as f32, portal.y as f32);
                let color = match portal.kind {
                    wcr_core::map::PortalKind::StartPoint => Color {
                        r: 255,
                        g: 160,
                        b: 40,
                        a: 240,
                    },
                    _ => Color {
                        r: 220,
                        g: 80,
                        b: 240,
                        a: 240,
                    },
                };
                let center = (x.round() as i32, y.round() as i32);
                self.frame
                    .draw_line(center.0, center.1 - 12, center.0, center.1 + 4, color);
                self.frame.draw_circle(center.0, center.1 - 16, 4, color);
                self.stats.portals += 1;
            }
        }
        if options.show_bounds {
            let world = self.camera.world();
            let (x1, y1) = self
                .camera
                .world_to_screen(world.left as f32, world.top as f32);
            let (x2, y2) = self
                .camera
                .world_to_screen(world.right as f32, world.bottom as f32);
            self.frame.draw_rect(
                x1.round() as i32,
                y1.round() as i32,
                x2.round() as i32,
                y2.round() as i32,
                Color {
                    r: 120,
                    g: 160,
                    b: 255,
                    a: 200,
                },
            );
        }
    }

    /// 배경 하나. 그렸으면 `true`.
    fn draw_back(
        &mut self,
        back: &Back,
        sprites: &mut dyn SpriteSource,
        options: &MapViewOptions,
    ) -> bool {
        if !visible_in_screen_mode(back, options) {
            self.stats.culled += 1;
            return false;
        }
        let Some(key) = back.sprite_key() else {
            self.stats.missing += 1;
            return false;
        };
        let Some(sprite) = self.fetch(&key, sprites, options.time_ms) else {
            return false;
        };
        let (image_width, image_height) = (sprite.image.width(), sprite.image.height());
        let (mut world_x, mut world_y) = (back.x as f32, back.y as f32);
        let step_x = back
            .tile_step_x(image_width)
            .map(|step| step as f32)
            .unwrap_or(image_width as f32);
        let step_y = back
            .tile_step_y(image_height)
            .map(|step| step as f32)
            .unwrap_or(image_height as f32);

        if back.flow_x.is_some() || back.flow_y.is_some() {
            if let Some(rate) = back.flow_x
                && rate != 0
            {
                world_x += back_scroll_offset(back, rate, back.wx, step_x, options.time_ms);
            }
            if let Some(rate) = back.flow_y
                && rate != 0
            {
                world_y += back_scroll_offset(back, rate, back.wy, step_y, options.time_ms);
            }
        } else {
            if back.tile_mode.scroll_horizontal() {
                world_x += back_scroll_offset(back, back.rx, back.wx, step_x, options.time_ms);
            } else {
                world_x += self.camera.center().0 * (100 + back.rx) as f32 / 100.0;
            }
            if back.tile_mode.scroll_vertical() {
                world_y += back_scroll_offset(back, back.ry, back.wy, step_y, options.time_ms);
            } else {
                world_y += self.camera.center().1 * (100 + back.ry) as f32 / 100.0;
            }
        }
        let (screen_x, screen_y) = self
            .camera
            .world_to_screen(world_x.floor(), world_y.floor());

        // 기준점은 뒤집힘도 반영한다(원본 `MeshBatcher.DrawItem`의 `FlipX` 기준점 =
        // `(Width - Origin.X, Origin.Y)`). 배경도 `flip`이면 같은 규칙이다.
        let (left, top) = self.sprite_topleft(screen_x, screen_y, &sprite, back.flip);

        // 타일 범위: 화면 사각형을 덮는 인덱스.
        let repeat_x = back.tile_mode.horizontal() && step_x > 0.0;
        let repeat_y = back.tile_mode.vertical() && step_y > 0.0;
        if !repeat_x && !repeat_y && !self.sprite_visible(left, top, &sprite) {
            self.stats.culled += 1;
            return false;
        }
        let (start_x, end_x) = if repeat_x {
            tile_indices(
                left,
                step_x * self.camera.zoom(),
                self.camera.width() as f32,
            )
        } else {
            (0, 1)
        };
        let (start_y, end_y) = if repeat_y {
            tile_indices(
                top,
                step_y * self.camera.zoom(),
                self.camera.height() as f32,
            )
        } else {
            (0, 1)
        };
        let mut drawn = false;
        for ty in start_y..end_y {
            for tx in start_x..end_x {
                let x = left + tx as f32 * step_x * self.camera.zoom();
                let y = top + ty as f32 * step_y * self.camera.zoom();
                if !self.sprite_visible(x, y, &sprite) {
                    continue;
                }
                self.blit(&sprite, x, y, back.flip, back.alpha);
                drawn = true;
            }
        }
        if !drawn {
            self.stats.culled += 1;
        }
        drawn
    }

    /// 오브젝트 하나.
    fn draw_object(
        &mut self,
        obj: &Obj,
        sprites: &mut dyn SpriteSource,
        options: &MapViewOptions,
    ) -> bool {
        let Some(key) = obj.sprite_key() else {
            self.stats.missing += 1;
            return false;
        };
        let Some(sprite) = self.fetch(&key, sprites, options.time_ms) else {
            return false;
        };
        let (x, y) = self.camera.world_to_screen(obj.x as f32, obj.y as f32);
        let (left, top) = self.sprite_topleft(x, y, &sprite, obj.flip);
        if !self.sprite_visible(left, top, &sprite) {
            self.stats.culled += 1;
            return false;
        }
        self.blit(&sprite, left, top, obj.flip, 255);
        true
    }

    /// 타일 하나.
    fn draw_tile(
        &mut self,
        layer: &wcr_core::map::Layer,
        tile: &Tile,
        sprites: &mut dyn SpriteSource,
        options: &MapViewOptions,
    ) -> bool {
        let Some(key) = layer.tile_sprite_key(tile) else {
            self.stats.missing += 1;
            return false;
        };
        let Some(sprite) = self.fetch(&key, sprites, options.time_ms) else {
            return false;
        };
        let (x, y) = self.camera.world_to_screen(tile.x as f32, tile.y as f32);
        let (left, top) = self.sprite_topleft(x, y, &sprite, false);
        if !self.sprite_visible(left, top, &sprite) {
            self.stats.culled += 1;
            return false;
        }
        self.blit(&sprite, left, top, false, 255);
        true
    }

    /// 해석기에 물어보고, 없으면 통계에 남긴다.
    fn fetch(
        &mut self,
        key: &str,
        sprites: &mut dyn SpriteSource,
        time_ms: u32,
    ) -> Option<SpriteFrame> {
        match sprites.frame(key, time_ms) {
            Some(sprite) => Some(sprite),
            None => {
                self.stats.missing += 1;
                if self.stats.missing_keys.len() < 8
                    && !self.stats.missing_keys.iter().any(|seen| seen == key)
                {
                    self.stats.missing_keys.push(key.to_owned());
                }
                None
            }
        }
    }

    /// 그림의 화면 좌상단. 뒤집혀 있으면 기준점이 `(w - origin.x, origin.y)`가 된다
    /// (원본 `MeasureDrawingRect` + `SpriteEffects.FlipHorizontally`와 같다).
    fn sprite_topleft(&self, x: f32, y: f32, sprite: &SpriteFrame, flip: bool) -> (f32, f32) {
        let zoom = self.camera.zoom();
        let origin_x = if flip {
            sprite.image.width() as f32 - sprite.origin.0 as f32
        } else {
            sprite.origin.0 as f32
        };
        (x - origin_x * zoom, y - sprite.origin.1 as f32 * zoom)
    }

    fn sprite_visible(&self, left: f32, top: f32, sprite: &SpriteFrame) -> bool {
        let width = sprite.image.width() as f32 * self.camera.zoom();
        let height = sprite.image.height() as f32 * self.camera.zoom();
        left + width > 0.0
            && top + height > 0.0
            && left < self.camera.width() as f32
            && top < self.camera.height() as f32
    }

    /// 스프라이트를 확대·축소해 알파 합성한다(최근접 표본).
    fn blit(&mut self, sprite: &SpriteFrame, left: f32, top: f32, flip: bool, alpha: u8) {
        if alpha == 0 {
            return;
        }
        let zoom = self.camera.zoom();
        let width = sprite.image.width();
        let height = sprite.image.height();
        if width == 0 || height == 0 {
            return;
        }
        let start_x = left.floor() as i32;
        let start_y = top.floor() as i32;
        let screen_w = (width as f32 * zoom).round().max(1.0) as i32;
        let screen_h = (height as f32 * zoom).round().max(1.0) as i32;
        let frame_w = self.frame.width() as i32;
        let frame_h = self.frame.height() as i32;
        for dy in 0..screen_h {
            let y = start_y + dy;
            if y < 0 || y >= frame_h {
                continue;
            }
            let source_y = ((dy as f32 + 0.5) / zoom).floor() as u32;
            if source_y >= height {
                continue;
            }
            for dx in 0..screen_w {
                let x = start_x + dx;
                if x < 0 || x >= frame_w {
                    continue;
                }
                let source_x = ((dx as f32 + 0.5) / zoom).floor() as u32;
                if source_x >= width {
                    continue;
                }
                let source_x = if flip { width - 1 - source_x } else { source_x };
                let Some(source) = sprite.image.pixel(source_x as i32, source_y as i32) else {
                    continue;
                };
                let Some(dest) = self.frame.pixel(x, y) else {
                    continue;
                };
                if let Some(blended) = blend(dest, source, alpha) {
                    self.frame.set_pixel(
                        x,
                        y,
                        Color {
                            r: blended[0],
                            g: blended[1],
                            b: blended[2],
                            a: blended[3],
                        },
                    );
                }
            }
        }
    }
}

/// 배경을 그리는 순서 — 원본은 `Back`/`Front` 컨테이너를 각각 `(Z0, Z1)`로 정렬하고
/// `Z0 = Index`, `Z1 = -1`이다(=`Index` 오름차순). 실제 데이터는 파일 순서와 `Index`가
/// 다른 맵이 많아(샘플 425장 중 211장) 파일 순서로 그리면 겹치는 배경의 앞뒤가 뒤집힌다.
/// 같은 `Index`는 파일 순서를 지킨다(안정 정렬).
fn ordered_backs(data: &MapData, front: bool) -> Vec<&Back> {
    let mut backs: Vec<&Back> = data
        .backs
        .iter()
        .filter(|back| back.is_front == front)
        .collect();
    backs.sort_by_key(|back| back.index);
    backs
}

/// 타일의 그리기 z(원본 `MeshItem.Z0` = 프레임의 `z`).
///
/// 정렬 키로 쓰므로 해석 비용을 아끼려고 첫 항목만 정렬 전에 한 번 물어본다(같은 키는 같은 z).
fn tile_z(
    layer: &wcr_core::map::Layer,
    tile: &Tile,
    sprites: &mut dyn SpriteSource,
    time_ms: u32,
) -> i32 {
    layer
        .tile_sprite_key(tile)
        .and_then(|key| sprites.frame(&key, time_ms))
        .map(|sprite| sprite.z)
        .unwrap_or(0)
}

/// 원본 `GetBackScrollOffset` — 스크롤 배경의 시간 오프셋.
fn back_scroll_offset(back: &Back, rate: i32, explicit: i32, tile: f32, time_ms: u32) -> f32 {
    let reference = if back.absolute_distance && explicit != 0 {
        explicit.unsigned_abs() as f32
    } else {
        100.0
    };
    let mut offset = rate as f32 * reference * time_ms as f32 / 20_000.0;
    if tile > 0.0 {
        offset %= tile;
    }
    offset
}

/// 화면 한 축을 덮는 타일 인덱스 범위(음수 포함).
fn tile_indices(start: f32, step: f32, screen: f32) -> (i32, i32) {
    if step <= 0.0 {
        return (0, 1);
    }
    let first = (-start / step).floor() as i32 - 1;
    let last = ((screen - start) / step).ceil() as i32 + 1;
    (first, last.max(first + 1))
}

/// 원본 `IsBackVisible` — `screenMode`가 있으면 해당 화면 모드에서만 그린다.
fn visible_in_screen_mode(back: &Back, options: &MapViewOptions) -> bool {
    if back.screen_mode == 0 {
        return true;
    }
    if back.screen_mode & 2 != 0 && options.display_mode == 1 {
        return true;
    }
    back.screen_mode == options.display_mode + 1
}

/// 소스 오버 알파 합성(스트레이트 알파). 결과가 완전 투명이면 `None`.
fn blend(dest: [u8; 4], source: [u8; 4], alpha: u8) -> Option<[u8; 4]> {
    let sa = u32::from(source[3]) * u32::from(alpha) / 255;
    if sa == 0 {
        return Some(dest);
    }
    let da = u32::from(dest[3]);
    let out_a = sa + da * (255 - sa) / 255;
    if out_a == 0 {
        return Some([0, 0, 0, 0]);
    }
    let mix = |src: u8, dst: u8| -> u8 {
        let numerator = u32::from(src) * sa + u32::from(dst) * da * (255 - sa) / 255;
        ((numerator + out_a / 2) / out_a).min(255) as u8
    };
    Some([
        mix(source[0], dest[0]),
        mix(source[1], dest[1]),
        mix(source[2], dest[2]),
        out_a.min(255) as u8,
    ])
}

/// 선·원·사각형(디버그 표식). `RasterImage`에 직접 그린다.
impl RasterImage {
    /// 선 하나(브레젠험).
    pub fn draw_line(&mut self, x0: i32, y0: i32, x1: i32, y1: i32, color: Color) {
        let mut x = x0;
        let mut y = y0;
        let dx = (x1 - x0).abs();
        let dy = -(y1 - y0).abs();
        let sx = if x0 < x1 { 1 } else { -1 };
        let sy = if y0 < y1 { 1 } else { -1 };
        let mut error = dx + dy;
        loop {
            self.set_pixel(x, y, color);
            if x == x1 && y == y1 {
                break;
            }
            let double = 2 * error;
            if double >= dy {
                error += dy;
                x += sx;
            }
            if double <= dx {
                error += dx;
                y += sy;
            }
        }
    }

    /// 속이 찬 원.
    pub fn draw_circle(&mut self, cx: i32, cy: i32, radius: i32, color: Color) {
        for dy in -radius..=radius {
            for dx in -radius..=radius {
                if dx * dx + dy * dy <= radius * radius {
                    self.set_pixel(cx + dx, cy + dy, color);
                }
            }
        }
    }

    /// 사각형 테두리.
    pub fn draw_rect(&mut self, x0: i32, y0: i32, x1: i32, y1: i32, color: Color) {
        self.draw_line(x0, y0, x1, y0, color);
        self.draw_line(x1, y0, x1, y1, color);
        self.draw_line(x1, y1, x0, y1, color);
        self.draw_line(x0, y1, x0, y0, color);
    }
}

/// 타일 모드가 실제로 쓰이는지 보는 헬퍼(테스트·진단).
#[must_use]
pub fn tile_mode_summary(mode: TileMode) -> &'static str {
    if mode.is_none() {
        "none"
    } else if mode.scroll_horizontal() || mode.scroll_vertical() {
        "scroll"
    } else if mode.horizontal() && mode.vertical() {
        "both"
    } else if mode.horizontal() {
        "horizontal"
    } else {
        "vertical"
    }
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;
    use std::sync::Arc;

    use wcr_core::Color;
    use wcr_core::map::{Back, Layer, MapData, MapRect, Obj, Tile, TileMode};

    use super::{MapCamera, MapViewOptions, SpriteFrame, SpriteSource, render_map};

    /// 테스트 그림 하나(색·크기·기준점·z).
    type SolidEntry = (Color, (u32, u32), (i32, i32), i32);

    /// 키마다 단색 그림을 주는 해석기.
    #[derive(Default)]
    struct SolidSprites {
        frames: BTreeMap<String, SolidEntry>,
        asked: Vec<String>,
    }

    impl SolidSprites {
        fn add(&mut self, key: &str, color: [u8; 4], size: (u32, u32), origin: (i32, i32)) {
            self.add_with_z(key, color, size, origin, 0);
        }

        fn add_with_z(
            &mut self,
            key: &str,
            color: [u8; 4],
            size: (u32, u32),
            origin: (i32, i32),
            z: i32,
        ) {
            self.frames.insert(
                key.to_owned(),
                (
                    Color {
                        r: color[0],
                        g: color[1],
                        b: color[2],
                        a: color[3],
                    },
                    size,
                    origin,
                    z,
                ),
            );
        }
    }

    impl SpriteSource for SolidSprites {
        fn frame(&mut self, key: &str, _time_ms: u32) -> Option<SpriteFrame> {
            self.asked.push(key.to_owned());
            let (color, size, origin, z) = *self.frames.get(key)?;
            let mut image = crate::painter::RasterImage::new(size.0, size.1);
            image.fill(color);
            Some(SpriteFrame {
                image: Arc::new(image),
                origin,
                z,
            })
        }
    }

    fn empty_map() -> MapData {
        MapData {
            layers: (0..8)
                .map(|level| Layer {
                    level,
                    ..Layer::default()
                })
                .collect(),
            vrect: MapRect::new(0, 0, 100, 100),
            ..MapData::default()
        }
    }

    fn pixel(image: &crate::painter::RasterImage, x: i32, y: i32) -> [u8; 4] {
        image.pixel(x, y).expect("픽셀")
    }

    #[test]
    fn fit_all_shows_whole_world() {
        let world = MapRect::new(0, 0, 800, 600);
        let camera = MapCamera::fit_all(world, 400, 300);
        assert!((camera.zoom() - 0.5).abs() < 1e-6);
        assert_eq!(camera.center(), (400.0, 300.0));
        // 지도 전체가 화면 안에 들어온다.
        let (left, top) = camera.world_to_screen(0.0, 0.0);
        let (right, bottom) = camera.world_to_screen(800.0, 600.0);
        assert!(left >= -1.0 && top >= -1.0, "{left},{top}");
        assert!(right <= 401.0 && bottom <= 301.0, "{right},{bottom}");

        // 작은 지도는 늘리지 않는다.
        let camera = MapCamera::fit_all(MapRect::new(0, 0, 40, 30), 400, 300);
        assert_eq!(camera.zoom(), 1.0);
    }

    #[test]
    fn camera_fit_pan_zoom_and_clamp() {
        let world = MapRect::new(-100, -50, 300, 150);
        let mut camera = MapCamera::fit(world, 200, 100);
        assert_eq!(camera.center(), (100.0, 50.0));
        assert_eq!(camera.zoom(), 1.0);

        // 화면 중심은 월드 중심을 가리킨다.
        let (sx, sy) = camera.world_to_screen(100.0, 50.0);
        assert!((sx - 100.0).abs() < 1e-3 && (sy - 50.0).abs() < 1e-3);

        // 끌기: 오른쪽으로 10px 끌면 중심은 왼쪽으로 10.
        camera.pan_screen(10.0, 0.0);
        assert!((camera.center().0 - 90.0).abs() < 1e-3);

        // 경계 밖으로는 나가지 않는다.
        camera.pan_screen(-10_000.0, -10_000.0);
        assert!(
            (camera.center().0 - 200.0).abs() < 1e-3,
            "오른쪽 끝: {}",
            camera.center().0
        );
        assert!(
            (camera.center().1 - 100.0).abs() < 1e-3,
            "아래 끝: {}",
            camera.center().1
        );

        // 줌은 커서 아래 점을 고정한다.
        camera.set_center(100.0, 50.0);
        let before = camera.screen_to_world(30.0, 60.0);
        camera.zoom_at((30.0, 60.0), 2.0);
        let after = camera.screen_to_world(30.0, 60.0);
        assert!((before.0 - after.0).abs() < 1e-3);
        assert!((before.1 - after.1).abs() < 1e-3);
        assert_eq!(camera.zoom(), 2.0);

        // 배율은 범위로 자른다.
        camera.set_zoom(1000.0);
        assert_eq!(camera.zoom(), super::MAX_ZOOM);
        camera.set_zoom(0.0);
        assert_eq!(camera.zoom(), super::MIN_ZOOM);
    }

    #[test]
    fn draws_back_tile_and_object_with_order() {
        let mut map = empty_map();
        let mut back = Back {
            index: 0,
            set: Some("bg".to_owned()),
            no: Some("0".to_owned()),
            ani: 0,
            x: 0,
            y: 0,
            rx: -100,
            ry: -100,
            tile_mode: TileMode::NONE,
            alpha: 255,
            ..Back::default()
        };
        back.is_front = false;
        map.backs.push(back);
        map.layers[0].tile_set = Some("ts".to_owned());
        map.layers[0].tiles.push(Tile {
            index: 0,
            u: Some("bsc".to_owned()),
            no: Some("0".to_owned()),
            x: 10,
            y: 10,
            z_m: None,
        });
        map.layers[0].objects.push(Obj {
            index: 0,
            set: Some("obj".to_owned()),
            l0: Some("a".to_owned()),
            l1: Some("b".to_owned()),
            l2: Some("c".to_owned()),
            x: 12,
            y: 12,
            z: 1,
            flip: false,
            hide: false,
            light: false,
            spine_ani: None,
        });

        let mut sprites = SolidSprites::default();
        sprites.add("Map/Back/bg.img/back/0", [0, 0, 255, 255], (4, 4), (0, 0));
        sprites.add("Map/Tile/ts.img/bsc/0", [0, 255, 0, 255], (4, 4), (0, 0));
        sprites.add("Map/Obj/obj.img/a/b/c", [255, 0, 0, 255], (4, 4), (0, 0));

        let camera = MapCamera::new((50.0, 50.0), 1.0, 100, 100, map.vrect);
        let options = MapViewOptions::default();
        let (image, stats) = render_map(&map, &camera, &mut sprites, &options);
        assert_eq!(stats.backs, 1);
        assert_eq!(stats.tiles, 1);
        assert_eq!(stats.objects, 1);

        // 배경은 화면 전체를 덮는다.
        assert_eq!(pixel(&image, 2, 2), [0, 0, 255, 255]);
        // 타일과 오브젝트가 겹치는 곳은 **타일**이 나중에 그려져 이긴다(원본 컨테이너 순서).
        assert_eq!(pixel(&image, 13, 13), [0, 255, 0, 255]);
        // 오브젝트만 있는 곳.
        assert_eq!(pixel(&image, 15, 15), [255, 0, 0, 255]);
    }

    #[test]
    fn backs_draw_in_index_order_not_file_order() {
        // 실제 데이터는 `back` 노드 이름(=`Index`)이 파일 순서와 다른 맵이 많다
        // (예: 0,1,2,5,4,6,7,3…). 원본은 컨테이너를 `Z0 = Index`로 정렬하므로 파일 순서가
        // 아니라 Index 순서로 그린다 — 나중에 그린 배경이 위에 온다.
        let mut map = empty_map();
        let later = Back {
            index: 1,
            set: Some("bg".to_owned()),
            no: Some("1".to_owned()),
            x: 0,
            y: 0,
            rx: -100,
            ry: -100,
            alpha: 255,
            ..Back::default()
        };
        map.backs.push(later); // 파일에서 먼저 나오지만 Index=1
        let earlier = Back {
            index: 0,
            set: Some("bg".to_owned()),
            no: Some("0".to_owned()),
            rx: -100,
            ry: -100,
            alpha: 255,
            ..Back::default()
        };
        map.backs.push(earlier);

        let mut sprites = SolidSprites::default();
        sprites.add("Map/Back/bg.img/back/0", [0, 0, 200, 255], (8, 8), (0, 0));
        sprites.add("Map/Back/bg.img/back/1", [200, 0, 0, 255], (8, 8), (0, 0));
        let camera = MapCamera::new((4.0, 4.0), 1.0, 8, 8, MapRect::new(0, 0, 8, 8));
        let (image, stats) = render_map(&map, &camera, &mut sprites, &MapViewOptions::default());
        assert_eq!(stats.backs, 2);
        // Index=1(빨강)이 나중에 그려져 이긴다.
        assert_eq!(pixel(&image, 2, 2), [200, 0, 0, 255]);
    }

    #[test]
    fn flipped_back_uses_mirrored_origin() {
        // 배경도 뒤집히면 기준점이 `(폭 - origin.x, origin.y)`가 된다
        // (원본 `MeshBatcher.DrawItem`). 4×2 그림, origin (1,2), 위치 (20,20)이면
        // 뒤집힌 왼쪽 = 20 - (4-1) = 17 (안 뒤집힌 왼쪽 = 19).
        let mut map = empty_map();
        let mut back = Back {
            index: 0,
            set: Some("bg".to_owned()),
            no: Some("0".to_owned()),
            x: 20,
            y: 20,
            rx: -100,
            ry: -100,
            alpha: 255,
            flip: true,
            ..Back::default()
        };
        back.is_front = false;
        map.backs.push(back);
        let mut sprites = SolidSprites::default();
        sprites.add("Map/Back/bg.img/back/0", [200, 0, 0, 255], (4, 2), (1, 2));
        let camera = MapCamera::new((20.0, 20.0), 1.0, 40, 40, MapRect::new(0, 0, 40, 40));
        let (image, _) = render_map(&map, &camera, &mut sprites, &MapViewOptions::default());
        assert_eq!(pixel(&image, 17, 18), [200, 0, 0, 255]);
        assert_eq!(pixel(&image, 16, 18), [0, 0, 0, 0]);
        // 뒤집지 않았을 때의 자리(19..22)는 비어 있어야 한다.
        assert_eq!(pixel(&image, 22, 18), [0, 0, 0, 0]);
    }

    #[test]
    fn flipped_back_tiling_covers_screen_leftwards() {
        // 뒤집힌 배경의 타일도 뒤집힌 기준점을 따라 왼쪽으로 이어진다(화면을 빈틈없이 덮는다).
        let mut map = empty_map();
        map.backs.push(Back {
            index: 0,
            set: Some("bg".to_owned()),
            no: Some("0".to_owned()),
            x: 0,
            y: 0,
            cx: 4,
            cy: 0,
            rx: -100,
            ry: -100,
            tile_mode: TileMode::HORIZONTAL,
            alpha: 255,
            flip: true,
            ..Back::default()
        });
        let mut sprites = SolidSprites::default();
        sprites.add("Map/Back/bg.img/back/0", [10, 20, 30, 255], (4, 4), (0, 0));
        let camera = MapCamera::new((20.0, 2.0), 1.0, 40, 10, MapRect::new(0, 0, 40, 10));
        let (image, stats) = render_map(&map, &camera, &mut sprites, &MapViewOptions::default());
        assert_eq!(stats.backs, 1);
        for x in 0..40 {
            assert_eq!(pixel(&image, x, 4), [10, 20, 30, 255], "x={x}");
        }
    }

    #[test]
    fn fit_all_keeps_whole_large_map_visible_in_narrow_viewport() {
        // 헤네시스(VR 370,-1100 ~ 6200,664 = 5830×1764)를 400×240 패널에 넣으려면 0.0686배가
        // 필요하다. 배율 하한이 0.1이면 `맞춤`인데도 지도 양옆이 잘린다.
        let world = MapRect::new(370, -1100, 6200, 664);
        let camera = MapCamera::fit_all(world, 400, 240);
        assert!(camera.zoom() < 0.1, "배율 {}", camera.zoom());
        let (left, top) = camera.world_to_screen(370.0, -1100.0);
        let (right, bottom) = camera.world_to_screen(6200.0, 664.0);
        assert!(left >= -1.0 && top >= -1.0, "{left},{top}");
        assert!(right <= 401.0 && bottom <= 241.0, "{right},{bottom}");
    }

    #[test]
    fn front_back_draws_over_layers() {
        let mut map = empty_map();
        map.layers[0].tile_set = Some("ts".to_owned());
        map.layers[0].tiles.push(Tile {
            index: 0,
            u: Some("bsc".to_owned()),
            no: Some("0".to_owned()),
            x: 0,
            y: 0,
            z_m: None,
        });
        map.backs.push(Back {
            index: 0,
            set: Some("front".to_owned()),
            no: Some("0".to_owned()),
            ani: 0,
            x: 0,
            y: 0,
            rx: -100,
            ry: -100,
            alpha: 255,
            is_front: true,
            ..Back::default()
        });
        let mut sprites = SolidSprites::default();
        sprites.add("Map/Tile/ts.img/bsc/0", [0, 255, 0, 255], (4, 4), (0, 0));
        sprites.add(
            "Map/Back/front.img/back/0",
            [255, 0, 255, 255],
            (4, 4),
            (0, 0),
        );
        let camera = MapCamera::new((2.0, 2.0), 1.0, 8, 8, MapRect::new(0, 0, 8, 8));
        let (image, stats) = render_map(&map, &camera, &mut sprites, &MapViewOptions::default());
        assert_eq!(stats.fronts, 1);
        assert_eq!(pixel(&image, 2, 2), [255, 0, 255, 255]);
    }

    #[test]
    fn horizontal_tiling_repeats_by_cx() {
        let mut map = empty_map();
        map.backs.push(Back {
            index: 0,
            set: Some("bg".to_owned()),
            no: Some("0".to_owned()),
            ani: 0,
            x: 0,
            y: 0,
            cx: 4,
            cy: 0,
            rx: -100,
            ry: -100,
            tile_mode: TileMode::HORIZONTAL,
            alpha: 255,
            ..Back::default()
        });
        let mut sprites = SolidSprites::default();
        sprites.add("Map/Back/bg.img/back/0", [10, 20, 30, 255], (4, 4), (0, 0));
        let camera = MapCamera::new((20.0, 2.0), 1.0, 40, 10, MapRect::new(0, 0, 40, 10));
        let (image, stats) = render_map(&map, &camera, &mut sprites, &MapViewOptions::default());
        assert_eq!(stats.backs, 1);
        for x in 0..40 {
            assert_eq!(pixel(&image, x, 4), [10, 20, 30, 255], "x={x}");
        }
    }

    #[test]
    fn missing_and_offscreen_are_counted() {
        let mut map = empty_map();
        map.layers[0].tile_set = Some("ts".to_owned());
        map.layers[0].tiles.push(Tile {
            index: 0,
            u: Some("bsc".to_owned()),
            no: Some("0".to_owned()),
            x: 10_000,
            y: 10_000,
            z_m: None,
        });
        map.layers[0].tiles.push(Tile {
            index: 1,
            u: Some("bsc".to_owned()),
            no: Some("9".to_owned()),
            x: 50,
            y: 50,
            z_m: None,
        });
        let mut sprites = SolidSprites::default();
        sprites.add("Map/Tile/ts.img/bsc/0", [1, 2, 3, 255], (4, 4), (0, 0));
        let camera = MapCamera::new((50.0, 50.0), 1.0, 100, 100, map.vrect);
        let (_, stats) = render_map(&map, &camera, &mut sprites, &MapViewOptions::default());
        assert_eq!(stats.missing, 1);
        assert_eq!(stats.missing_keys, vec!["Map/Tile/ts.img/bsc/9".to_owned()]);
        assert_eq!(stats.tiles, 0);
        assert!(stats.culled >= 1, "{stats:?}");
    }

    #[test]
    fn alpha_blends_with_background() {
        let mut map = empty_map();
        map.layers[0].tile_set = Some("ts".to_owned());
        map.layers[0].tiles.push(Tile {
            index: 0,
            u: Some("bsc".to_owned()),
            no: Some("0".to_owned()),
            x: 0,
            y: 0,
            z_m: None,
        });
        let mut sprites = SolidSprites::default();
        // 절반 투명 흰 그림.
        sprites.add(
            "Map/Tile/ts.img/bsc/0",
            [255, 255, 255, 128],
            (4, 4),
            (0, 0),
        );
        let camera = MapCamera::new((2.0, 2.0), 1.0, 8, 8, MapRect::new(0, 0, 8, 8));
        let options = MapViewOptions {
            background: Color {
                r: 0,
                g: 0,
                b: 0,
                a: 255,
            },
            ..MapViewOptions::default()
        };
        let (image, _) = render_map(&map, &camera, &mut sprites, &options);
        let blended = pixel(&image, 2, 2);
        assert!(blended[0] > 120 && blended[0] < 135, "{blended:?}");
        assert_eq!(blended[3], 255);
    }

    #[test]
    fn overlay_toggles_draw_marks() {
        let mut map = empty_map();
        map.footholds.push(wcr_core::map::FootholdGroup {
            index: 0,
            layer: 0,
            footholds: vec![wcr_core::map::Foothold {
                id: 1,
                x1: 0,
                y1: 50,
                x2: 100,
                y2: 50,
                prev: 0,
                next: 0,
                piece: 0,
                layer: 0,
                group: 0,
            }],
        });
        map.portals.push(wcr_core::map::Portal {
            index: 0,
            name: Some("sp".to_owned()),
            kind: wcr_core::map::PortalKind::StartPoint,
            x: 50,
            y: 50,
            horizontal_impact: 0,
            vertical_impact: 0,
            h_range: 0,
            v_range: 0,
            to_map: None,
            to_name: None,
            script: None,
            image: 0,
            enchant_portal: false,
            shown_at_minimap: false,
        });
        let mut sprites = SolidSprites::default();
        let camera = MapCamera::new((50.0, 50.0), 1.0, 100, 100, map.vrect);
        let (plain, _) = render_map(&map, &camera, &mut sprites, &MapViewOptions::default());
        assert_eq!(pixel(&plain, 50, 50), [0, 0, 0, 0]);

        let options = MapViewOptions {
            show_footholds: true,
            show_portals: true,
            show_bounds: true,
            ..MapViewOptions::default()
        };
        let (marked, stats) = render_map(&map, &camera, &mut sprites, &options);
        assert_eq!(stats.footholds, 1);
        assert_eq!(stats.portals, 1);
        assert_ne!(pixel(&marked, 50, 50), [0, 0, 0, 0]);
    }

    #[test]
    fn zoom_scales_sprites() {
        let mut map = empty_map();
        map.layers[0].tile_set = Some("ts".to_owned());
        map.layers[0].tiles.push(Tile {
            index: 0,
            u: Some("bsc".to_owned()),
            no: Some("0".to_owned()),
            x: 0,
            y: 0,
            z_m: None,
        });
        let mut sprites = SolidSprites::default();
        sprites.add("Map/Tile/ts.img/bsc/0", [9, 9, 9, 255], (4, 4), (0, 0));
        // 중심을 4,4로 두면 타일은 화면 6,6에서 시작한다(8px → 16px).
        let camera = MapCamera::new((4.0, 4.0), 2.0, 32, 32, MapRect::new(0, 0, 8, 8));
        let (image, _) = render_map(&map, &camera, &mut sprites, &MapViewOptions::default());
        assert_eq!(pixel(&image, 8, 8), [9, 9, 9, 255]);
        assert_eq!(pixel(&image, 15, 15), [9, 9, 9, 255]);
        assert_eq!(pixel(&image, 16, 16), [0, 0, 0, 0]);
        assert_eq!(pixel(&image, 5, 5), [0, 0, 0, 0]);
    }

    #[test]
    fn tile_sort_uses_frame_z() {
        let mut map = empty_map();
        map.layers[0].tile_set = Some("ts".to_owned());
        // 파일 순서는 0,1이지만 z가 1,0이라 1번 타일이 먼저 그려진다.
        map.layers[0].tiles.push(Tile {
            index: 0,
            u: Some("bsc".to_owned()),
            no: Some("0".to_owned()),
            x: 0,
            y: 0,
            z_m: None,
        });
        map.layers[0].tiles.push(Tile {
            index: 1,
            u: Some("bsc".to_owned()),
            no: Some("1".to_owned()),
            x: 1,
            y: 0,
            z_m: None,
        });
        let mut sprites = SolidSprites::default();
        sprites.add_with_z("Map/Tile/ts.img/bsc/0", [1, 0, 0, 255], (4, 4), (0, 0), 1);
        sprites.add_with_z("Map/Tile/ts.img/bsc/1", [0, 1, 0, 255], (4, 4), (0, 0), 0);
        let camera = MapCamera::new((2.0, 2.0), 1.0, 8, 8, MapRect::new(0, 0, 8, 8));
        let (image, _) = render_map(&map, &camera, &mut sprites, &MapViewOptions::default());
        // 겹치는 2..5 픽셀: z=1 타일(빨강)이 나중에 그려져 이긴다.
        assert_eq!(pixel(&image, 2, 2), [1, 0, 0, 255]);
        // z=0 타일만 있는 오른쪽 1px.
        assert_eq!(pixel(&image, 6, 2), [0, 1, 0, 255]);
    }
}

#[cfg(test)]
mod flip_tests {
    use std::collections::BTreeMap;
    use std::sync::Arc;

    use wcr_core::map::{Layer, MapData, MapRect, Obj};

    use super::{MapCamera, MapViewOptions, SpriteFrame, SpriteSource, render_map};

    struct OneSprite(Arc<crate::painter::RasterImage>, (i32, i32));

    impl SpriteSource for OneSprite {
        fn frame(&mut self, _key: &str, _time: u32) -> Option<SpriteFrame> {
            Some(SpriteFrame {
                image: self.0.clone(),
                origin: self.1,
                z: 0,
            })
        }
    }

    fn map_with_obj(flip: bool) -> MapData {
        let mut map = MapData {
            vrect: MapRect::new(0, 0, 40, 40),
            layers: (0..8)
                .map(|level| Layer {
                    level,
                    ..Layer::default()
                })
                .collect(),
            ..MapData::default()
        };
        map.layers[0].objects.push(Obj {
            index: 0,
            set: Some("s".to_owned()),
            l0: Some("a".to_owned()),
            l1: Some("b".to_owned()),
            l2: Some("c".to_owned()),
            x: 20,
            y: 20,
            z: 0,
            flip,
            hide: false,
            light: false,
            spine_ani: None,
        });
        let _ = BTreeMap::<String, u8>::new();
        map
    }

    #[test]
    fn flipped_sprite_mirrors_around_origin() {
        // 4×2 그림, 기준점 (1,2). 뒤집으면 기준점이 (w-1, 2) = (3,2)이 되어 왼쪽으로 3칸 옮겨진다.
        let mut image = crate::painter::RasterImage::new(4, 2);
        image.fill(wcr_core::Color {
            r: 200,
            g: 0,
            b: 0,
            a: 255,
        });
        let image = Arc::new(image);
        let camera = MapCamera::new((20.0, 20.0), 1.0, 40, 40, MapRect::new(0, 0, 40, 40));

        let mut normal = OneSprite(image.clone(), (1, 2));
        let (plain, _) = render_map(
            &map_with_obj(false),
            &camera,
            &mut normal,
            &MapViewOptions::default(),
        );
        // 정상: 왼쪽 = 20 - 1 = 19.
        assert_eq!(plain.pixel(19, 18), Some([200, 0, 0, 255]));
        assert_eq!(plain.pixel(18, 18), Some([0, 0, 0, 0]));

        let mut flipped = OneSprite(image, (1, 2));
        let (mirror, _) = render_map(
            &map_with_obj(true),
            &camera,
            &mut flipped,
            &MapViewOptions::default(),
        );
        // 뒤집힘: 왼쪽 = 20 - 3 = 17.
        assert_eq!(mirror.pixel(17, 18), Some([200, 0, 0, 255]));
        assert_eq!(mirror.pixel(16, 18), Some([0, 0, 0, 0]));
    }
}
