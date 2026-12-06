//! 월드맵 뷰어·텔레포트 (MAP-08).
//!
//! `Map/WorldMap/<이름>.img`를 읽어 본체 그림 위에 스팟·링크를 얹고, 스팟을 누르면 그 맵으로
//! 이동한다. 맵 전환은 [`AppState::teleport_to_map`]이 문서에서 맵 이미지를 찾아 트리 선택을
//! 바꾸는 방식이다(맵 탭이 선택을 따라 다시 읽는다).
//!
//! 퀘스트 제한(`QuestLimit`)에 따른 스팟 숨김과 포탈 스크립트(`Graph.img`의 `script`)는 아직
//! 쓰지 않는다 — 스팟의 `mapNo[0]`으로 바로 이동한다(원본도 기본 클릭은 첫 맵이다).

use std::sync::Arc;

use egui::{Color32, FontId, Sense, TextureHandle, Ui};

use crate::document::Document;
use crate::maprender::{resolve_image_and_inner, split_at_image};
use crate::path::NodePath;
use crate::state::AppState;
use wcr_core::map::{SpriteRef, WorldMapImage};
use wcr_render::painter::RasterImage;

/// 월드맵 한 판(문서 안 이미지 + 해석한 표시 이름).
#[derive(Debug)]
pub struct WorldMapEntry {
    /// 문서 안 이미지 경로(`Map/WorldMap/WorldMap.img`).
    pub path: String,
    /// 읽은 데이터.
    pub map: WorldMapImage,
    /// 화면에 보여 줄 이름(문자열 사전이 없으면 이미지 이름).
    pub display: String,
}

/// 월드맵 탭 상태.
#[derive(Default)]
pub struct WorldMapState {
    /// 읽지 못한 이유.
    pub error: Option<String>,
    /// 참고 문구.
    pub note: Option<String>,
    /// 읽은 월드맵들.
    pub entries: Vec<WorldMapEntry>,
    /// 고른 월드맵.
    pub selected: usize,
    /// 문서를 아직 훑지 않았는가.
    pub loaded: bool,
    /// 본체 그림(합성 결과).
    pub image: Option<Arc<RasterImage>>,
    /// 화면 텍스처.
    pub texture: Option<TextureHandle>,
    /// 텍스처를 만든 입력(맵·크기).
    texture_key: Option<String>,
    /// 마지막으로 누른 스팟(진단).
    pub last_spot: Option<usize>,
    /// 마지막으로 이동한 맵.
    pub last_teleport: Option<i32>,
}

impl std::fmt::Debug for WorldMapState {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("WorldMapState")
            .field("entries", &self.entries.len())
            .field("selected", &self.selected)
            .field("loaded", &self.loaded)
            .field("has_texture", &self.texture.is_some())
            .field("error", &self.error)
            .finish_non_exhaustive()
    }
}

impl WorldMapState {
    /// 문서·선택이 바뀌었을 때 다시 읽는다.
    pub fn reset(&mut self) {
        self.entries.clear();
        self.selected = 0;
        self.loaded = false;
        self.image = None;
        self.texture = None;
        self.texture_key = None;
        self.last_spot = None;
        self.last_teleport = None;
        self.error = None;
        self.note = None;
    }

    /// 지금 고른 월드맵.
    #[must_use]
    pub fn current(&self) -> Option<&WorldMapEntry> {
        self.entries.get(self.selected)
    }
}

