//! CharaSim 탭 상태 — 툴팁 카드 미리보기·PNG 저장 (CHR-10).
//!
//! 선택한 노드가 **무엇인지**는 파일 이름·경로·트리 위치로 판단한다([`detect_area_for_path`]).
//! 실제 배포 구조(`Character/`, `Item/`, `Mob/`, `Npc/`, `Skill/`, `Etc/SetItemInfo.img`)를
//! 먼저 보고, 판단이 서지 않으면 카드를 만들지 않는다.
//!
//! # 문자열 사전
//!
//! 문서에서 위로 올라가며 `String.wz`·`String/String.wz`를 찾는다(`DATA/Character/Cap/Cap.wz` →
//! `DATA/String/String.wz`). 실제 121,570개라 **워커 스레드**가 읽는다.
//!
//! # 폰트
//!
//! `ab_glyph`로 시스템 한글 폰트를 쓰고, 없으면 네모 글리프 스텁으로 그리되 탭에 경고를 띄운다.

pub(crate) mod build;
mod classify;
mod resources;

use std::path::{Path, PathBuf};
use std::sync::mpsc::{Receiver, TryRecvError};

use wcr_core::chara::Potential;
use wcr_core::chara::potential::OptionRef;
use wcr_core::chara::tooltip::{IconImage, TooltipCard};
use wcr_core::string_linker::StringLinker;
use wcr_render::tooltip::{
    AbGlyphSource, GlyphSource, PaintOptions, Rgba8Image, StubGlyphSource, paint_card,
};
use wcr_wz::{WzImage, WzNode, WzValue};

pub use classify::{
    CharaSimArea, CharaSimKind, classify, classify_in_area, detect_area, detect_area_for_path,
    find_model_root,
};
pub use resources::{
    LinkedCanvasCache, LocationTables, OptionImages, find_data_root, find_string_wz, icon_from,
    load_string_wz, string_candidates,
};

use resources::{MAX_LINK_HOPS, decode_canvas_icon, string_child};

/// 미리보기 텍스처 이름 접두사.
const TEXTURE_PREFIX: &str = "wcr-charsim-";

/// 카드 미리보기(텍스처 + 원본 픽셀 + 평문).
pub struct CharaSimPreview {
    /// 어떤 노드의 카드인지(경로 키).
    pub key: String,
    /// 화면에 그릴 텍스처.
    pub handle: egui::TextureHandle,
    /// 카드 폭.
    pub width: u32,
    /// 카드 높이.
    pub height: u32,
    /// 카드 종류.
    pub kind: CharaSimKind,
    /// 카드 제목(이름).
    pub title: String,
    /// PNG 저장에 쓸 원본 픽셀.
    pub image: Rgba8Image,
    /// 골든·디버그용 평문.
    pub plain: String,
}

impl std::fmt::Debug for CharaSimPreview {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("CharaSimPreview")
            .field("key", &self.key)
            .field("width", &self.width)
            .field("height", &self.height)
            .field("kind", &self.kind)
            .field("title", &self.title)
            .finish_non_exhaustive()
    }
}

/// 문자열 사전 한 번 로드의 결과(워커 → UI).
#[derive(Debug)]
pub struct LinkerOutcome {
    /// 채운 사전.
    pub linker: StringLinker,
    /// 읽은 `String.wz` 경로(찾지 못했으면 `None`).
    pub source: Option<PathBuf>,
    /// 실패·경고 문구.
    pub error: Option<String>,
}

/// 문자열 사전 로드 상태.
#[derive(Debug, Default)]
enum LinkerLoad {
    /// 아직 시작하지 않았다.
    #[default]
    Idle,
    /// 워커가 읽는 중이다.
    Loading(Receiver<LinkerOutcome>),
    /// 끝났다(성공·실패 모두).
    Done,
}

