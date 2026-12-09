//! CharaSim 탭 상태 — 툴팁 카드 미리보기·PNG 저장 (CHR-10).
//!
//! 선택한 노드가 **무엇인지**는 파일 이름과 트리 위치로 판단한다([`detect_area`]).
//! ID 대역만 보면 `Item.wz` 안의 `01002000.img`(픽스처)처럼 실제로 없는 조합에서도 장비로
//! 잘못 읽히므로, 배포 폴더 구조(`Character/`, `Item/`, `Mob/`, `Npc/`, `Skill/`, `Etc/SetItemInfo.img`)를
//! 먼저 본다. 판단이 서지 않으면 카드를 만들지 않는다.
//!
//! # 실제 배포 구조 (`C:\NEXON\MAPLE\DATA`, 2026-12-04 사용자 제공)
//!
//! ```text
//! DATA/String/String.wz                         이름 사전 (분류 폴더 없음)
//! DATA/Character/<분류>/<분류>.wz + _Canvas/     장비 (Cap, Weapon, …)
//! DATA/Item/<분류>/<분류>.wz + _Canvas/          아이템 (Cash, Consume, Etc, Install, Pet, Special)
//! DATA/Item/Item.wz                             ItemOption.img (잠재 옵션 정본)
//! DATA/Mob/Mob.wz + _Canvas/                    몹 (Packs/Mob_*.ms 배포본도 있다)
//! DATA/Npc/Npc.wz + _Canvas/                    NPC
//! DATA/Skill/Skill.wz + _Canvas/                스킬 (Packs/Skill_*.ms 배포본도 있다)
//! DATA/Etc/Etc.wz                               SetItemInfo.img (세트), MobLocation/NpcLocation.img
//! ```
//!
//! `_outlink`는 `Set/분류/_Canvas/<이미지>/<경로>` 형태이고, `Set`은 `DATA` 바로 아래 폴더다.
//! 그래서 문서 폴더만 보지 않고 **DATA 루트**([`find_data_root`])를 찾아 해석한다.
//!
//! # 문자열 사전
//!
//! 문서에서 위로 올라가며 `String.wz`·`String/String.wz`를 찾는다(`DATA/Character/Cap/Cap.wz` →
//! `DATA/String/String.wz`). 실제 121,570개라 **워커 스레드**가 읽는다.
//!
//! # 폰트
//!
//! `ab_glyph`로 시스템 한글 폰트를 쓰고, 없으면 네모 글리프 스텁으로 그리되 탭에 경고를 띄운다.

use std::path::{Path, PathBuf};
use std::sync::mpsc::{Receiver, TryRecvError};

mod area;
pub(crate) mod build;
pub mod compare;
pub(crate) mod resources;

pub use area::{
    classify, classify_in_area, detect_area, detect_area_with_path, find_model_root, model_name,
    resolve_model_root,
};
pub(crate) use build::build_card;
pub use compare::{Snapshot, SnapshotModel, compare_kind, diff as compare_diff, snapshot};

/// 선택 노드의 카드 종류(문서 제목·트리 첫 폴더·이미지 이름).
///
/// CharaSim 탭과 EasyComparer·카탈로그가 같은 판단을 쓰도록 한 곳에 둔다.
#[must_use]
pub fn area_of(document: &crate::Document, path: &crate::path::NodePath) -> Option<CharaSimKind> {
    let root_name = path.steps().next().map(|step| step.name.clone());
    let image_name = document
        .image_ancestor(path)
        .and_then(|(image_path, _)| document.node(&image_path).map(|node| node.name.clone()));
    let inner_path = path
        .steps()
        .map(|step| step.name.as_str())
        .collect::<Vec<_>>()
        .join("/");
    detect_area_with_path(
        document.title(),
        root_name.as_deref(),
        &inner_path,
        image_name.as_deref(),
    )
}
use resources::{
    LinkedCanvasCache, LocationTables, OptionImages, canvas_in, decode_canvas_icon, link_value,
};
use wcr_core::chara::Potential;
use wcr_core::chara::potential::OptionRef;
use wcr_core::chara::tooltip::{IconImage, TooltipCard};
use wcr_core::string_linker::{SourceArea, StringLinker};
use wcr_render::tooltip::{
    AbGlyphSource, FrameStyle, GlyphSource, PaintOptions, Rgba8Image, StubGlyphSource, paint_card,
};
use wcr_wz::{LoadOptions, WzImage, WzNode, WzPackage, WzValue};

/// 미리보기 텍스처 이름 접두사.
const TEXTURE_PREFIX: &str = "wcr-charsim-";

