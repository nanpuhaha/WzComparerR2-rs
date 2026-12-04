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

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{Receiver, TryRecvError};

use wcr_core::chara::Potential;
use wcr_core::chara::potential::OptionRef;
use wcr_core::chara::tooltip::{IconImage, TooltipCard};
use wcr_core::string_linker::{SourceArea, StringLinker};
use wcr_render::tooltip::{
    AbGlyphSource, GlyphSource, PaintOptions, Rgba8Image, StubGlyphSource, paint_card,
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
        }
    }
}

/// 노드가 속한 WZ 세트(배포 폴더).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CharaSimArea {
    /// `Character/`.
    Gear,
    /// `Item/`.
    Item,
    /// `Skill/`.
    Skill,
    /// `Mob/`.
    Mob,
    /// `Npc/`.
    Npc,
    /// `Etc/SetItemInfo.img`.
    SetItem,
}

impl CharaSimArea {
    /// 카드 종류.
    #[must_use]
    pub const fn kind(self) -> CharaSimKind {
        match self {
            Self::Gear => CharaSimKind::Gear,
            Self::Item => CharaSimKind::Item,
            Self::Skill => CharaSimKind::Skill,
            Self::Mob => CharaSimKind::Mob,
            Self::Npc => CharaSimKind::Npc,
            Self::SetItem => CharaSimKind::SetItem,
        }
    }
}

/// 문서 이름·루트 폴더·이미지 이름으로 세트를 판단한다.
///
/// 우선순위: `SetItemInfo.img` → 트리 첫 폴더 이름 → 문서 파일 이름.
/// 알 수 없으면 `None`(카드를 만들지 않는다 — ID만 보고 넘겨짚지 않는다).
#[must_use]
pub fn detect_area(
    document_title: &str,
    root_name: Option<&str>,
    image_name: Option<&str>,
) -> Option<CharaSimArea> {
    if image_name.is_some_and(|name| name.eq_ignore_ascii_case("SetItemInfo.img")) {
        return Some(CharaSimArea::SetItem);
    }
    if let Some(area) = root_name.and_then(area_of_set_name) {
        return Some(area);
    }
    let stem = document_title
        .split('(')
        .next()
        .unwrap_or(document_title)
        .trim()
        .trim_end_matches(".wz")
        .trim_end_matches(".ms");
    area_of_set_name(stem)
}

fn area_of_set_name(name: &str) -> Option<CharaSimArea> {
    let lower = name.to_ascii_lowercase();
    if lower.starts_with("character") || CHARACTER_CATEGORIES.contains(&lower.as_str()) {
        return Some(CharaSimArea::Gear);
    }
    if lower.starts_with("item")
        || matches!(
            lower.as_str(),
            "cash" | "consume" | "etc" | "install" | "pet" | "special"
        )
    {
        return Some(CharaSimArea::Item);
    }
    if lower.starts_with("mob") {
        return Some(CharaSimArea::Mob);
    }
    if lower.starts_with("npc") {
        return Some(CharaSimArea::Npc);
    }
    if lower.starts_with("skill") {
        return Some(CharaSimArea::Skill);
    }
    if lower.starts_with("etc") {
        // `Etc/Etc.wz`는 아이템 기타 분류다(세트는 이미지 이름으로 갈린다).
        return Some(CharaSimArea::Item);
    }
    None
}

/// `DATA/Character/<분류>` 폴더 이름(장비 세트를 분류별로 열었을 때 문서 이름이 이 값이다).
///
/// 실제 배포본은 `Character/Cap/Cap.wz`처럼 분류 폴더마다 문서를 나눈다. 문서 이름만 보고도
/// 장비임을 알아야 `_outlink` 아이콘과 `String.wz/Eqp.img`를 쓸 수 있다.
const CHARACTER_CATEGORIES: &[&str] = &[
    "accessory",
    "afterimage",
    "android",
    "arcaneforce",
    "authenticforce",
    "bits",
    "cap",
    "cape",
    "coat",
    "dragon",
    "equipbag",
    "face",
    "glove",
    "hair",
    "longcoat",
    "mechanic",
    "pants",
    "petequip",
    "ring",
    "shield",
    "shoes",
    "tamingmob",
    "weapon",
];