/// CharaSim 탭 상태.
#[derive(Debug, Default)]
pub struct CharaSimState {
    /// 문자열 사전.
    pub linker: StringLinker,
    /// 이 문서에 대해 사전을 채웠는가(문서 경로).
    linker_for: Option<PathBuf>,
    /// 사전 로드 작업(워커 스레드).
    linker_load: LinkerLoad,
    /// 사전을 찾지 못한 이유.
    pub linker_error: Option<String>,
    /// 채운 사전의 출처(`String.wz` 경로).
    pub linker_source: Option<PathBuf>,
    /// 한글 폰트 래스터라이저(없으면 스텁).
    glyphs: Option<AbGlyphSource>,
    /// 폰트를 찾지 못한 이유(탭에 경고).
    pub font_error: Option<String>,
    font_checked: bool,
    /// 카드 미리보기.
    pub preview: Option<CharaSimPreview>,
    /// 이 노드의 카드 생성 실패 이유(그 노드만 실패한다).
    pub error: Option<String>,
    /// 미리보기·오류·빈 상태를 캐시한 노드 키(같은 선택에서 매 프레임 다시 그리지 않는다).
    cache_key: Option<String>,
    /// `_outlink` 아이콘을 읽을 옆 `_Canvas` 세트 캐시.
    linked_canvas: LinkedCanvasCache,
    /// 찾은 `DATA` 루트(문서별).
    data_root: Option<PathBuf>,
    data_root_for: Option<PathBuf>,
    /// `Item/ItemOption.img`(잠재 옵션) 캐시.
    options: OptionImages,
    /// `Etc`의 몹/NPC 등장 위치 표.
    locations: LocationTables,
    /// 현재 레벨을 유지 중인 스킬 ID(다른 스킬로 바뀌면 1로 초기화).
    skill_id: Option<i32>,
    /// 스킬 카드에 쓸 현재 레벨.
    pub skill_level: i32,
    /// 지금 카드의 스킬 최대 레벨(레벨 입력 범위).
    pub skill_max: i32,
}

impl CharaSimState {
    /// 같은 선택이면 다시 그리지 않는다.
    #[must_use]
    pub fn cache_key(&self) -> Option<&str> {
        self.cache_key.as_deref()
    }

    /// 다음 프레임에 다시 그리게 한다(레벨 변경 등).
    pub fn invalidate(&mut self) {
        self.cache_key = None;
    }

    /// 미리보기와 선택 관련 캐시를 비운다(문서 전환·선택 해제).
    pub fn clear(&mut self) {
        self.preview = None;
        self.error = None;
        self.cache_key = None;
        self.skill_id = None;
        self.linked_canvas.clear();
    }

    /// 현재 선택을 다시 그리기 전에 미리보기·오류만 비운다(스킬 레벨과 `_Canvas` 캐시는 유지).
    pub(crate) fn clear_preview_and_error(&mut self) {
        self.preview = None;
        self.error = None;
        self.cache_key = None;
    }

    /// 대상이 아닌 노드를 캐시해 매 프레임 재시도를 막는다.
    pub(crate) fn mark_empty(&mut self, key: &str) {
        self.preview = None;
        self.error = None;
        self.cache_key = Some(key.to_owned());
    }

    /// 카드 생성 실패를 캐시해 매 프레임 재시도를 막는다.
    pub(crate) fn mark_error(&mut self, key: &str, error: String) {
        self.preview = None;
        self.error = Some(error);
        self.cache_key = Some(key.to_owned());
    }

    /// 선택한 스킬의 ID·상한에 맞춰 `skill_level`을 조정한다.
    ///
    /// 같은 스킬을 다시 그릴 때는 사용자가 입력한 0레벨도 유지하고, 다른 스킬로 바뀔 때만
    /// 1레벨(또는 `max == 0`이면 0)로 초기화한다.
    pub(crate) fn sync_skill_selection(&mut self, id: i32, max: i32) {
        self.skill_max = max;
        if self.skill_id != Some(id) {
            self.skill_id = Some(id);
            self.skill_level = if max > 0 { 1 } else { 0 };
        } else {
            self.skill_level = self.skill_level.clamp(0, max);
        }
    }

    /// 문서가 속한 `DATA` 루트(없으면 `None`).
    #[must_use]
    pub fn data_root(&self) -> Option<&Path> {
        self.data_root.as_deref()
    }

    /// 문서 경로에 맞는 `DATA` 루트를 한 번 찾는다.
    pub fn ensure_data_root(&mut self, document_path: &Path) {
        if self.data_root_for.as_deref() == Some(document_path) {
            return;
        }
        self.data_root_for = Some(document_path.to_path_buf());
        self.data_root = find_data_root(document_path);
        self.options = OptionImages::default();
        self.locations = LocationTables::default();
        self.linked_canvas.clear();
    }