/// 카드 종류.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CharaSimKind {
    /// 장비.
    Gear,
    /// 아이템(비장비).
    Item,
    /// 스킬.
    Skill,
    /// 몹.
    Mob,
    /// NPC.
    Npc,
    /// 세트 아이템.
    SetItem,
    /// 업적(`Etc/Achievement/AchievementData/<ID>.img`).
    Achievement,
    /// 퀘스트(`Quest/QuestData/<ID>.img`, `Quest/QuestInfo.img/<ID>`).
    Quest,
    /// 맵(`Map/Map/MapN/<9자리>.img`).
    Map,
    /// 리액터(`Reactor/<ID>.img`).
    Reactor,
    /// 모프(`Morph/<4자리>.img`).
    Morph,
    /// 레시피(`Skill/Recipe_<ID>.img/<레시피ID>`).
    Recipe,
    /// 패밀리어(`Character/Familiar/<ID>.img`).
    Familiar,
    /// 캐시 패키지(`Item/Cash/*.img/<ID>`의 `info` 없는 패키지 노드).
    CashPackage,
    /// 데미지 스킨(`Etc/DamageSkin.img/<ID>`, `Effect/DamageSkin.img/<ID>`).
    DamageSkin,
    /// 전용 장비(`Etc/ExclusiveEquip.img/<ID>`).
    ExclusiveEquip,
}

impl CharaSimKind {
    /// 화면 표시 이름.
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::Gear => "장비",
            Self::Item => "아이템",
            Self::Skill => "스킬",
            Self::Mob => "몹",
            Self::Npc => "NPC",
            Self::SetItem => "세트",
            Self::Achievement => "업적",
            Self::Quest => "퀘스트",
            Self::Map => "맵",
            Self::Reactor => "리액터",
            Self::Morph => "모프",
            Self::Recipe => "레시피",
            Self::Familiar => "패밀리어",
            Self::CashPackage => "캐시 패키지",
            Self::DamageSkin => "데미지 스킨",
            Self::ExclusiveEquip => "전용 장비",
        }
    }
}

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
    /// 문자열 사전이 바뀌거나 비워질 때마다 증가(카탈로그 무효화용).
    linker_rev: u64,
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
    /// 미리보기를 만든 노드 키(같은 선택에서 다시 그리지 않는다).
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
    /// 스킬 카드에 쓸 현재 레벨.
    pub skill_level: i32,
    /// 사용자가 레벨을 **직접** 골랐는가(고르기 전에는 1레벨 카드를 보여 준다).
    ///
    /// 레벨 0도 고를 수 있어야 하지만(교차 리뷰 결함), 처음 스킬을 열었을 때 0레벨 카드만
    /// 보이면 쓸모가 없다. 그래서 "아직 고르지 않았음"과 "0을 골랐음"을 나눈다.
    pub skill_level_chosen: bool,
    /// 마지막으로 본 스킬 ID(다른 스킬로 옮기면 레벨 선택을 초기화한다).
    pub last_skill_id: Option<i32>,
    /// 지금 카드의 스킬 최대 레벨(레벨 입력 범위).
    pub skill_max: i32,
    /// 마지막 스킬 카드가 푼 `#[스킬ID]속성` 참조 수(진단 — 화면·테스트가 확인한다).
    pub cross_refs: usize,
    /// 퀘스트 카드의 상태(원본 `QuestTooltipRenderer.DefaultState`, 기본 0=시작 가능).
    pub quest_state: wcr_core::chara::tooltip::QuestState,
}

impl CharaSimState {
    /// 같은 선택이면 다시 그리지 않는다.
    #[must_use]
    pub fn cache_key(&self) -> Option<&str> {
        self.cache_key.as_deref()
    }

    /// 현재 문자열 사전 세대(변경 감지용).
    #[must_use]
    pub const fn linker_rev(&self) -> u64 {
        self.linker_rev
    }

    /// 문자열 사전을 백그라운드에서 읽는 중인가.
    #[must_use]
    pub fn is_linker_loading(&self) -> bool {
        matches!(self.linker_load, LinkerLoad::Loading(_))
    }

    /// 문서 전환 시 폰트 캐시(`glyphs`·`font_checked`·`font_error`)만 유지하고 나머지를 초기화한다.
    pub fn reset_for_document(&mut self) {
        let glyphs = self.glyphs.take();
        let font_error = self.font_error.take();
        let font_checked = self.font_checked;
        let next_rev = self.linker_rev.wrapping_add(1);
        *self = Self {
            glyphs,
            font_error,
            font_checked,
            linker_rev: next_rev,
            ..Self::default()
        };
    }

    /// 이 선택은 다시 보지 않는다(카드가 없는 문서·실패한 노드).
    pub fn remember(&mut self, key: &str) {
        self.cache_key = Some(key.to_owned());
    }