/// 선택한 노드의 모델 루트(이미지 안 경로, ID)를 찾는다.
///
/// 선택이 `info/price`처럼 깊어도 위로 올라가며 그 종류의 모델 모양을 찾는다.
/// `inner_path`는 빈 문자열이면 이미지 루트다.
#[must_use]
pub fn find_model_root(
    kind: CharaSimKind,
    image_root: &WzNode,
    image_name: &str,
    inner_path: &str,
) -> Option<(String, i32)> {
    let mut candidates: Vec<String> = vec![String::new()];
    let mut current = String::new();
    for component in inner_path.split('/').filter(|part| !part.is_empty()) {
        if !current.is_empty() {
            current.push('/');
        }
        current.push_str(component);
        candidates.push(current.clone());
    }
    for path in candidates.iter().rev() {
        let node = if path.is_empty() {
            image_root
        } else {
            match image_root.find_path(path) {
                Some(node) => node,
                None => continue,
            }
        };
        let name = if path.is_empty() && node.name.is_empty() {
            image_name
        } else {
            node.name.as_str()
        };
        if let Some(id) = node_id(kind, name)
            && matches_node(kind, node)
        {
            return Some((path.clone(), id));
        }
    }
    None
}

fn node_id(kind: CharaSimKind, name: &str) -> Option<i32> {
    let stem = name.strip_suffix(".img").unwrap_or(name);
    if stem.is_empty() || !stem.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    let digits = stem.len();
    let id: i32 = stem.parse().ok()?;
    let ok = match kind {
        CharaSimKind::Gear => digits == 8,
        CharaSimKind::Item => (6..=8).contains(&digits),
        CharaSimKind::Mob | CharaSimKind::Npc | CharaSimKind::Skill => digits >= 7,
        CharaSimKind::SetItem => true,
    };
    ok.then_some(id)
}