    /// 문서 경로에 맞는 `String.wz`를 **워커 스레드에서** 읽기 시작한다(한 번만).
    pub fn ensure_linker(&mut self, document_path: &Path) {
        if self.linker_for.as_deref() == Some(document_path) {
            return;
        }
        self.linker.clear();
        self.linker_for = Some(document_path.to_path_buf());
        self.linker_source = None;
        self.linker_error = None;

        let Some(string_path) = find_string_wz(document_path) else {
            self.linker_error =
                Some("옆에서 String.wz를 찾지 못했다 — 이름이 (null)로 보인다".to_owned());
            self.linker_load = LinkerLoad::Done;
            return;
        };

        let (sender, receiver) = std::sync::mpsc::channel();
        let worker_path = string_path.clone();
        let spawned = std::thread::Builder::new()
            .name("wcr-charsim-strings".to_owned())
            .spawn(move || {
                let mut linker = StringLinker::new();
                let outcome = match load_string_wz(&worker_path, &mut linker) {
                    Ok(count) => LinkerOutcome {
                        linker,
                        source: Some(worker_path.clone()),
                        error: (count == 0)
                            .then(|| "String.wz에 아는 문자열 이미지가 없다".to_owned()),
                    },
                    Err(error) => LinkerOutcome {
                        linker,
                        source: None,
                        error: Some(format!("String.wz를 읽지 못했다: {error}")),
                    },
                };
                let _ = sender.send(outcome);
            });
        match spawned {
            Ok(_handle) => {
                self.linker_load = LinkerLoad::Loading(receiver);
            }
            Err(error) => {
                self.linker_error = Some(format!("문자열 사전 스레드를 만들지 못했다: {error}"));
                self.linker_load = LinkerLoad::Done;
            }
        }
    }

    /// 워커가 끝냈으면 결과를 받아 넣는다(프레임마다 한 번). 끝났으면 `true`.
    pub fn poll_linker(&mut self) -> bool {
        let LinkerLoad::Loading(receiver) = &self.linker_load else {
            return false;
        };
        let received = receiver.try_recv();
        match received {
            Ok(outcome) => {
                self.linker = outcome.linker;
                self.linker_source = outcome.source;
                self.linker_error = outcome.error;
                self.linker_load = LinkerLoad::Done;
                true
            }
            Err(TryRecvError::Empty) => false,
            Err(TryRecvError::Disconnected) => {
                self.linker_error = Some("문자열 사전 스레드가 결과 없이 끝났다".to_owned());
                self.linker_load = LinkerLoad::Done;
                true
            }
        }
    }

    /// 사전을 아직 읽는 중인가(탭이 "읽는 중"을 보여 준다).
    #[must_use]
    pub fn linker_loading(&self) -> bool {
        matches!(self.linker_load, LinkerLoad::Loading(_))
    }

    /// 아이콘 픽셀(`info/iconRaw` → `info/icon`).
    #[must_use]
    pub fn icon(
        &mut self,
        document_path: &Path,
        root: &WzNode,
        image: &WzImage,
    ) -> Option<IconImage> {
        self.icon_at(document_path, root, image, &["info/iconRaw", "info/icon"])
    }

    /// 여러 경로 중 처음 찾은 캔버스를 아이콘으로 쓴다(몹/NPC 초상에도 쓴다).
    #[must_use]
    pub fn icon_at(
        &mut self,
        document_path: &Path,
        root: &WzNode,
        image: &WzImage,
        keys: &[&str],
    ) -> Option<IconImage> {
        for key in keys {
            if let Some(icon) = self.canvas_at(document_path, root, image, key) {
                return Some(icon);
            }
        }
        None
    }

    fn canvas_at(
        &mut self,
        document_path: &Path,
        root: &WzNode,
        image: &WzImage,
        key: &str,
    ) -> Option<IconImage> {
        let mut current = root.find_path(key)?;
        let mut current_path = key.to_owned();
        for _ in 0..MAX_LINK_HOPS {
            if let Some(target) = string_child(current, "_outlink") {
                return self.linked_canvas.icon(document_path, &target);
            }
            if let Some(target) = string_child(current, "_inlink") {
                // WZ `_inlink`는 이미지 루트 기준 경로다(하위 노드 기준 폴백도 지원).
                let next = image
                    .root
                    .find_path(&target)
                    .or_else(|| root.find_path(&target))?;
                current = next;
                current_path = target;
                continue;
            }
            let WzValue::Canvas(canvas) = &current.value else {
                return None;
            };
            return decode_canvas_icon(image, canvas, &current_path);
        }
        None
    }

    /// 몹 그림 — 원본 `Mob.Default` 순서(`stand/0`, `move/0`, `fly/0`, `info/thumbnail`, `info/default/0`).
    #[must_use]
    pub fn mob_portrait(
        &mut self,
        document_path: &Path,
        root: &WzNode,
        image: &WzImage,
    ) -> Option<IconImage> {
        self.icon_at(
            document_path,
            root,
            image,
            &[
                "stand/0",
                "move/0",
                "fly/0",
                "info/thumbnail",
                "info/default/0",
            ],
        )
    }