impl AppState {
    /// 월드맵을 읽고 지금 크기로 본체 그림을 합성한다.
    ///
    /// 본체 그림이 없는 항목은 다음 항목으로 넘어간다. 재귀하지 않고 항목 수만큼만
    /// 반복하며, 모두 실패하면 에러를 남기고 `texture_key`를 캐시해 멈춘다(예전에는
    /// 본체 없는 항목이 둘 이상이면 무한 재귀했다).
    pub fn refresh_worldmap(&mut self, ctx: &egui::Context, viewport: (f32, f32)) {
        let _ = viewport;
        if !self.worldmap.loaded {
            self.load_worldmaps();
        }
        let entry_count = self.worldmap.entries.len();
        if entry_count == 0 {
            return;
        }
        for _ in 0..entry_count {
            let Some(entry) = self.worldmap.current() else {
                return;
            };
            let base = entry.map.base.clone();
            let base_image = entry.path.clone();
            let display_name = entry.display.clone();
            // 텍스처는 캠버스 원해상도로 올린다 — 뷰포트 크기를 키에 넣으면 창을 조절할
            // 때마다 `.img`를 다시 해석·업로드한다.
            let key = base_image.clone();
            if self.worldmap.texture_key.as_deref() == Some(key.as_str()) {
                return;
            }
            let canvas = {
                let Some(document) = self.document.as_ref() else {
                    return;
                };
                base.as_ref()
                    .and_then(|reference| load_canvas(document, reference, &base_image))
            };
            let Some(canvas) = canvas else {
                // 본체 그림이 없는 월드맵(자산 일부만 있는 문서)은 다음 항목으로 넘어간다.
                self.worldmap.error = Some(format!(
                    "{display_name}의 본체 그림을 찾지 못해 다음 월드맵을 연다"
                ));
                self.worldmap.selected = (self.worldmap.selected + 1) % entry_count;
                self.worldmap.texture_key = None;
                self.worldmap.image = None;
                self.worldmap.texture = None;
                continue;
            };
            self.worldmap.image = Some(canvas.clone());
            let pixels = canvas.pixels().to_vec();
            let handle = ctx.load_texture(
                format!("wcr-worldmap:{}", base_image),
                egui::ColorImage::from_rgba_unmultiplied(
                    [canvas.width() as usize, canvas.height() as usize],
                    &pixels,
                ),
                egui::TextureOptions::NEAREST,
            );
            self.worldmap.texture = Some(handle);
            self.worldmap.texture_key = Some(key);
            self.worldmap.error = None;
            return;
        }
        // 모든 항목이 실패 — 같은 시도가 매 프레임 반복되지 않게 키를 캐시한다.
        self.worldmap.image = None;
        self.worldmap.texture = None;
        if let Some(entry) = self.worldmap.current() {
            self.worldmap.texture_key = Some(entry.path.clone());
        }
        self.worldmap.error = Some("본체 그림이 있는 월드맵이 없다".to_owned());
    }

    /// 문서에서 월드맵 이미지를 모두 읽는다.
    fn load_worldmaps(&mut self) {
        self.worldmap.reset();
        self.worldmap.loaded = true;
        let Some(document) = self.document.as_ref() else {
            return;
        };
        let mut paths = Vec::new();
        for root in ["Map/WorldMap", "WorldMap"] {
            collect_images(document, root, 2, &mut paths);
            if !paths.is_empty() {
                break;
            }
        }
        if paths.is_empty() {
            self.worldmap.error = Some(
                "문서에서 WorldMap 이미지를 찾지 못했다(Map/WorldMap 또는 WorldMap 폴더)"
                    .to_owned(),
            );
            return;
        }
        let mut entries = Vec::new();
        let mut skipped = 0;
        for path in paths {
            let Ok(image) = document.open_image_by_path(&path) else {
                skipped += 1;
                continue;
            };
            let Some(map) = WorldMapImage::from_node(&image.root) else {
                skipped += 1;
                continue;
            };
            let display =
                worldmap_display_name(document, &map.name).unwrap_or_else(|| map.name.clone());
            entries.push(WorldMapEntry { path, map, display });
        }
        entries.sort_by(|left, right| left.display.cmp(&right.display));
        self.worldmap.note = Some(format!(
            "월드맵 {}개 · 본체 없음/읽기 실패 {}개",
            entries.len(),
            skipped
        ));
        self.worldmap.entries = entries;
        self.worldmap.selected = 0;
    }