    /// 실패 이유를 남기고 같은 선택을 반복하지 않는다.
    pub fn set_error(&mut self, key: &str, error: String) {
        self.error = Some(error);
        self.preview = None;
        self.cache_key = Some(key.to_owned());
    }

    /// 다음 프레임에 다시 그리게 한다(레벨 변경 등).
    pub fn invalidate(&mut self) {
        self.cache_key = None;
    }

    /// 미리보기를 비운다.
    pub fn clear(&mut self) {
        self.preview = None;
        self.error = None;
        self.cache_key = None;
        self.cross_refs = 0;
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
    }

    /// 문서 경로에 맞는 `String.wz`를 **워커 스레드에서** 읽기 시작한다(한 번만).
    pub fn ensure_linker(&mut self, document_path: &Path) {
        if self.linker_for.as_deref() == Some(document_path) {
            return;
        }
        self.linker.clear();
        self.linker_rev = self.linker_rev.wrapping_add(1);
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
                self.linker_rev = self.linker_rev.wrapping_add(1);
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
        let node = root.find_path(key)?;
        self.resolve_canvas(document_path, image, node, key)
    }

    /// 캔버스 노드를 `_outlink` → `_inlink` 순으로 풀어 픽셀로 만든다.
    ///
    /// `_inlink` 경로는 **이미지 루트** 기준이다(모델 루트가 아니다) — 분류 이미지 안의
    /// 아이템·스킬처럼 모델 루트가 안쪽으로 들어가 있으면 모델 루트에서 찾다 실패했다.
    fn resolve_canvas(
        &mut self,
        document_path: &Path,
        image: &WzImage,
        node: &WzNode,
        path: &str,
    ) -> Option<IconImage> {
        if let Some(target) = link_value(node, "_outlink") {
            return self.linked_canvas.icon(document_path, &target);
        }
        if let Some(target) = link_value(node, "_inlink") {
            let linked = image.root.find_path(&target)?;
            // `_inlink` → `_outlink` 연쇄도 따라간다(예전에는 여기서 끝났다).
            if let Some(outlink) = link_value(linked, "_outlink") {
                return self.linked_canvas.icon(document_path, &outlink);
            }
            if let Some(inlink) = link_value(linked, "_inlink") {
                let again = image.root.find_path(&inlink)?;
                if let WzValue::Canvas(canvas) = &again.value {
                    return decode_canvas_icon(image, canvas, &inlink);
                }
                return None;
            }
            let WzValue::Canvas(canvas) = &linked.value else {
                return None;
            };
            return decode_canvas_icon(image, canvas, &target);
        }
        let WzValue::Canvas(canvas) = &node.value else {
            return None;
        };
        decode_canvas_icon(image, canvas, path)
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

    /// 폰트를 이미 확인했는가(진단 — 탭이 `ensure_font`를 먼저 부르는지 테스트가 본다).
    #[must_use]
    pub const fn font_checked(&self) -> bool {
        self.font_checked
    }

    /// 폰트를 한 번만 찾는다(성공한 글리프 소스는 문서 전환 후에도 캐시로 재사용).
    pub fn ensure_font(&mut self) {
        if self.font_checked {
            return;
        }
        self.font_checked = true;
        if let Some(cached) = cached_korean_glyphs() {
            match cached {
                Ok(glyphs) => {
                    self.glyphs = Some(glyphs);
                    self.font_error = None;
                }
                Err(error) => {
                    self.font_error = Some(error);
                }
            }
            return;
        }
        let outcome = match crate::fonts::load_first_korean_font(|_path, bytes, index| {
            AbGlyphSource::from_bytes_and_index(bytes, index)
        }) {
            Ok((_path, glyphs)) => {
                self.glyphs = Some(glyphs.clone());
                self.font_error = None;
                Ok(glyphs)
            }
            Err(Some(error)) => {
                self.font_error = Some(error.clone());
                Err(error)
            }
            Err(None) => {
                let message =
                    "시스템에 한글 폰트가 없다 — 글자가 네모로 보인다(WCR_KOREAN_FONT로 지정 가능)"
                        .to_owned();
                self.font_error = Some(message.clone());
                Err(message)
            }
        };
        store_cached_korean_glyphs(outcome);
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
        grade: Option<wcr_core::chara::GearGrade>,
        card: TooltipCard,
        title: String,
    ) -> Result<(), String> {
        // 등급별 테두리(원본 `GearItemBorderPen*`) — ADR 0014 D6.
        let mut options = PaintOptions::default();
        if let Some(grade) = grade {
            options.frame = FrameStyle::for_grade(grade);
        }
        let image = paint_card(&card, self.glyph(), &options);
        // `egui::ColorImage::from_rgba_unmultiplied`는 길이가 `width*height*4`가 아니면
        // 내부 `assert_eq!`로 **패닉**한다. 페인터가 폭·높이를 맞춘 이미지만 내지만, 여기서도
        // 확인해 두어 미리보기 쪽이 그 약속을 믿고 넘어가지 않게 한다.
        let expected = (image.width as usize)
            .checked_mul(image.height as usize)
            .and_then(|pixels| pixels.checked_mul(4));
        if image.width == 0 || image.height == 0 || expected != Some(image.pixels.len()) {
            return Err(format!(
                "툴팁 이미지를 만들지 못했다: {}×{} (필요 {:?}바이트, 실제 {}바이트)",
                image.width,
                image.height,
                expected,
                image.pixels.len()
            ));
        }
        // `Rgba8Image::blend`는 스트레이트 알파(PNG·map.rs와 동일)를 저장하므로 그대로 올린다.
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
    ///
    /// 이름 규칙은 `export_path` 모듈 한 곳에 있다(사운드·카드·맵·검색 결과와 같다).
    #[must_use]
    pub fn png_name(preview: &CharaSimPreview) -> String {
        let stem = crate::export_path::sanitize_file_stem(&preview.title, "tooltip");
        format!("{stem}.png")
    }
}

type FontCacheEntry = (Option<std::ffi::OsString>, Result<AbGlyphSource, String>);

fn font_cache() -> &'static std::sync::Mutex<Option<FontCacheEntry>> {
    static CACHE: std::sync::OnceLock<std::sync::Mutex<Option<FontCacheEntry>>> =
        std::sync::OnceLock::new();
    CACHE.get_or_init(|| std::sync::Mutex::new(None))
}

fn cached_korean_glyphs() -> Option<Result<AbGlyphSource, String>> {
    let key = std::env::var_os("WCR_KOREAN_FONT");
    let guard = font_cache().lock().ok()?;
    let (cached_key, result) = guard.as_ref()?;
    (cached_key == &key).then(|| result.clone())
}

fn store_cached_korean_glyphs(result: Result<AbGlyphSource, String>) {
    let key = std::env::var_os("WCR_KOREAN_FONT");
    if let Ok(mut guard) = font_cache().lock() {
        *guard = Some((key, result));
    }
}

/// 문서 경로에서 `DATA` 루트를 찾는다.
///
/// 표지: `String/String.wz`가 있거나, `Character/`·`Item/`·`Mob/` 폴더가 함께 있다.
/// `DATA/Character/Cap/Cap.wz`에서 위로 두 번이면 `DATA`, `DATA/Packs/Mob_00000.ms`에서 한 번이면 `DATA`.
#[must_use]
pub fn find_data_root(document_path: &Path) -> Option<PathBuf> {
    let mut folder = if document_path.is_dir() {
        document_path.to_path_buf()
    } else {
        document_path.parent()?.to_path_buf()
    };
    for _ in 0..=DATA_ROOT_SEARCH_DEPTH {
        let has_string = folder.join("String").join("String.wz").is_file();
        let has_sets = folder.join("Character").is_dir()
            && folder.join("Item").is_dir()
            && (folder.join("Mob").is_dir() || folder.join("String").is_dir());
        if has_string || has_sets {
            return Some(folder);
        }
        match folder.parent() {
            Some(parent) => folder = parent.to_path_buf(),
            None => break,
        }
    }
    None
}

/// `DATA` 루트를 찾을 때 올라가 보는 상위 폴더 수.
const DATA_ROOT_SEARCH_DEPTH: usize = 5;

/// `String.wz` 후보 경로(우선순위 순).
///
/// 문서 옆에서 시작해 **위로 세 단계**까지 본다. 배포 세트는 `Character/Cap/Cap.wz`처럼 분류마다
/// 폴더가 갈리고 `String.wz`는 루트의 `String/`에 있으므로, 옆 폴더만 보면 이름이 전부 `(null)`이 된다.
#[must_use]
pub fn string_candidates(document_path: &Path) -> Vec<PathBuf> {
    // 폴더 문서(`DATA` 자체)를 열었으면 그 안의 `String/String.wz`도 후보이다
    // (예전에는 부모부터 봐서 `DATA/String/String.wz`를 건너뛰었다).
    // 디스크에 없는 경로(테스트)도 확장자가 없으면 폴더로 본다.
    let is_folder = document_path.is_dir() || document_path.extension().is_none();
    let mut folder = if is_folder {
        document_path.to_path_buf()
    } else {
        match document_path.parent() {
            Some(parent) => parent.to_path_buf(),
            None => return Vec::new(),
        }
    };
    let mut out = Vec::new();
    for _ in 0..=STRING_SEARCH_DEPTH {
        out.push(folder.join("String.wz"));
        out.push(folder.join("String").join("String.wz"));
        match folder.parent() {
            Some(parent) => folder = parent.to_path_buf(),
            None => break,
        }
    }
    out
}

/// `String.wz`를 찾을 때 올라가 보는 상위 폴더 수.
const STRING_SEARCH_DEPTH: usize = 3;

/// 문서 옆에서 `String.wz`를 찾는다.
#[must_use]
pub fn find_string_wz(document_path: &Path) -> Option<PathBuf> {
    string_candidates(document_path)
        .into_iter()
        .find(|candidate| candidate.is_file())
}

/// `String.wz`의 모든 이미지를 사전에 넣는다(원본 `StringLinker.Load(stringNode, …)`).
///
/// # Errors
///
/// 패키지를 열지 못하면 메시지. 이미지 하나가 깨져도 나머지는 계속 넣는다(오류는 건너뛴다).
pub fn load_string_wz(path: &Path, linker: &mut StringLinker) -> Result<usize, String> {
    load_string_wz_cancellable(path, linker, &std::sync::atomic::AtomicBool::new(false))
}

/// `String.wz`를 로드하면서 중간에 취소 요청이 들어오면 즉시 멈춘다.
///
/// # Errors
///
/// 패키지 열기에 실패하면 메시지.
pub fn load_string_wz_cancellable(
    path: &Path,
    linker: &mut StringLinker,
    cancel: &std::sync::atomic::AtomicBool,
) -> Result<usize, String> {
    if cancel.load(std::sync::atomic::Ordering::Relaxed) {
        return Ok(0);
    }
    let package = WzPackage::open_with(
        path,
        LoadOptions {
            use_base_wz: true,
            auto_detect_ext_files: true,
            use_split_wz: true,
        },
    )
    .map_err(|error| format!("{}: {error}", path.display()))?;

    let mut count = 0;
    for node in &package.root.children {
        if cancel.load(std::sync::atomic::Ordering::Relaxed) {
            break;
        }
        if !matches!(node.value, WzValue::Image(_)) {
            continue;
        }
        let Ok(image) = package.open_image(node) else {
            continue;
        };
        count += linker.load_image(SourceArea::String, &node.name, &image.root, false);
    }
    Ok(count)
}

/// `info/iconRaw` → 카드 아이콘(직접 캔버스일 때만).
#[must_use]
pub fn icon_from(root: &WzNode, path: &str, image: &WzImage) -> Option<IconImage> {
    canvas_in(image, root, path)
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use wcr_wz::WzNode;

    use super::area::matches_node;
    use super::resources::{canvas_package_candidates, outlink_is_unsafe};
    use super::{
        CharaSimKind, classify, classify_in_area, detect_area, detect_area_with_path,
        find_data_root, find_model_root, find_string_wz, model_name, resolve_model_root,
        string_candidates,
    };

    #[test]
    fn classifies_gear_and_items() {
        assert_eq!(
            classify("01002000.img"),
            Some((CharaSimKind::Gear, 1_002_000))
        );
        assert_eq!(
            classify("02000000.img"),
            Some((CharaSimKind::Item, 2_000_000))
        );
        assert_eq!(classify("Mob.img"), None);
        assert_eq!(classify("info"), None);
    }

    #[test]
    fn area_comes_from_the_set_folder_not_the_id() {
        assert_eq!(
            detect_area("Cap.wz", Some("Cap"), Some("01002000.img")),
            Some(CharaSimKind::Gear)
        );
        assert_eq!(
            detect_area("Mob_00000.ms", Some("Mob"), Some("0100000.img")),
            Some(CharaSimKind::Mob)
        );
        assert_eq!(
            detect_area("Etc.wz", Some("Etc"), Some("SetItemInfo.img")),
            Some(CharaSimKind::SetItem)
        );
        assert_eq!(
            detect_area("Skill_00000.ms", Some("Skill"), None),
            Some(CharaSimKind::Skill)
        );
        // 실제 배포본은 분류 폴더마다 문서가 갈린다(`Character/Cap/Cap.wz`).
        assert_eq!(
            detect_area("Weapon.wz", Some("01000000.img"), None),
            Some(CharaSimKind::Gear)
        );
        assert_eq!(detect_area("UI.wz", Some("UI"), None), None);
    }

    /// CHR-06: 폴더 이름이 경로 안쪽에만 있어도 종류를 잡는다(이슈 #31).
    #[test]
    fn chr06_sets_are_detected_by_path_and_image_name() {
        assert_eq!(
            detect_area_with_path(
                "Etc.wz",
                Some("Achievement"),
                "Achievement/AchievementData/1234.img",
                Some("1234.img")
            ),
            Some(CharaSimKind::Achievement)
        );
        assert_eq!(
            detect_area_with_path("QuestData.wz", None, "1000.img", Some("1000.img")),
            Some(CharaSimKind::Quest)
        );
        assert_eq!(
            detect_area_with_path(
                "Quest.wz",
                Some("Quest"),
                "QuestInfo.img/1000",
                Some("QuestInfo.img")
            ),
            Some(CharaSimKind::Quest)
        );
        assert_eq!(
            detect_area_with_path("Morph.wz", Some("Morph"), "0001.img", Some("0001.img")),
            Some(CharaSimKind::Morph)
        );
        assert_eq!(
            detect_area_with_path("Reactor.wz", Some("Reactor"), "1000.img", None),
            Some(CharaSimKind::Reactor)
        );
        assert_eq!(
            detect_area_with_path(
                "Skill.wz",
                Some("Recipe"),
                "Recipe_12345.img/12345",
                Some("Recipe_12345.img")
            ),
            Some(CharaSimKind::Recipe)
        );
        assert_eq!(
            detect_area_with_path(
                "Etc.wz",
                Some("Etc"),
                "DamageSkin.img/1000",
                Some("DamageSkin.img")
            ),
            Some(CharaSimKind::DamageSkin)
        );
        assert_eq!(
            detect_area_with_path(
                "Etc.wz",
                Some("Etc"),
                "ExclusiveEquip.img/0",
                Some("ExclusiveEquip.img")
            ),
            Some(CharaSimKind::ExclusiveEquip)
        );
        // 항목 속성 이름(`spec/morph`)은 세트 이름이 아니다.
        assert_eq!(
            detect_area_with_path(
                "Consume.wz",
                Some("Item"),
                "0200.img/02000000/spec/morph/0",
                Some("0200.img")
            ),
            Some(CharaSimKind::Item)
        );
    }

    /// `String.wz`는 이름 사전이다 — 루트가 `Mob.img`여도 몹 카드·오류 배너를 만들지 않는다.
    #[test]
    fn string_dictionary_has_no_card() {
        assert_eq!(
            detect_area("String.wz", Some("Mob.img"), Some("Mob.img")),
            None
        );
        assert_eq!(detect_area("String.wz", None, None), None);
        // 경로 판별이 `String.wz/QuestInfo.img`를 퀼스트로 먼저 집지 않는다.
        assert_eq!(
            detect_area_with_path(
                "String.wz",
                Some("String"),
                "QuestInfo.img/1000",
                Some("QuestInfo.img")
            ),
            None
        );
    }

    /// `DATA/Etc/Achievement/…`·`DATA/Character/Familiar/…`처럼 세트 폴더가 경로에 끼여도
    /// 종류를 잡고, `MAPLE`·`MapleStory` 폴더를 지도로 오판하지 않는다.
    #[test]
    fn set_folders_and_install_folders_are_handled() {
        assert_eq!(
            detect_area_with_path(
                "DATA",
                Some("Etc"),
                "Etc/Achievement/AchievementData/1234.img",
                Some("1234.img")
            ),
            Some(CharaSimKind::Achievement)
        );
        assert_eq!(
            detect_area_with_path(
                "DATA",
                Some("Character"),
                "Character/Familiar/1000.img",
                Some("1000.img")
            ),
            Some(CharaSimKind::Familiar)
        );
        assert_eq!(detect_area("MapleStory", None, None), None);
        assert_eq!(detect_area("MAPLE", None, None), None);
        assert_eq!(detect_area("Map.wz", None, None), Some(CharaSimKind::Map));
    }

    /// 문서 이름은 대소문자·분할 접미사를 가리지 않는다(`CAP.WZ`, `Cap_000.wz`).
    #[test]
    fn document_names_are_case_and_split_insensitive() {
        assert_eq!(detect_area("CAP.WZ", None, None), Some(CharaSimKind::Gear));
        assert_eq!(
            detect_area("Cap_000.wz", None, None),
            Some(CharaSimKind::Gear)
        );
        assert_eq!(
            detect_area("Mob_00000.WZ", None, None),
            Some(CharaSimKind::Mob)
        );
        assert_eq!(
            detect_area("Skill_00000.wz", None, None),
            Some(CharaSimKind::Skill)
        );
    }

    #[test]
    fn item_area_still_recognises_gear_fixtures() {
        assert_eq!(
            classify_in_area(CharaSimKind::Item, "01002000.img"),
            Some((CharaSimKind::Gear, 1_002_000))
        );
        assert_eq!(
            classify_in_area(CharaSimKind::Item, "02000000.img"),
            Some((CharaSimKind::Item, 2_000_000))
        );
        assert!(classify_in_area(CharaSimKind::Gear, "02000000.img").is_none());
    }

    /// 선택한 하위 노드에서 모델 이름을 찾는다(`…/01002000.img/info` → `01002000.img`).
    #[test]
    fn model_name_walks_up_to_the_numeric_component() {
        assert_eq!(
            model_name("Commodity.img", "01002000.img/info/price"),
            "01002000.img"
        );
        assert_eq!(model_name("Commodity.img", "info/price"), "Commodity.img");
        assert_eq!(model_name("SetItemInfo.img", "1000/Effect/0"), "0");
    }

    /// `Item.wz`의 장비 픽스처는 선택이 `info`여도 장비로 확정된다.
    #[test]
    fn fixture_child_node_is_classified_by_the_model_name() {
        let image_name = "01002000.img";
        let inner = "info";
        let model = model_name(image_name, inner);
        assert_eq!(
            classify_in_area(CharaSimKind::Item, &model),
            Some((CharaSimKind::Gear, 1_002_000))
        );
    }

    /// `info` 없이 `icon`만 있는 노드는 장비가 아니다(`Gear::from_node`가 거부한다).
    #[test]
    fn gear_requires_info() {
        let mut node = WzNode::directory("01002000.img");
        node.push(WzNode::int("icon", 1));
        assert!(!matches_node(CharaSimKind::Gear, &node));
        node.push(WzNode::directory("info"));
        assert!(matches_node(CharaSimKind::Gear, &node));
    }

    /// `Etc.wz/Commodity.img`의 가격 항목은 아이템이 아니다(빈 아이템 카드를 만들지 않는다).
    #[test]
    fn commodity_entry_is_not_an_item() {
        let mut commodity = WzNode::directory("Commodity.img");
        let mut entry = WzNode::directory("10000000");
        entry.push(WzNode::int("price", 1000));
        commodity.push(entry.clone());
        assert!(!matches_node(CharaSimKind::Item, &entry));
        assert!(
            find_model_root(CharaSimKind::Item, &commodity, "Commodity.img", "10000000").is_none()
        );
        // 실제 아이템(`info`가 있는 노드)은 그대로 찾는다.
        let mut item = WzNode::directory("02000000");
        item.push(WzNode::directory("info"));
        assert!(matches_node(CharaSimKind::Item, &item));
    }

    /// `-1` 세트 ID와 `setItemName` 없는 세트도 모델로 찾는다.
    #[test]
    fn set_item_accepts_negative_ids_without_a_name() {
        let mut image = WzNode::directory("SetItemInfo.img");
        let mut set = WzNode::directory("-1");
        set.push(WzNode::directory("Effect"));
        image.push(set);
        assert!(matches_node(CharaSimKind::SetItem, &image.children[0]));
        assert_eq!(
            find_model_root(
                CharaSimKind::SetItem,
                &image,
                "SetItemInfo.img",
                "-1/Effect/0"
            ),
            Some(("-1".to_owned(), -1))
        );
    }

    /// `SetItemInfo.img/1000/Effect/2` 같은 숫자 하위 노드는 세트 루트가 아니다(교차 리뷰 재현).
    #[test]
    fn set_item_numeric_descendants_are_not_set_roots() {
        let mut image = WzNode::directory("SetItemInfo.img");
        let mut set = WzNode::directory("1000");
        let mut effect = WzNode::directory("Effect");
        let mut second = WzNode::directory("2");
        second.push(WzNode::int("incSTR", 5));
        effect.push(second);
        set.push(effect);
        image.push(set);

        assert!(matches_node(CharaSimKind::SetItem, &image.children[0]));
        assert!(
            !matches_node(
                CharaSimKind::SetItem,
                image.find_path("1000/Effect/2").expect("효과 노드")
            ),
            "효과 노드를 세트로 받았다"
        );
        assert_eq!(
            find_model_root(
                CharaSimKind::SetItem,
                &image,
                "SetItemInfo.img",
                "1000/Effect/2"
            ),
            Some(("1000".to_owned(), 1_000))
        );
    }

    /// `Item.wz`의 장비 픽스처는 선택이 `info/option/0`처럼 깊어도 장비로 확정된다.
    #[test]
    fn deep_selection_inside_a_gear_fixture_classifies_as_gear() {
        let mut image = WzNode::directory("01002000.img");
        let mut info = WzNode::directory("info");
        let mut option = WzNode::directory("option");
        option.push(WzNode::int("0", 40_300_000));
        info.push(option);
        image.push(info);
        // 예전 분류는 `model_name`의 `"0"`에 걸려 실패하고 `info`만 보고 아이템 루트를 골랐다.
        assert_eq!(model_name("01002000.img", "info/option/0"), "0");
        assert_eq!(
            resolve_model_root(CharaSimKind::Item, &image, "01002000.img", "info/option/0"),
            Some((CharaSimKind::Gear, String::new(), 1_002_000))
        );
        // 이미지 루트를 골라도, 한 단계 안쪽(`info`)을 골라도 장비다.
        for inner in ["", "info"] {
            assert_eq!(
                resolve_model_root(CharaSimKind::Item, &image, "01002000.img", inner),
                Some((CharaSimKind::Gear, String::new(), 1_002_000)),
                "안쪽 '{inner}'"
            );
        }
    }

    /// Windows 구분자가 섞인 `_outlink`도 DATA 루트 밖을 가리키지 않는다(교차 리뷰 재현).
    #[test]
    fn outlink_rejects_backslash_parent_traversal() {
        assert!(outlink_is_unsafe(
            "Character/../Secret/_Canvas/x.img/info/icon"
        ));
        assert!(
            outlink_is_unsafe("Character/..\\..\\outside/_Canvas/x.img/info/icon"),
            "역슬래시 `..`가 통과했다"
        );
        assert!(outlink_is_unsafe(
            "C:\\NEXON\\Character/_Canvas/x.img/info/icon"
        ));
        assert!(outlink_is_unsafe("Character/./Cap/_Canvas/x.img/info/icon"));
        assert!(!outlink_is_unsafe(
            "Character/Cap/_Canvas/01002002.img/info/iconRaw"
        ));
    }

    #[test]
    fn string_candidates_are_ordered() {
        let candidates = string_candidates(Path::new("/data/Item/Item.wz"));
        assert_eq!(candidates[0], Path::new("/data/Item/String.wz"));
        assert_eq!(candidates[1], Path::new("/data/Item/String/String.wz"));
        assert_eq!(candidates[2], Path::new("/data/String.wz"));
        assert_eq!(candidates[3], Path::new("/data/String/String.wz"));
    }

    #[test]
    fn string_candidates_walk_up_for_category_sets() {
        // 실제 배포 모양: `DATA/Character/Cap/Cap.wz`의 이름은 `DATA/String/String.wz`에 있다.
        let candidates = string_candidates(Path::new("/root/Data/Character/Cap/Cap.wz"));
        assert!(
            candidates.contains(&Path::new("/root/Data/String/String.wz").to_path_buf()),
            "상위 폴더의 String/String.wz를 보지 않는다: {candidates:?}"
        );
    }

    /// 폴더 문서(`DATA`)를 열면 `DATA/String/String.wz`가 첫 후보이다.
    #[test]
    fn string_candidates_include_the_folder_document_itself() {
        let candidates = string_candidates(Path::new("/root/Data"));
        assert!(
            candidates.contains(&Path::new("/root/Data/String/String.wz").to_path_buf()),
            "폴더 문서의 String/String.wz를 보지 않는다: {candidates:?}"
        );
        assert_eq!(
            candidates[1],
            Path::new("/root/Data/String/String.wz").to_path_buf()
        );
    }

    #[test]
    fn missing_string_wz_is_none() {
        assert!(find_string_wz(Path::new("/no/such/folder/Item.wz")).is_none());
    }

    #[test]
    fn data_root_is_found_from_nested_sets() {
        let temp = std::env::temp_dir().join(format!("wcr-data-root-{}", std::process::id()));
        std::fs::create_dir_all(temp.join("String")).expect("String");
        std::fs::create_dir_all(temp.join("Character").join("Cap")).expect("Cap");
        std::fs::create_dir_all(temp.join("Item")).expect("Item");
        std::fs::write(temp.join("String").join("String.wz"), b"x").expect("String.wz");
        let root = find_data_root(&temp.join("Character").join("Cap").join("Cap.wz"));
        assert_eq!(root.as_deref(), Some(temp.as_path()));
        std::fs::remove_dir_all(&temp).ok();
    }

    #[test]
    fn outlink_candidates_prefer_the_data_set_canvas() {
        let temp = std::env::temp_dir().join(format!("wcr-outlink-{}", std::process::id()));
        std::fs::create_dir_all(temp.join("String")).expect("String");
        std::fs::create_dir_all(temp.join("Character").join("Cap")).expect("Character");
        std::fs::create_dir_all(temp.join("Item")).expect("Item");
        std::fs::write(temp.join("String").join("String.wz"), b"x").expect("String.wz");
        let candidates = canvas_package_candidates(
            &temp.join("Character").join("Character.wz"),
            "Character/Cap",
        );
        assert_eq!(
            candidates[0],
            temp.join("Character")
                .join("Cap")
                .join("_Canvas")
                .join("_Canvas.wz")
        );
        std::fs::remove_dir_all(&temp).ok();
    }
}