    /// NPC 그림 — 원본 `Npc.Default` 순서(`info/default`, `stand/0`, `move/0`, `fly/0`).
    #[must_use]
    pub fn npc_portrait(
        &mut self,
        document_path: &Path,
        root: &WzNode,
        image: &WzImage,
    ) -> Option<IconImage> {
        self.icon_at(
            document_path,
            root,
            image,
            &["info/default", "stand/0", "move/0", "fly/0"],
        )
    }

    /// `Item/ItemOption.img`에서 잠재 옵션을 읽는다.
    #[must_use]
    pub fn potential(&mut self, option: OptionRef, gear_req_level: i32) -> Option<Potential> {
        let level = if option.level > 0 {
            option.level
        } else {
            Potential::level_for_req_level(gear_req_level)
        };
        self.options
            .potential(self.data_root.as_deref(), option.option, level)
    }

    /// 몹/NPC 등장 위치(맵 ID, 맵 이름).
    #[must_use]
    pub fn mob_locations(&mut self, mob_id: i32) -> Vec<(i32, Option<String>)> {
        let maps = self
            .locations
            .mob_locations(self.data_root.as_deref(), mob_id);
        self.map_names(maps)
    }

    /// NPC 등장 위치.
    #[must_use]
    pub fn npc_locations(&mut self, npc_id: i32) -> Vec<(i32, Option<String>)> {
        let maps = self
            .locations
            .npc_locations(self.data_root.as_deref(), npc_id);
        self.map_names(maps)
    }

    fn map_names(&self, maps: Vec<i32>) -> Vec<(i32, Option<String>)> {
        maps.into_iter()
            .map(|map_id| {
                let name = self
                    .linker
                    .get(wcr_core::string_linker::StringTable::Map, map_id)
                    .map(|entry| entry.name.clone());
                (map_id, name)
            })
            .collect()
    }

    /// 폰트를 한 번만 찾는다.
    pub fn ensure_font(&mut self) {
        if self.font_checked {
            return;
        }
        self.font_checked = true;
        match crate::fonts::read_korean_font() {
            Some((path, bytes)) => match AbGlyphSource::from_bytes(bytes) {
                Ok(glyphs) => self.glyphs = Some(glyphs),
                Err(error) => {
                    self.font_error = Some(format!("{}: {error}", path.display()));
                }
            },
            None => {
                self.font_error = Some(
                    "시스템에 한글 폰트가 없다 — 글자가 네모로 보인다(WCR_KOREAN_FONT로 지정 가능)"
                        .to_owned(),
                );
            }
        }
    }

    /// `_outlink` 아이콘 해석 실패 이유(진단).
    #[must_use]
    pub fn icon_error(&self) -> Option<&str> {
        self.linked_canvas.last_error.as_deref()
    }

    /// 카드를 그려 미리보기를 만든다.
    ///
    /// # Errors
    ///
    /// 그림 인코드·텍스처 업로드가 실패하면 메시지.
    pub fn build_preview(
        &mut self,
        ctx: &egui::Context,
        key: &str,
        kind: CharaSimKind,
        card: TooltipCard,
        title: String,
    ) -> Result<(), String> {
        let options = PaintOptions::for_card(&card);
        let image = paint_card(&card, self.glyph(), &options);
        let color = egui::ColorImage::from_rgba_unmultiplied(
            [image.width as usize, image.height as usize],
            &image.pixels,
        );
        let handle = ctx.load_texture(
            format!("{TEXTURE_PREFIX}{key}"),
            color,
            egui::TextureOptions::NEAREST,
        );
        self.preview = Some(CharaSimPreview {
            key: key.to_owned(),
            handle,
            width: image.width,
            height: image.height,
            kind,
            title,
            image,
            plain: card.plain_text(),
        });
        self.cache_key = Some(key.to_owned());
        self.error = None;
        Ok(())
    }

    /// 현재 글리프 소스(한글 폰트 또는 스텁).
    #[must_use]
    pub fn glyph(&self) -> &dyn GlyphSource {
        match &self.glyphs {
            Some(glyphs) => glyphs,
            None => &StubGlyphSource,
        }
    }

    /// 미리보기를 저장할 PNG 파일 이름.
    #[must_use]
    pub fn png_name(preview: &CharaSimPreview) -> String {
        let stem: String = preview
            .title
            .chars()
            .map(|ch| if ch.is_alphanumeric() { ch } else { '_' })
            .collect();
        let stem = stem.trim_matches('_');
        if stem.is_empty() {
            "tooltip".to_owned()
        } else {
            format!("{stem}.png")
        }
    }
}