    /// 화면 좌표에 있는 스팟(스팟 인덱스, 이동할 맵).
    ///
    /// 본체 그림은 탭이 그리는 방식과 같게 **가운데 정렬·비율 유지**로 놓는다.
    #[must_use]
    pub fn worldmap_spot_at(&self, local: (f32, f32), area: (f32, f32)) -> Option<(usize, i32)> {
        let entry = self.worldmap.current()?;
        let image = self.worldmap.image.as_ref()?;
        let scale = fit_scale(image.width(), image.height(), area);
        let origin = (
            (area.0 - image.width() as f32 * scale) / 2.0,
            (area.1 - image.height() as f32 * scale) / 2.0,
        );
        // 스팟 좌표는 기준점(보통 중심) 기준이다 — 그림의 기준점을 화면 가운데로 옮긴다.
        let anchor = (
            origin.0 + entry.map.base_origin.0 as f32 * scale,
            origin.1 + entry.map.base_origin.1 as f32 * scale,
        );
        let mut best: Option<(usize, i32, f32)> = None;
        for (index, spot) in entry.map.spots.iter().enumerate() {
            let Some(destination) = spot.destination() else {
                continue;
            };
            let x = anchor.0 + spot.x as f32 * scale;
            let y = anchor.1 + spot.y as f32 * scale;
            let distance = ((local.0 - x).powi(2) + (local.1 - y).powi(2)).sqrt();
            if distance <= 12.0 && best.is_none_or(|(_, _, best)| distance < best) {
                best = Some((index, destination, distance));
            }
        }
        best.map(|(index, destination, _)| (index, destination))
    }

    /// 스팟 화면 위치(탭이 표식을 그릴 때).
    #[must_use]
    pub fn worldmap_spot_screen(&self, spot: usize, area: (f32, f32)) -> Option<(f32, f32)> {
        let entry = self.worldmap.current()?;
        let image = self.worldmap.image.as_ref()?;
        let scale = fit_scale(image.width(), image.height(), area);
        let origin = (
            (area.0 - image.width() as f32 * scale) / 2.0,
            (area.1 - image.height() as f32 * scale) / 2.0,
        );
        let spot = entry.map.spots.get(spot)?;
        Some((
            origin.0 + (entry.map.base_origin.0 + spot.x) as f32 * scale,
            origin.1 + (entry.map.base_origin.1 + spot.y) as f32 * scale,
        ))
    }

    /// 본체 그림을 그릴 사각형(가운데 정렬·비율 유지).
    #[must_use]
    pub fn worldmap_rect(&self, area: (f32, f32)) -> Option<(f32, f32, f32, f32)> {
        let image = self.worldmap.image.as_ref()?;
        let scale = fit_scale(image.width(), image.height(), area);
        let width = image.width() as f32 * scale;
        let height = image.height() as f32 * scale;
        Some((
            (area.0 - width) / 2.0,
            (area.1 - height) / 2.0,
            width,
            height,
        ))
    }

    /// 맵 ID로 이동한다 — 트리 선택을 바꾸고 MapRender 탭을 요청한다.
    ///
    /// # Errors
    ///
    /// 문서에 그 맵 이미지가 없으면 오류 문구.
    pub fn teleport_to_map(&mut self, id: i32) -> Result<(), String> {
        if id <= 0 {
            return Err(format!("맵 ID가 올바르지 않다: {id}"));
        }
        let Some(document) = self.document.as_ref() else {
            return Err("문서가 열려 있지 않다".to_owned());
        };
        let mut candidates = wcr_core::map::MapData::linked_image_candidates(id);
        candidates.push(format!("Map/Map/{id:09}.img"));
        candidates.push(format!("Map/{id:09}.img"));
        candidates.dedup();
        for candidate in candidates {
            if document.node_by_path(&candidate).is_none() {
                continue;
            }
            let Some(path) = node_path_for(document, &candidate) else {
                continue;
            };
            // 직접 대입하면 펼침·pin·오디오 정지 갱신을 건너뛴다 — `select`를 쓴다.
            self.select(&path);
            self.pending_tab = Some(crate::tabs::Tab::MapRender);
            self.maprender.mark_dirty();
            self.worldmap.last_teleport = Some(id);
            self.status = format!("맵 {id}로 이동했다");
            return Ok(());
        }
        Err(format!("맵 {id} 이미지를 문서에서 찾지 못했다"))
    }
}