fn matches_node(kind: CharaSimKind, node: &WzNode) -> bool {
    match kind {
        CharaSimKind::Gear => {
            node.find("info").is_some()
                || node.find("icon").is_some()
                || node.find("iconRaw").is_some()
        }
        // 실제 `Item/Special/*.img`에는 `info`가 없는 아이템이 있다(원본도 허용).
        CharaSimKind::Item => true,
        CharaSimKind::Mob | CharaSimKind::Npc => node.find("info").is_some(),
        CharaSimKind::Skill => {
            node.find("common").is_some()
                || node.find("level").is_some()
                || node.find("icon").is_some()
        }
        CharaSimKind::SetItem => node.find("setItemName").is_some(),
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
    /// 지금 카드의 스킬 최대 레벨(레벨 입력 범위).
    pub skill_max: i32,
}

/// `_outlink` 아이콘 해석기 — 배포 세트의 `_Canvas`에서 실제 픽셀을 읽는다.
///
/// 최신 `Character.wz`는 아이콘 캔버스를 `_Canvas` 세트로 분리하고, 장비 이미지에는
/// `_outlink = "Character/Cap/_Canvas/01000000.img/info/iconRaw"`와 1×1 자리표시자만 둔다.
/// 1×1을 그대로 그리면 카드에 아이콘이 없는 것과 같다. 여기서는 outlink 경로의 `Set/분류`와
/// `_Canvas/` 뒤쪽을 나눠 **DATA 루트 기준** `Set/분류/_Canvas/_Canvas.wz`를 연다.
#[derive(Debug, Default)]
pub struct LinkedCanvasCache {
    /// 연 `_Canvas` 패키지 경로 → 패키지(열기 실패는 `None`).
    packages: BTreeMap<PathBuf, Option<WzPackage>>,
    /// 마지막 해석 실패 이유(탭 진단용).
    pub last_error: Option<String>,
}

impl LinkedCanvasCache {
    /// outlink 하나를 해석한다.
    #[must_use]
    pub fn icon(&mut self, document_path: &Path, outlink: &str) -> Option<IconImage> {
        const MARKER: &str = "/_Canvas/";
        let Some(position) = outlink.find(MARKER) else {
            self.last_error = Some(format!("_outlink 경로에 /_Canvas/가 없다: {outlink}"));
            return None;
        };
        let prefix = &outlink[..position];
        let inner = &outlink[position + MARKER.len()..];
        let mut parts = inner.split('/');
        let Some(image_name) = parts.next() else {
            self.last_error = Some(format!("_outlink 이미지 이름이 없다: {outlink}"));
            return None;
        };
        let inner_path = parts.collect::<Vec<_>>().join("/");
        if inner_path.is_empty() {
            self.last_error = Some(format!("_outlink 안쪽 경로가 없다: {outlink}"));
            return None;
        }

        let mut tried = Vec::new();
        for package_path in canvas_package_candidates(document_path, prefix) {
            tried.push(package_path.clone());
            if !package_path.is_file() {
                continue;
            }
            if !self.packages.contains_key(&package_path) {
                let opened = WzPackage::open_with(
                    &package_path,
                    LoadOptions {
                        use_base_wz: true,
                        auto_detect_ext_files: true,
                        use_split_wz: true,
                    },
                )
                .ok();
                self.packages.insert(package_path.clone(), opened);
            }
            let Some(Some(package)) = self.packages.get(&package_path) else {
                continue;
            };
            let Some(node) = package.root.find(image_name) else {
                continue;
            };
            let Ok(canvas_image) = package.open_image(node) else {
                continue;
            };
            if let Some(icon) = canvas_in(&canvas_image, &canvas_image.root, &inner_path) {
                return Some(icon);
            }
        }
        self.last_error = Some(format!(
            "_Canvas에서 {image_name}/{inner_path}를 찾지 못했다 (시도: {})",
            tried
                .iter()
                .map(|path| path.display().to_string())
                .collect::<Vec<_>>()
                .join(", ")
        ));
        None
    }
}

/// outlink의 `Set/분류` 접두로 `_Canvas.wz` 후보를 만든다.
fn canvas_package_candidates(document_path: &Path, prefix: &str) -> Vec<PathBuf> {
    let mut candidates = Vec::new();
    let mut segments = prefix.split('/').filter(|part| !part.is_empty());
    let set = segments.next();
    let mut rest: Vec<&str> = segments.collect();
    rest.retain(|part| !part.is_empty());
    if let Some(set) = set
        && let Some(root) = find_data_root(document_path)
    {
        let mut folder = root.join(set);
        for part in &rest {
            folder = folder.join(part);
        }
        candidates.push(folder.join("_Canvas").join("_Canvas.wz"));
        candidates.push(folder.join("_Canvas.wz"));
    }
    // 문서 옆 `_Canvas`(Slice 1 방식)도 마지막 후보로 둔다.
    let folder = if document_path.is_dir() {
        document_path.to_path_buf()
    } else {
        document_path
            .parent()
            .map_or_else(PathBuf::new, Path::to_path_buf)
    };
    candidates.push(folder.join("_Canvas").join("_Canvas.wz"));
    candidates.push(folder.join("_Canvas.wz"));
    candidates
}

/// 이미지 안 경로의 캔버스를 [`IconImage`]로 디코드한다(`_inlink`도 따라간다).
fn canvas_in(image: &WzImage, root: &WzNode, path: &str) -> Option<IconImage> {
    let node = root.find_path(path)?;
    if let WzValue::String(target) = node
        .find("_inlink")
        .map(|child| child.value.clone())
        .unwrap_or(WzValue::None)
        && let Some(linked) = root.find_path(&target)
        && let WzValue::Canvas(canvas) = &linked.value
    {
        return decode_canvas_icon(image, canvas, &target);
    }
    let WzValue::Canvas(canvas) = &node.value else {
        return None;
    };
    decode_canvas_icon(image, canvas, path)
}

/// 캔버스 하나를 [`IconImage`]로 디코드한다.
fn decode_canvas_icon(image: &WzImage, canvas: &wcr_wz::WzCanvas, path: &str) -> Option<IconImage> {
    let pixels = image.decode_canvas(canvas).ok()?;
    let scale = u32::try_from(canvas.actual_scale()).unwrap_or(1).max(1);
    Some(IconImage {
        width: pixels.width,
        height: pixels.height,
        scale,
        rgba: pixels.rgba8,
        alt: path.rsplit('/').next().unwrap_or(path).to_owned(),
    })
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

    /// 미리보기를 비운다.
    pub fn clear(&mut self) {
        self.preview = None;
        self.error = None;
        self.cache_key = None;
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
        let node = root.find_path(key)?;
        let WzValue::Canvas(canvas) = &node.value else {
            return None;
        };
        if let Some(target) = node.find("_outlink").and_then(|child| match &child.value {
            WzValue::String(text) => Some(text.clone()),
            _ => None,
        }) {
            return self.linked_canvas.icon(document_path, &target);
        }
        if let Some(target) = node.find("_inlink").and_then(|child| match &child.value {
            WzValue::String(text) => Some(text.clone()),
            _ => None,
        }) {
            return canvas_in(image, root, &target);
        }
        decode_canvas_icon(image, canvas, key)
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
        let image = paint_card(&card, self.glyph(), &PaintOptions::default());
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
    let Some(mut folder) = document_path.parent() else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for _ in 0..=STRING_SEARCH_DEPTH {
        out.push(folder.join("String.wz"));
        out.push(folder.join("String").join("String.wz"));
        match folder.parent() {
            Some(parent) => folder = parent,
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

/// 선택 노드가 장비/아이템 `.img`인지 판별한다(ID 대역 — 세트를 모를 때의 옛 규칙).
///
/// 새 코드는 [`detect_area`]와 [`find_model_root`]를 쓴다. 이 함수는 Slice 1 테스트·호환용이다.
#[must_use]
pub fn classify(name: &str) -> Option<(CharaSimKind, i32)> {
    let stem = name.strip_suffix(".img").unwrap_or(name);
    if stem.is_empty() || !stem.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    let id: i32 = stem.parse().ok()?;
    if (1_000_000..=1_999_999).contains(&id) {
        return Some((CharaSimKind::Gear, id));
    }
    if (2_000_000..=5_999_999).contains(&id) {
        return Some((CharaSimKind::Item, id));
    }
    None
}

/// 세트를 알 때 ID를 종류로 확정한다.
///
/// `Item` 세트 안의 1xxxxxx ID는 장비 픽스처뿐이다(실제 `Item.wz`에는 없다). 그 외에는 세트가 정본이다.
#[must_use]
pub fn classify_in_area(area: CharaSimArea, name: &str) -> Option<(CharaSimKind, i32)> {
    let id = crate::charsim::node_id(area.kind(), name)?;
    let gear_band = (1_000_000..=1_999_999).contains(&id);
    match area {
        // `Item` 세트 안의 1xxxxxx는 픽스처뿐이지만(실제 `Item.wz`에는 없다) 옛 테스트가 쓴다.
        CharaSimArea::Item if gear_band => Some((CharaSimKind::Gear, id)),
        CharaSimArea::Gear if gear_band => Some((CharaSimKind::Gear, id)),
        // 장비 세트에 아이템 ID가 있으면 잘못된 조합이다 — 넘겨짚지 않는다.
        CharaSimArea::Gear => None,
        other => Some((other.kind(), id)),
    }
}

/// `info/iconRaw` → 카드 아이콘(직접 캔버스일 때만).
#[must_use]
pub fn icon_from(root: &WzNode, path: &str, image: &WzImage) -> Option<IconImage> {
    canvas_in(image, root, path)
}

// ---------------------------------------------------------------------------
// 잠재 옵션(Item/ItemOption.img)
// ---------------------------------------------------------------------------

/// `Item/ItemOption.img`를 한 번 열어 두는 캐시.
#[derive(Debug, Default)]
pub struct OptionImages {
    opened_for: Option<PathBuf>,
    image: Option<WzImage>,
    /// 열기 실패 이유(진단).
    pub error: Option<String>,
}

impl OptionImages {
    fn ensure(&mut self, data_root: Option<&Path>) {
        let Some(root) = data_root else {
            return;
        };
        if self.opened_for.as_deref() == Some(root) {
            return;
        }
        self.opened_for = Some(root.to_path_buf());
        self.image = None;
        let path = root.join("Item").join("Item.wz");
        if !path.is_file() {
            self.error = Some(format!("{}가 없다", path.display()));
            return;
        }
        let package = match WzPackage::open_with(
            &path,
            LoadOptions {
                use_base_wz: true,
                auto_detect_ext_files: true,
                use_split_wz: true,
            },
        ) {
            Ok(package) => package,
            Err(error) => {
                self.error = Some(format!("{}: {error}", path.display()));
                return;
            }
        };
        let Some(node) = package.root.find("ItemOption.img") else {
            self.error = Some("Item.wz에 ItemOption.img가 없다".to_owned());
            return;
        };
        match package.open_image(node) {
            Ok(image) => self.image = Some(image),
            Err(error) => self.error = Some(format!("ItemOption.img: {error}")),
        }
    }

    /// 옵션 코드·레벨의 잠재 옵션.
    #[must_use]
    pub fn potential(
        &mut self,
        data_root: Option<&Path>,
        option: i32,
        level: i32,
    ) -> Option<Potential> {
        if option == 0 {
            return None;
        }
        self.ensure(data_root);
        let image = self.image.as_ref()?;
        let node = image.root.find(&format!("{option:06}"))?;
        Potential::from_node(option, node, level)
    }
}

// ---------------------------------------------------------------------------
// 몹/NPC 등장 위치(Etc/Etc.wz)
// ---------------------------------------------------------------------------

/// `Etc/Etc.wz`의 `MobLocation.img`·`NpcLocation.img` 표.
#[derive(Debug, Default)]
pub struct LocationTables {
    opened_for: Option<PathBuf>,
    mob: BTreeMap<i32, Vec<i32>>,
    npc: BTreeMap<i32, Vec<i32>>,
    /// 열기 실패 이유(진단).
    pub error: Option<String>,
}

impl LocationTables {
    fn ensure(&mut self, data_root: Option<&Path>) {
        let Some(root) = data_root else {
            return;
        };
        if self.opened_for.as_deref() == Some(root) {
            return;
        }
        self.opened_for = Some(root.to_path_buf());
        let path = root.join("Etc").join("Etc.wz");
        if !path.is_file() {
            self.error = Some(format!("{}가 없다", path.display()));
            return;
        }
        let package = match WzPackage::open_with(
            &path,
            LoadOptions {
                use_base_wz: true,
                auto_detect_ext_files: true,
                use_split_wz: true,
            },
        ) {
            Ok(package) => package,
            Err(error) => {
                self.error = Some(format!("{}: {error}", path.display()));
                return;
            }
        };
        self.mob = read_location_image(&package, "MobLocation.img");
        self.npc = read_location_image(&package, "NpcLocation.img");
    }

    /// 몹이 등장하는 맵 ID 목록.
    #[must_use]
    pub fn mob_locations(&mut self, data_root: Option<&Path>, id: i32) -> Vec<i32> {
        self.ensure(data_root);
        self.mob.get(&id).cloned().unwrap_or_default()
    }

    /// NPC가 등장하는 맵 ID 목록.
    #[must_use]
    pub fn npc_locations(&mut self, data_root: Option<&Path>, id: i32) -> Vec<i32> {
        self.ensure(data_root);
        self.npc.get(&id).cloned().unwrap_or_default()
    }
}

fn read_location_image(package: &WzPackage, image_name: &str) -> BTreeMap<i32, Vec<i32>> {
    let mut table = BTreeMap::new();
    let Some(node) = package.root.find(image_name) else {
        return table;
    };
    let Ok(image) = package.open_image(node) else {
        return table;
    };
    for entry in &image.root.children {
        let Ok(id) = entry.name.trim_end_matches(".img").parse::<i32>() else {
            continue;
        };
        let mut maps = Vec::new();
        for map in &entry.children {
            if let Some(value) = wcr_core::chara::value::read_int(map) {
                maps.push(value);
            }
        }
        if !maps.is_empty() {
            table.insert(id, maps);
        }
    }
    table
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use super::{
        CharaSimArea, CharaSimKind, canvas_package_candidates, classify, classify_in_area,
        detect_area, find_data_root, find_string_wz, string_candidates,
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
            Some(CharaSimArea::Gear)
        );
        assert_eq!(
            detect_area("Mob_00000.ms", Some("Mob"), Some("0100000.img")),
            Some(CharaSimArea::Mob)
        );
        assert_eq!(
            detect_area("Etc.wz", Some("Etc"), Some("SetItemInfo.img")),
            Some(CharaSimArea::SetItem)
        );
        assert_eq!(
            detect_area("Skill_00000.ms", Some("Skill"), None),
            Some(CharaSimArea::Skill)
        );
        // 실제 배포본은 분류 폴더마다 문서가 갈린다(`Character/Cap/Cap.wz`).
        assert_eq!(
            detect_area("Weapon.wz", Some("01000000.img"), None),
            Some(CharaSimArea::Gear)
        );
        assert_eq!(detect_area("UI.wz", Some("UI"), None), None);
    }

    #[test]
    fn item_area_still_recognises_gear_fixtures() {
        assert_eq!(
            classify_in_area(CharaSimArea::Item, "01002000.img"),
            Some((CharaSimKind::Gear, 1_002_000))
        );
        assert_eq!(
            classify_in_area(CharaSimArea::Item, "02000000.img"),
            Some((CharaSimKind::Item, 2_000_000))
        );
        assert!(classify_in_area(CharaSimArea::Gear, "02000000.img").is_none());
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