/// 월드맵 탭 UI.
pub fn show(ui: &mut Ui, state: &mut AppState) {
    ui.heading("월드맵");
    ui.add_space(4.0);
    let width = (ui.available_width() - 4.0).max(32.0);
    let height = (ui.available_height() - 96.0).max(160.0);
    state.refresh_worldmap(ui.ctx(), (width, height));

    if let Some(error) = state.worldmap.error.clone() {
        ui.colored_label(Color32::RED, error);
    }
    if let Some(note) = state.worldmap.note.clone() {
        ui.weak(note);
    }
    if state.worldmap.entries.is_empty() {
        return;
    }
    // 월드맵 고르기.
    let mut selected = state.worldmap.selected;
    let current = state
        .worldmap
        .entries
        .get(selected)
        .map(|entry| entry.display.clone())
        .unwrap_or_default();
    egui::ComboBox::from_label("월드맵")
        .selected_text(current)
        .show_ui(ui, |ui| {
            for (index, entry) in state.worldmap.entries.iter().enumerate() {
                let label = format!("{} (스팟 {})", entry.display, entry.map.spots.len());
                ui.selectable_value(&mut selected, index, label);
            }
        });
    if selected != state.worldmap.selected {
        state.worldmap.selected = selected;
        state.worldmap.texture_key = None;
        state.worldmap.image = None;
        state.worldmap.texture = None;
        state.refresh_worldmap(ui.ctx(), (width, height));
    }

    let Some(entry) = state.worldmap.current() else {
        return;
    };
    let links = entry
        .map
        .links
        .iter()
        .filter_map(|link| link.link_map.clone())
        .collect::<Vec<_>>();
    ui.weak(format!(
        "{} · parent {} · 스팟 {} · 링크 {}",
        entry.map.name,
        entry.map.parent.as_deref().unwrap_or("-"),
        entry.map.spots.len(),
        links.len()
    ));

    let (rect, response) = ui.allocate_exact_size(egui::vec2(width, height), Sense::click());
    let painter = ui.painter().clone();
    painter.rect_filled(rect, 2.0, Color32::from_gray(20));
    let _ = crate::access::label_a11y(
        response.clone(),
        egui::Role::Image,
        format!("월드맵 {} 미리보기", entry.display),
    );
    if let Some(texture) = state.worldmap.texture.as_ref()
        && let Some((left, top, draw_width, draw_height)) = state.worldmap_rect((width, height))
    {
        painter.image(
            texture.id(),
            egui::Rect::from_min_size(
                egui::pos2(rect.left() + left, rect.top() + top),
                egui::vec2(draw_width, draw_height),
            ),
            egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0)),
            Color32::WHITE,
        );
    }
    // 스팟 표식 + 이름.
    let Some((entry_map, _entry_display)) = state
        .worldmap
        .current()
        .map(|entry| (entry.map.clone(), entry.display.clone()))
    else {
        return;
    };
    let spot_count = entry_map.spots.len();
    for index in 0..spot_count {
        let Some((x, y)) = state.worldmap_spot_screen(index, (width, height)) else {
            continue;
        };
        let center = egui::pos2(rect.left() + x, rect.top() + y);
        let Some(spot) = entry_map.spots.get(index) else {
            continue;
        };
        let color = if spot.kind == 0 {
            Color32::from_rgb(255, 200, 80)
        } else {
            Color32::from_rgb(120, 220, 255)
        };
        painter.circle_filled(center, 5.0, color);
        painter.circle_stroke(center, 5.0, egui::Stroke::new(1.0, Color32::BLACK));
        if let Some(title) = spot.title.as_deref().filter(|title| !title.is_empty()) {
            let galley = painter.layout_no_wrap(
                title.to_owned(),
                FontId::proportional(11.0),
                Color32::WHITE,
            );
            let position = center + egui::vec2(7.0, -6.0);
            painter.rect_filled(
                egui::Rect::from_min_size(position, galley.size() + egui::vec2(6.0, 2.0)),
                2.0,
                Color32::from_rgba_unmultiplied(0, 0, 0, 170),
            );
            painter.galley(position + egui::vec2(3.0, 1.0), galley, Color32::WHITE);
        }
    }
    if response.clicked()
        && let Some(pointer) = ui.ctx().input(|input| input.pointer.interact_pos())
    {
        let local = (pointer.x - rect.left(), pointer.y - rect.top());
        if let Some((spot, destination)) = state.worldmap_spot_at(local, (width, height)) {
            state.worldmap.last_spot = Some(spot);
            match state.teleport_to_map(destination) {
                Ok(()) => {
                    let name = state
                        .worldmap
                        .current()
                        .and_then(|entry| entry.map.spots.get(spot))
                        .and_then(|spot| spot.title.clone())
                        .unwrap_or_else(|| destination.to_string());
                    state.status = format!("월드맵에서 {name} 맵({destination})으로 이동했다");
                }
                Err(error) => state.status = error,
            }
        }
    }
    ui.weak("스팟을 클릭하면 그 맵으로 이동합니다(MapRender 탭).");
}

/// 이미지 노드 목록을 모은다(폴더 아래 `depth`단계까지).
fn collect_images(document: &Document, root: &str, depth: usize, out: &mut Vec<String>) {
    let Some(node) = document.node_by_path(root) else {
        return;
    };
    collect_images_in(node, root, depth, out);
}

fn collect_images_in(node: &wcr_wz::WzNode, path: &str, depth: usize, out: &mut Vec<String>) {
    for child in &node.children {
        let child_path = format!("{path}/{}", child.name);
        if child.name.ends_with(".img") {
            out.push(child_path);
        } else if depth > 1 && matches!(child.value, wcr_wz::WzValue::None) {
            collect_images_in(child, &child_path, depth - 1, out);
        }
    }
    out.sort();
    out.dedup();
}

/// 문자열 사전의 월드맵 이름(`String/WorldMap.img/<접미사>/name`).
fn worldmap_display_name(document: &Document, name: &str) -> Option<String> {
    let suffix = name.strip_prefix("WorldMap")?;
    let image = document.open_image_by_path("String/WorldMap.img").ok()?;
    let node = image
        .root
        .find_path(&format!("{suffix}/name"))
        .or_else(|| image.root.find_path(suffix))?;
    match &node.value {
        wcr_wz::WzValue::String(text) => Some(text.clone()),
        _ => None,
    }
}

/// 이름 경로(`A/B.img/inner`)를 [`NodePath`]로 바꾼다.
pub(crate) fn node_path_for(document: &Document, name_path: &str) -> Option<NodePath> {
    let mut path = NodePath::root();
    for name in name_path.split('/').filter(|part| !part.is_empty()) {
        let children = document.children(&path)?;
        let index = children.iter().position(|child| child.name == name)?;
        path = path.join(index, name.to_owned());
    }
    Some(path)
}

/// 본체 그림을 해석한다(`_outlink`/`_inlink`, 이미지 접두사 제거 포함).
fn load_canvas(
    document: &Document,
    reference: &SpriteRef,
    base_image: &str,
) -> Option<Arc<RasterImage>> {
    let (image_path, inner) = match reference {
        SpriteRef::Outlink(path) => split_at_image(path)?,
        SpriteRef::Inlink(path) if path.is_empty() => (base_image.to_owned(), String::new()),
        // `_inlink`는 이미지 안 상대 경로이거나, 접두사가 붙은 전체 경로일 수 있다.
        SpriteRef::Inlink(path) => resolve_image_and_inner(document, base_image, path)?,
    };
    load_canvas_at(document, &image_path, &inner)
}

fn string_child(node: &wcr_wz::WzNode, name: &str) -> Option<String> {
    match node.find(name).map(|node| &node.value) {
        Some(wcr_wz::WzValue::String(text)) if !text.is_empty() => Some(text.clone()),
        _ => None,
    }
}

/// 이미지·경로의 캔버스를 꺼낸다. `_outlink`/`_inlink` 사슬은 몇 단계까지만 따라간다.
fn load_canvas_at(document: &Document, image_path: &str, inner: &str) -> Option<Arc<RasterImage>> {
    let mut image_path = image_path.to_owned();
    let mut inner = inner.to_owned();
    for _ in 0..4 {
        let image = document.open_image_by_path(&image_path).ok()?;
        let node = if inner.is_empty() {
            &image.root
        } else {
            image.root.find_path(&inner)?
        };
        if let Some(link) = string_child(node, "_outlink") {
            (image_path, inner) = split_at_image(&link)?;
            continue;
        }
        if let Some(link) = string_child(node, "_inlink") {
            (image_path, inner) = resolve_image_and_inner(document, &image_path, &link)?;
            continue;
        }
        let wcr_wz::WzValue::Canvas(canvas) = &node.value else {
            return None;
        };
        let decoded = image.decode_canvas(canvas).ok()?;
        return RasterImage::from_rgba8(decoded.width, decoded.height, decoded.rgba8).map(Arc::new);
    }
    None
}

fn fit_scale(width: u32, height: u32, area: (f32, f32)) -> f32 {
    if width == 0 || height == 0 {
        return 1.0;
    }
    let scale_x = area.0 / width as f32;
    let scale_y = area.1 / height as f32;
    scale_x.min(scale_y).clamp(0.05, 4.0)
}
