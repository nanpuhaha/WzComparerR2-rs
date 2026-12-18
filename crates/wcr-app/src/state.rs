//! 화면 상태. UI와 데이터를 분리해 두면 `egui_kittest`가 상태를 직접 검사할 수 있다.
//!
//! 문서(`Document`)는 테스트가 파일에서 열고, 이 구조체는 **선택·펼침·검색·미리보기**만 들고 있다.
//! 선택과 펼침은 이름이 아니라 [`NodePath`]로 관리하므로 같은 이름의 노드가 여럿 있어도 섞이지 않는다.

use std::collections::HashSet;
use std::fmt;
use std::path::{Path, PathBuf};

use egui::TextureHandle;
use wcr_render::Scene;
use wcr_render::SceneLayer;
use wcr_render::audio::{AudioClip, AudioEngine, AudioFormat};
use wcr_wz::texture::decode::DecodedPixels;
use wcr_wz::{WzCanvas, WzNode, WzSound, WzSoundType, WzValue};

use crate::batch::{BatchPanel, BatchRequest, BatchSession};
use crate::catalog::{CatalogKind, CatalogState};
use crate::charsim::{self, CharaSimKind, CharaSimState};
use crate::dialog::{DialogMode, FileDialog};
use crate::document::{Document, UolInfo};
use crate::easycompare::{CompareSide, EasyCompareState};
use crate::export_path::{sanitize_file_stem, unique_export_path};
use crate::maprender::MapRenderState;
use crate::path::NodePath;
use crate::search::SearchPanel;
use crate::settings::Settings;
use crate::tree::VisibleTree;

/// 미리보기 텍스처 이름 접두(진단용).
const PREVIEW_TEXTURE_PREFIX: &str = "wcr-canvas:";
/// `모두 펼치기`가 만들어 두는 최대 경로 수(거대한 WZ에서 UI가 얼지 않게).
const EXPAND_ALL_LIMIT: usize = 20_000;
/// 한 프레임에 실제로 여는 이미지 수 상한(펼침이 수천 개여도 프레임이 길어지지 않게).
const IMAGE_OPENS_PER_FRAME: usize = 8;
/// 검색 결과 점프를 다시 시도하는 횟수(행 목록이 바뀔 시간을 준다).
const JUMP_ATTEMPTS: u8 = 2;

/// 캔버스 한 장의 미리보기(디코드된 RGBA8 → `egui` 텍스처).
pub struct CanvasPreview {
    /// 어떤 노드의 미리보기인지(경로 키).
    pub key: String,
    /// 화면에 그릴 텍스처.
    pub handle: TextureHandle,
    /// 픽셀 폭.
    pub width: u32,
    /// 픽셀 높이.
    pub height: u32,
}

impl fmt::Debug for CanvasPreview {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("CanvasPreview")
            .field("key", &self.key)
            .field("width", &self.width)
            .field("height", &self.height)
            .finish_non_exhaustive()
    }
}

/// 선택된 캔버스 노드의 미리보기 상태.
#[derive(Debug, Default)]
pub enum PreviewState {
    /// 선택된 캔버스가 없거나 비어 있다.
    #[default]
    Empty,
    /// 디코드 완료.
    Ready(CanvasPreview),
    /// 디코드 실패(같은 키·문서 리비전에서는 매 프레임 재시도하지 않는다).
    Failed {
        /// 노드 경로 키.
        key: String,
        /// 실패 시점의 문서 리비전.
        revision: u64,
        /// 오류 메시지.
        error: String,
    },
}

impl PreviewState {
    /// 준비된 미리보기 텍스처.
    #[must_use]
    pub fn ready(&self) -> Option<&CanvasPreview> {
        match self {
            Self::Ready(preview) => Some(preview),
            Self::Empty | Self::Failed { .. } => None,
        }
    }

    /// 미리보기 오류 메시지.
    #[must_use]
    pub fn error(&self) -> Option<&str> {
        match self {
            Self::Failed { error, .. } => Some(error.as_str()),
            Self::Empty | Self::Ready(_) => None,
        }
    }

    /// 미리보기 텍스처가 준비되었는가.
    #[must_use]
    pub fn is_ready(&self) -> bool {
        matches!(self, Self::Ready(_))
    }
}

/// 선택 노드의 표시용 정보(프로퍼티·뷰어가 함께 쓴다).
#[derive(Debug, Clone, Default)]
pub struct SelectionInfo {
    /// 사람이 읽는 경로.
    pub path: String,
    /// 노드 이름.
    pub name: String,
    /// 값 타입 이름.
    pub type_name: String,
    /// 값 요약(`wcr_core::compare::summary`).
    pub summary: String,
    /// 보이는 자식 수(이미지를 아직 안 열었으면 `None`).
    pub children: Option<usize>,
    /// 프로퍼티 표의 (항목, 값) 목록.
    pub rows: Vec<(String, String)>,
    /// 캔버스면 그 메타데이터.
    pub canvas: Option<WzCanvas>,
    /// 사운드면 그 메타데이터.
    pub sound: Option<WzSound>,
    /// UOL이면 해석 결과.
    pub uol: Option<UolInfo>,
    /// 이미지 열기 실패 메시지(있으면 그 항목만 오류로 보인다).
    pub image_error: Option<String>,
    /// 이미지 노드라서 "내부 노드 열기"를 제공할 수 있는가.
    pub image_openable: bool,
}

/// 애플리케이션 상태.
#[derive(Debug)]
pub struct AppState {
    /// 열린 문서(없으면 시작 화면).
    pub document: Option<Document>,
    /// 선택된 노드 경로.
    pub selected: Option<NodePath>,
    /// 펼친 노드 경로(이미지 노드는 열어 둔 상태와 함께).
    pub expanded: HashSet<NodePath>,
    /// 트리 검색어(이름 부분 일치, 대소문자 무시).
    pub filter: String,
    /// 도구 모음의 "열 파일 경로" 칸 내용.
    pub open_path_input: String,
    /// 상태 표시줄 문구.
    pub status: String,
    /// 선택 노드가 캔버스일 때의 미리보기 상태.
    pub preview: PreviewState,
    /// `(선택 경로, 문서 리비전)` 단위 선택 정보 캐시.
    selection_cache: Option<(Option<NodePath>, u64, SelectionInfo)>,
    /// 사운드 내보내기 폴더.
    pub export_dir: PathBuf,
    /// 마지막으로 저장한 파일.
    pub last_export: Option<PathBuf>,
    /// 비교 탭 상태(구버전 문서·설정·결과·리포트 작업 — CMP-01~03).
    pub compare: crate::compare::CompareState,
    /// CharaSim 탭 상태(툴팁 카드 미리보기·문자열 사전).
    pub charsim: CharaSimState,
    /// EasyComparer 탭 상태(CHR-11 — A/B 스냅샷·차이).
    pub easycompare: EasyCompareState,
    /// 카탈로그 탭 상태(문자열 사전 기반 목록).
    pub catalog: CatalogState,
    /// 일괄 내보내기 탭 상태(EXP-04/05).
    pub batch: BatchPanel,
    /// MapRender 탭 상태(맵 합성·카메라 — MAP-01~04).
    pub maprender: MapRenderState,
    /// 뷰어 애니메이션 상태(재생·멀티프레임·오버레이·녹화 — ANI-01/02/04).
    pub animation: crate::animation::AnimationState,
    /// 월드맵 탭 상태(MAP-08).
    pub worldmap: crate::worldmap::WorldMapState,
    /// 다음 프레임에 활성화할 탭(텔레포트 등).
    pub pending_tab: Option<crate::tabs::Tab>,
    /// 비교 탭에서 바뀐 항목만 볼지 여부.
    pub only_changes: bool,
    /// 미리보기 씬 그래프(MAP-01). 렌더 계층과의 연결 지점을 보여 준다.
    pub scene: Scene,
    /// 저장된 설정(최근 문서·패널 비율·창 크기·볼륨).
    pub settings: Settings,
    /// 설정 파일 경로(`None`이면 디스크를 건드리지 않는다 — 테스트·데모).
    pub settings_path: Option<PathBuf>,
    /// 파일/폴더 열기 대화상자(APP-02).
    pub dialog: FileDialog,
    /// 사운드 재생 엔진(MAP-11).
    pub audio: AudioEngine,
    /// 평탄화된 트리 행 캐시(가상화 — SRCH-02/APP-01).
    pub tree: VisibleTree,
    /// 펼침·접기가 바뀔 때마다 증가(트리 캐시 무효화).
    pub expanded_rev: u64,
    /// 마지막으로 펼친 이미지를 연 시점의 `expanded_rev`(매 프레임 재확인 방지).
    images_synced_rev: u64,
    /// 이미지 내부 검색 상태(SRCH-02).
    pub search: SearchPanel,
    /// 검색 결과에서 누른 노드(다음 트리 프레임이 스크롤한다).
    pub pending_jump: Option<NodePath>,
    /// 점프를 다시 시도한 횟수(`pending_jump`가 행에 없을 때).
    jump_attempts: u8,
}

impl AppState {
    /// 아무 문서도 열지 않은 상태.
    #[must_use]
    pub fn empty() -> Self {
        Self {
            document: None,
            selected: None,
            expanded: HashSet::new(),
            filter: String::new(),
            open_path_input: String::new(),
            status: "문서를 열지 않았습니다 — 위 경로 칸에 .wz·.ms 파일이나 폴더를 넣고 '열기'를 누르세요."
                .to_owned(),
            preview: PreviewState::Empty,
            selection_cache: None,
            export_dir: std::env::temp_dir().join("wcr-export"),
            last_export: None,
            compare: crate::compare::CompareState::new(),
            charsim: CharaSimState::default(),
            easycompare: EasyCompareState::default(),
            catalog: CatalogState::default(),
            batch: BatchPanel::default(),
            maprender: MapRenderState::default(),
            animation: crate::animation::AnimationState::default(),
            worldmap: crate::worldmap::WorldMapState::default(),
            pending_tab: None,
            only_changes: true,
            scene: demo_scene(),
            settings: Settings::default(),
            settings_path: None,
            dialog: FileDialog::new(),
            audio: AudioEngine::new(),
            tree: VisibleTree::default(),
            expanded_rev: 0,
            images_synced_rev: u64::MAX,
            search: SearchPanel::default(),
            pending_jump: None,
            jump_attempts: 0,
        }
    }

    /// 저장된 설정으로 상태를 만든다.
    ///
    /// `settings_path`가 있으면 이후 열기·최근 비우기·종료에서 그 파일에 저장한다.
    /// 테스트는 임시 경로를, 데모는 `None`을 준다(디스크를 건드리지 않는다).
    #[must_use]
    pub fn with_settings(settings: Settings, settings_path: Option<PathBuf>) -> Self {
        let mut state = Self::empty();
        if let Some(dir) = &settings.export_dir {
            state.export_dir = dir.clone();
        }
        state.audio.set_volume(settings.volume);
        state.only_changes = settings.only_changes;
        state.compare.show = [true, !state.only_changes, !state.only_changes];
        state.settings = settings;
        state.settings_path = settings_path;
        state
    }

    /// 기본 설정 파일을 읽어 상태를 만든다(없으면 기본값).
    #[must_use]
    pub fn load_default() -> Self {
        let path = Settings::default_path();
        let settings = Settings::load(&path);
        Self::with_settings(settings, Some(path))
    }

    /// 스타터 데모 상태(비교 탭만 데모 트리로 채워져 있다).
    #[must_use]
    pub fn demo() -> Self {
        Self::empty()
    }

    /// 문서를 연다(디렉터리=폴더 WZ, `.ms`=MS, 그 밖=WZ).
    ///
    /// 열기에 실패하면 **기존 문서를 그대로 둔다**(작업 중이던 화면을 잃지 않는다).
    ///
    /// # Errors
    ///
    /// [`Document::open`]과 같은 메시지.
    pub fn open_path(&mut self, path: &Path) -> Result<(), String> {
        let document = Document::open(path)?;
        let node_count = document.root().node_count();
        let summary = format!(
            "{} 열림 — {} · 트리 노드 {}개",
            document.title(),
            document.kind().label(),
            node_count
        );

        self.document = Some(document);
        self.audio.clear();
        self.search.reset_for_document();
        self.batch.reset_for_document();
        self.expanded.clear();
        self.expanded.insert(NodePath::root());
        self.selected = Some(NodePath::root());
        self.filter.clear();
        self.tree = VisibleTree::default();
        self.pending_jump = None;
        self.expanded_rev = self.expanded_rev.wrapping_add(1);
        self.preview = PreviewState::Empty;
        self.selection_cache = None;
        self.last_export = None;
        // 다른 문서의 월드맵·맵 렌더가 남지 않게 비운다(같은 화면 경로가 이전 문서의 그림을
        // 계속 보여 주던 결함).
        self.worldmap.reset();
        self.maprender.clear();
        self.animation.reset();
        self.pending_tab = None;
        // 다른 문서의 CharaSim 카드가 남지 않게 캐시·미리보기를 비운다(폰트 캐시는 유지).
        self.charsim.reset_for_document();
        // 이전 문서의 비교 결과·스킵 선택은 새 문서의 것이 아니다(결과 목록이 남아 있으면
        // 방금 연 문서의 차이처럼 보인다). A 문서는 사용자가 고른 별도 문서라 그대로 둔다.
        self.compare.result = None;
        self.compare.settings.skip.clear();
        self.easycompare = EasyCompareState::default();
        self.catalog = CatalogState::default();
        self.status = summary;
        // 최근 문서(APP-02): 열린 것만 남긴다. 저장에 실패해도 여는 일은 계속된다.
        self.settings.push_recent(path);
        self.save_settings();
        Ok(())
    }

    /// 열린 문서.
    #[must_use]
    pub fn document(&self) -> Option<&Document> {
        self.document.as_ref()
    }

    /// 문서 제목(없으면 `None`).
    #[must_use]
    pub fn title(&self) -> Option<&str> {
        self.document.as_ref().map(Document::title)
    }

    /// 패키지 경고.
    #[must_use]
    pub fn warnings(&self) -> &[String] {
        self.document
            .as_ref()
            .map_or(&[], |document| document.warnings())
    }

    /// 현재 펼침·선택 경로를 문서 LRU 고정 집합과 즉시 맞춘다.
    fn sync_pins(&mut self) {
        let mut pinned: Vec<String> = self.expanded.iter().map(NodePath::key).collect();
        if let Some(selected) = self.selected.as_ref() {
            for depth in 0..=selected.len() {
                pinned.push(selected.prefix(depth).key());
            }
        }
        if let Some(document) = self.document.as_mut() {
            document.set_pinned(pinned);
        }
    }

    /// 노드를 선택한다(조상은 펼치고, 이미지 노드면 열어 둔다).
    pub fn select(&mut self, path: &NodePath) {
        // 재생 중인 소리가 다른 노드의 것이면 멈춘다(엉뚱한 소리가 계속 나지 않게).
        if self
            .audio
            .clip_key()
            .is_some_and(|key| key != path.key().as_str())
        {
            self.audio.stop();
        }
        for depth in 0..=path.len() {
            self.expanded.insert(path.prefix(depth));
        }
        self.selected = Some(path.clone());
        // 같은 프레임의 후속 `selection_info` → `resolve_uol`에서 새 선택 이미지가 축출되지 않게
        // 열기 전에 핀을 먼저 동기화한다.
        self.sync_pins();
        if let Some(document) = self.document.as_mut() {
            // 이미지 안쪽 노드는 그 이미지가 먼저 열려 있어야 찾을 수 있다
            // (검색 결과·UOL처럼 트리에 없던 경로로 바로 이동할 때).
            if let Some((image_path, _)) = document.image_ancestor(path) {
                let _ = document.ensure_open(&image_path);
            }
            let _ = document.ensure_open(path);
        }
        self.status = if path.is_root() {
            "루트를 선택했다".to_owned()
        } else {
            format!("선택: {}", path.display())
        };
        self.expanded_rev = self.expanded_rev.wrapping_add(1);
    }

    /// 검색 결과의 노드로 이동한다(조상을 펼치고, 이미지면 연다).
    pub fn jump_to(&mut self, path: &NodePath) {
        self.select(path);
        self.pending_jump = Some(path.clone());
        self.jump_attempts = 0;
        self.status = format!("검색 결과로 이동: {}", path.display());
    }

    /// 트리가 스크롤할 노드를 꺼낸다(한 번만 쓴다).
    pub fn take_jump(&mut self) -> Option<NodePath> {
        self.pending_jump.take()
    }

    /// 검색 결과 점프: 지금 행 목록에서 대상 행의 색인을 찾는다.
    ///
    /// 트리 필터가 대상을 가리고 있으면 **필터를 풀어** 대상이 보이게 한다(예전에는
    /// `index_of`가 `None`을 돌려주고 점프 상태를 그대로 버려 아무 일도 일어나지 않았다).
    /// 그래도 못 찾으면 두 번까지 다시 시도하고, 끝내 못 찾으면 상태 표시줄에 알린다
    /// (점프를 조용히 잃지 않는다).
    pub fn locate_jump(&mut self) -> Option<usize> {
        let path = self.pending_jump.clone()?;
        self.ensure_tree_rows();
        if let Some(index) = self.tree.index_of(&path) {
            self.pending_jump = None;
            self.jump_attempts = 0;
            return Some(index);
        }
        if !self.filter.is_empty() {
            self.filter.clear();
            self.status = format!("검색 결과로 이동 — 트리 필터를 풀었다: {}", path.display());
            self.ensure_tree_rows();
            if let Some(index) = self.tree.index_of(&path) {
                self.pending_jump = None;
                self.jump_attempts = 0;
                return Some(index);
            }
        }
        self.jump_attempts = self.jump_attempts.saturating_add(1);
        if self.jump_attempts >= JUMP_ATTEMPTS {
            self.pending_jump = None;
            self.jump_attempts = 0;
            self.status = format!("검색 결과 위치를 트리에서 찾지 못했다: {}", path.display());
        }
        None
    }

    /// 트리 행 캐시를 지금 상태에 맞춘다(아니면 다시 만든다).
    pub fn ensure_tree_rows(&mut self) {
        let Some(document) = self.document.as_ref() else {
            self.tree = VisibleTree::default();
            return;
        };
        let revision = document.revision();
        self.tree.ensure(
            document,
            &self.expanded,
            &self.filter,
            self.expanded_rev,
            revision,
        );
    }

    /// 검색 워커 메시지를 비운다(프레임마다).
    pub fn poll_search(&mut self) {
        self.search.poll();
    }

    /// 이미지 캐시 `(개수, 추정 바이트)`.
    #[must_use]
    pub fn image_cache_stats(&self) -> Option<(usize, usize)> {
        self.document.as_ref().map(Document::image_cache_stats)
    }

    /// 테스트 전용: 문서 내용 리비전을 올린다(맵이 다시 로드되는지 확인).
    #[cfg(test)]
    pub(crate) fn bump_document_revision(&mut self) {
        if let Some(document) = self.document.as_mut() {
            document.bump_revision();
        }
    }

    /// 펼치기/접기. 이미지 노드를 펼칠 때는 이미지를 연다.
    pub fn toggle(&mut self, path: &NodePath) {
        if path.is_root() {
            return;
        }
        if self.expanded.remove(path) {
            // 접기도 펼침 집합을 바꾸므로 평탄화 캐시와 핀 집합을 즉시 동기화한다
            // (예전에는 펼칠 때만 올려서 접은 뒤에도 자식 행이 남았다).
            self.expanded_rev = self.expanded_rev.wrapping_add(1);
            self.sync_pins();
            return;
        }
        self.expanded.insert(path.clone());
        self.expanded_rev = self.expanded_rev.wrapping_add(1);
        self.sync_pins();
        if let Some(document) = self.document.as_mut() {
            let _ = document.ensure_open(path);
        }
    }

    /// 지금 보이는 컨테이너(디렉터리)를 모두 펼친다.
    ///
    /// **이미지는 펼치지 않는다.** `QuestData.wz`처럼 이미지가 1.9만 개인 파일에서 이미지까지
    /// 한 프레임에 열면 창이 84초 멈춘다(ADR 0012 실측). 이미지는 그 행을 펼치거나(`toggle`)
    /// 안쪽 노드를 선택할 때(`select`) 연다 — 열지 않은 `.img`의 안쪽은 어차피 트리에 없다.
    pub fn expand_all(&mut self) {
        let Some(document) = self.document.as_ref() else {
            return;
        };
        let containers = document.collect_container_paths(EXPAND_ALL_LIMIT);
        let count = containers.len();
        self.expanded.extend(containers);
        self.status = format!("트리를 모두 펼쳤다(컨테이너 {count}개 — 이미지는 펼칠 때 연다)");
        self.expanded_rev = self.expanded_rev.wrapping_add(1);
    }

    /// 모두 접는다(루트만 남긴다).
    pub fn collapse_all(&mut self) {
        self.expanded.clear();
        self.expanded.insert(NodePath::root());
        self.expanded_rev = self.expanded_rev.wrapping_add(1);
        self.sync_pins();
        self.status = "트리를 모두 접었다".to_owned();
    }

    /// 펼쳐 둔 이미지 노드들을 실제로 연다(실패는 그 항목에 기록된다).
    ///
    /// 한 번에 `IMAGE_OPENS_PER_FRAME`개까지만 연다 — 어떤 경로로 `expanded`에 이미지 수천 개가
    /// 들어와도 한 프레임이 멈추지 않게. 남은 게 있으면 `true`(호출자가 다음 프레임을 요청한다).
    pub fn ensure_expanded_images(&mut self) -> bool {
        // 펼침이 바뀌지 않았으면 이미지는 이미 열려 있다(매 프레임 2만 경로를 다시 훑지 않는다).
        if self.images_synced_rev == self.expanded_rev {
            return false;
        }
        // 펼쳐 둔 이미지·선택 경로는 LRU 축출에서 지킨다(화면이 접히지 않게).
        self.sync_pins();
        let paths: Vec<NodePath> = self.expanded.iter().cloned().collect();
        let Some(document) = self.document.as_mut() else {
            return false;
        };

        let mut opened = 0usize;
        let mut remaining = false;
        for path in &paths {
            if !document.is_image_node(path)
                || document.is_open(path)
                || document.image_error(path).is_some()
            {
                continue;
            }
            if opened >= IMAGE_OPENS_PER_FRAME {
                remaining = true;
                break;
            }
            let _ = document.ensure_open(path);
            opened += 1;
        }
        if !remaining {
            self.images_synced_rev = self.expanded_rev;
        }
        remaining
    }

    /// 선택된 노드(없으면 `None`).
    #[must_use]
    pub fn selected_node(&self) -> Option<&WzNode> {
        let path = self.selected.as_ref()?;
        self.document.as_ref()?.node(path)
    }

    /// 선택 노드의 표시용 정보를 만든다(이미지·UOL이면 필요할 때 연다).
    pub fn selection_info(&mut self) -> Option<SelectionInfo> {
        let path = self.selected.clone()?;
        let revision = self.document.as_ref()?.revision();
        if let Some((cached_path, cached_rev, cached_info)) = self.selection_cache.as_ref()
            && cached_path.as_ref() == Some(&path)
            && *cached_rev == revision
        {
            return Some(cached_info.clone());
        }

        let (name, value, children) = {
            let document = self.document.as_ref()?;
            let node = document.node(&path)?;
            (
                node.name.clone(),
                node.value.clone(),
                document.children(&path).map(<[WzNode]>::len),
            )
        };

        let mut info = SelectionInfo {
            path: if path.is_root() {
                name.clone()
            } else {
                path.display()
            },
            name: name.clone(),
            type_name: value.type_name().to_owned(),
            summary: wcr_core::compare::summary(&value),
            children,
            ..SelectionInfo::default()
        };

        info.rows.push((
            "경로".to_owned(),
            if path.is_root() {
                format!("{name} (루트)")
            } else {
                path.display()
            },
        ));
        info.rows.push(("이름".to_owned(), name.clone()));
        info.rows.push(("타입".to_owned(), info.type_name.clone()));
        info.rows.push(("값".to_owned(), info.summary.clone()));
        info.rows.push((
            "자식".to_owned(),
            match children {
                Some(count) => count.to_string(),
                None => "열지 않음 (이미지)".to_owned(),
            },
        ));

        if let Some(duplicate) = self.duplicate_note(&path, &name) {
            info.rows.push(("중복 이름".to_owned(), duplicate));
        }

        match &value {
            WzValue::Image(image) => {
                info.image_openable = true;
                info.rows
                    .push(("img 오프셋".to_owned(), format!("{:#x}", image.offset)));
                info.rows
                    .push(("압축 크기".to_owned(), format!("{}바이트", image.size)));
                info.rows
                    .push(("체크섬".to_owned(), image.checksum.to_string()));
                info.rows
                    .push(("파일 색인".to_owned(), image.file_index.to_string()));
            }
            WzValue::MsImage(image) => {
                info.image_openable = true;
                info.rows
                    .push(("MS 엔트리".to_owned(), image.entry.to_string()));
                info.rows
                    .push(("오프셋".to_owned(), format!("{:#x}", image.offset)));
                info.rows
                    .push(("크기".to_owned(), format!("{}바이트", image.size)));
                info.rows
                    .push(("체크섬".to_owned(), image.checksum.to_string()));
            }
            WzValue::Canvas(canvas) => {
                info.rows.push((
                    "크기".to_owned(),
                    format!("{} × {}", canvas.width, canvas.height),
                ));
                info.rows.push((
                    "포맷".to_owned(),
                    format!("{} ({})", canvas.format, texture_format_name(canvas.format)),
                ));
                info.rows.push((
                    "배율".to_owned(),
                    format!("×{} (scale {})", canvas.actual_scale(), canvas.scale),
                ));
                info.rows
                    .push(("페이지".to_owned(), canvas.actual_pages().to_string()));
                info.rows.push((
                    "픽셀 블록".to_owned(),
                    format!("{}바이트 (zlib)", canvas.data_length),
                ));
                info.canvas = Some(canvas.clone());
            }
            WzValue::Sound(sound) => {
                info.rows.push((
                    "종류".to_owned(),
                    sound_type_name(sound.sound_type()).to_owned(),
                ));
                info.rows
                    .push(("데이터".to_owned(), format!("{}바이트", sound.data_length)));
                info.rows
                    .push(("재생 시간".to_owned(), format!("{}ms", sound.duration_ms)));
                if let Some(format) = sound.wave_format {
                    info.rows.push((
                        "채널".to_owned(),
                        format!(
                            "{}ch · {}Hz · {}bit",
                            format.channels, format.samples_per_sec, format.bits_per_sample
                        ),
                    ));
                }
                info.sound = Some(sound.clone());
            }
            WzValue::RawData(data) => {
                info.rows
                    .push(("데이터".to_owned(), format!("{}바이트", data.data_length)));
            }
            WzValue::Video(video) => {
                info.rows
                    .push(("데이터".to_owned(), format!("{}바이트", video.data_length)));
                let header = self.document.as_mut().map(|document| {
                    document.open_image_for(&path).and_then(|image| {
                        image.video_header(video).map_err(|error| error.to_string())
                    })
                });
                match header {
                    Some(Ok(header)) => video_rows(&header, &mut info.rows),
                    Some(Err(error)) => info
                        .rows
                        .push(("MCV".to_owned(), format!("읽지 못함: {error}"))),
                    None => {}
                }
            }
            WzValue::Lua(code) => {
                info.rows
                    .push(("본문".to_owned(), format!("{}바이트", code.len())));
            }
            WzValue::Raw(bytes) => {
                info.rows
                    .push(("데이터".to_owned(), format!("{}바이트", bytes.len())));
            }
            WzValue::Uol(_) => {
                let resolved = self
                    .document
                    .as_mut()
                    .and_then(|document| document.resolve_uol(&path).ok());
                if let Some(uol) = resolved {
                    info.rows
                        .push(("UOL".to_owned(), format!("\"{}\"", uol.source)));
                    info.rows.push(("해석".to_owned(), uol.status.clone()));
                    if let Some(target) = &uol.target {
                        info.rows.push(("대상".to_owned(), target.clone()));
                    }
                    if let Some(summary) = &uol.target_summary {
                        info.rows.push(("대상 값".to_owned(), summary.clone()));
                    }
                    info.uol = Some(uol);
                }
            }
            _ => {}
        }

        info.image_error = self
            .document
            .as_ref()
            .and_then(|document| document.image_error(&path))
            .map(str::to_owned);
        let final_revision = self.document.as_ref().map_or(revision, Document::revision);
        self.selection_cache = Some((Some(path), final_revision, info.clone()));
        Some(info)
    }

    /// 형제 중 같은 이름이 여럿이면 그 위치를 알린다(원본은 마지막 것을 고른다).
    fn duplicate_note(&self, path: &NodePath, name: &str) -> Option<String> {
        let parent = path.parent()?;
        let siblings = self.document.as_ref()?.children(&parent)?;
        let same: Vec<usize> = siblings
            .iter()
            .enumerate()
            .filter(|(_, sibling)| sibling.name == name)
            .map(|(index, _)| index)
            .collect();
        if same.len() < 2 {
            return None;
        }
        let own_index = path.last().map(|step| step.index).unwrap_or_default();
        let position = same
            .iter()
            .position(|index| *index == own_index)
            .map(|position| position + 1)
            .unwrap_or_default();
        Some(format!(
            "같은 이름 {}개 중 {}번째 — 이름 경로 조회는 마지막 것을 고른다(원본 규약)",
            same.len(),
            position
        ))
    }

    /// 선택 노드가 캔버스면 미리보기 텍스처를 최신 상태로 맞춘다.
    pub fn sync_preview(&mut self, ctx: &egui::Context) {
        let Some(path) = self.selected.clone() else {
            self.clear_preview();
            return;
        };
        let Some((canvas, revision)) = self.document.as_ref().and_then(|document| {
            document
                .canvas_at(&path)
                .map(|canvas| (canvas, document.revision()))
        }) else {
            self.clear_preview();
            return;
        };

        let key = path.key();
        match &self.preview {
            PreviewState::Ready(preview) if preview.key == key => return,
            PreviewState::Failed {
                key: failed_key,
                revision: failed_rev,
                ..
            } if failed_key == &key && *failed_rev == revision => return,
            _ => {}
        }

        match self.decode_canvas(&path, &canvas) {
            Ok(pixels) => {
                let size = [pixels.width as usize, pixels.height as usize];
                let image = egui::ColorImage::from_rgba_unmultiplied(size, &pixels.rgba8);
                let handle = ctx.load_texture(
                    format!("{PREVIEW_TEXTURE_PREFIX}{key}"),
                    image,
                    egui::TextureOptions::NEAREST,
                );
                self.preview = PreviewState::Ready(CanvasPreview {
                    key,
                    handle,
                    width: pixels.width,
                    height: pixels.height,
                });
            }
            Err(error) => {
                let after_revision = self.document.as_ref().map_or(revision, Document::revision);
                self.preview = PreviewState::Failed {
                    key,
                    revision: after_revision,
                    error,
                };
            }
        }
    }

    fn clear_preview(&mut self) {
        self.preview = PreviewState::Empty;
    }

    fn decode_canvas(
        &mut self,
        path: &NodePath,
        canvas: &WzCanvas,
    ) -> Result<DecodedPixels, String> {
        let document = self
            .document
            .as_mut()
            .ok_or_else(|| "문서가 없다".to_owned())?;
        let image = document.open_image_for(path)?;
        image
            .decode_canvas(canvas)
            .map_err(|err| format!("캔버스를 디코드하지 못했다: {err}"))
    }

    /// 선택한 이미지 노드의 내부 노드를 연다(실패는 그 항목에만 남는다).
    ///
    /// # Errors
    ///
    /// 이미지가 아니거나 img 파싱이 실패하면 메시지.
    pub fn open_selected_image(&mut self) -> Result<usize, String> {
        let path = self
            .selected
            .clone()
            .ok_or_else(|| "선택된 노드가 없다".to_owned())?;
        let document = self
            .document
            .as_mut()
            .ok_or_else(|| "문서가 없다".to_owned())?;
        document.ensure_open(&path)?;
        let count = document
            .children(&path)
            .map(<[WzNode]>::len)
            .unwrap_or_default();
        self.expanded.insert(path.clone());
        self.expanded_rev = self.expanded_rev.wrapping_add(1);
        self.sync_pins();
        self.status = format!("이미지를 열었다: {} (내부 노드 {count}개)", path.display());
        Ok(count)
    }

    /// 선택한 사운드 노드를 `export_dir/<이름>.<확장자>`로 저장한다.
    ///
    /// # Errors
    ///
    /// 사운드가 아니거나, 추출·파일 쓰기가 실패하면 메시지.
    pub fn export_selected_sound(&mut self) -> Result<PathBuf, String> {
        let path = self
            .selected
            .clone()
            .ok_or_else(|| "선택된 노드가 없다".to_owned())?;
        let sound = self
            .document
            .as_ref()
            .and_then(|document| document.sound_at(&path))
            .ok_or_else(|| "사운드 노드가 아니다".to_owned())?;

        let extracted = {
            let document = self
                .document
                .as_mut()
                .ok_or_else(|| "문서가 없다".to_owned())?;
            let image = document.open_image_for(&path)?;
            image
                .extract_sound(&sound)
                .map_err(|err| format!("사운드를 추출하지 못했다: {err}"))?
        };

        std::fs::create_dir_all(&self.export_dir)
            .map_err(|err| format!("저장 폴더를 만들지 못했다: {err}"))?;
        let stem = sanitize_file_stem(&path.display(), "sound");
        let target = unique_export_path(
            &self.export_dir,
            &format!("{stem}.{}", extracted.extension()),
        );
        std::fs::write(&target, &extracted.bytes)
            .map_err(|err| format!("사운드를 저장하지 못했다: {err}"))?;

        self.last_export = Some(target.clone());
        self.status = format!("사운드를 저장했다: {}", target.display());
        Ok(target)
    }

    /// 최근 연 문서(최신이 앞).
    #[must_use]
    pub fn recent(&self) -> &[PathBuf] {
        &self.settings.recent
    }

    /// 최근 목록을 비우고 저장한다.
    pub fn clear_recent(&mut self) {
        self.settings.clear_recent();
        self.save_settings();
        self.status = "최근 문서 목록을 비웠다".to_owned();
    }

    /// 설정을 파일에 저장한다(경로가 없으면 메모리에만 둔다).
    ///
    /// 볼륨·비교 옵션·내보내기 폴더는 화면 상태가 정본이므로 저장 직전에 옮겨 담는다.
    pub fn save_settings(&mut self) {
        self.settings.volume = self.audio.volume();
        self.settings.only_changes = self.only_changes;
        self.settings.export_dir = Some(self.export_dir.clone());
        let Some(path) = self.settings_path.clone() else {
            return;
        };
        if let Err(error) = self.settings.save(&path) {
            self.status = format!("설정을 저장하지 못했다: {error}");
        }
    }

    /// 파일/폴더 대화상자를 연다(지금 문서 → 최근 문서 → 현재 폴더 순으로 시작 위치).
    pub fn open_dialog(&mut self, mode: DialogMode) {
        let start = self
            .document()
            .map(|document| document.path().to_path_buf())
            .or_else(|| self.settings.recent.first().cloned())
            .unwrap_or_else(|| std::env::current_dir().unwrap_or_else(|_| PathBuf::from(".")));
        self.dialog.open(mode, &start);
    }

    /// 대화상자가 고른 경로를 연다. 성공하면 대화상자를 닫는다.
    ///
    /// # Errors
    ///
    /// [`AppState::open_path`]와 같은 메시지(실패하면 대화상자는 열린 채로 오류를 보여 준다).
    pub fn confirm_dialog(&mut self) -> Result<(), String> {
        let Some(path) = self.dialog.confirm() else {
            return Err("열 파일이나 폴더를 고르세요".to_owned());
        };
        match self.open_path(&path) {
            Ok(()) => {
                self.dialog.close();
                Ok(())
            }
            Err(error) => {
                self.dialog.report_error(format!("열지 못했다: {error}"));
                self.status = format!("열기 실패: {error}");
                Err(error)
            }
        }
    }

    /// CharaSim 탭의 미리보기를 최신 선택에 맞춘다.
    ///
    /// 같은 선택이면 다시 그리지 않는다. 카드가 없는 문서(String.wz·UI.wz …)나 실패한 노드는
    /// `cache_key`를 기록해 매 프레임 탐색을 되풀이하지 않는다. 문자열 사전은 워커 스레드가
    /// 읽으며(`CharaSimState::ensure_linker`), 아직 준비되지 않았으면 이번 프레임은 비우고
    /// 돌아간다(다음 프레임에 이어서 만든다).
    pub fn refresh_charsim(&mut self, ctx: &egui::Context) {
        let Some(path) = self.selected.clone() else {
            self.charsim.clear();
            return;
        };
        let key = path.key();
        if self.charsim.cache_key() == Some(key.as_str()) {
            return;
        }
        self.charsim.clear();
        self.charsim.poll_linker();

        let document_path = {
            let Some(document) = self.document.as_ref() else {
                return;
            };
            if document.node(&path).is_none() {
                return;
            }
            document.path().to_path_buf()
        };

        let Some(area) = self
            .document
            .as_ref()
            .and_then(|document| charsim::area_of(document, &path))
        else {
            // 이 문서에는 카드가 없다(예: `String.wz`). 같은 선택에서 다시 찾지 않는다.
            self.charsim.remember(&key);
            return;
        };

        self.charsim.ensure_data_root(&document_path);
        self.charsim.ensure_linker(&document_path);
        self.charsim.ensure_font();
        if self.charsim.linker_loading() {
            // 워커가 끝나면 다음 프레임이 이어서 만든다(탭이 재그리기를 요청한다).
            return;
        }

        let Self {
            document, charsim, ..
        } = self;
        let Some(document) = document.as_mut() else {
            return;
        };
        charsim::build_card(document, charsim, &path, area, &document_path, ctx, &key);
    }

    /// CharaSim 미리보기를 `export_dir/<이름>.png`로 저장한다(EXP-02).
    ///
    /// 이름이 같은 카드가 이미 있으면 `-2`, `-3` …을 붙여 **앞 파일을 덮어쓰지 않는다**.
    ///
    /// # Errors
    ///
    /// 미리보기가 없거나 인코드·파일 쓰기가 실패하면 메시지.
    pub fn export_charsim_png(&mut self) -> Result<PathBuf, String> {
        let preview = self
            .charsim
            .preview
            .as_ref()
            .ok_or_else(|| "CharaSim 미리보기가 없다".to_owned())?;
        let bytes = preview
            .image
            .to_png()
            .map_err(|error| format!("PNG를 만들지 못했다: {error}"))?;
        let name = CharaSimState::png_name(preview);

        std::fs::create_dir_all(&self.export_dir)
            .map_err(|error| format!("저장 폴더를 만들지 못했다: {error}"))?;
        let target = unique_export_path(&self.export_dir, &name);
        std::fs::write(&target, &bytes)
            .map_err(|error| format!("PNG를 저장하지 못했다: {error}"))?;

        self.last_export = Some(target.clone());
        self.status = format!(
            "툴팁 PNG를 저장했다: {} ({}×{}, {}바이트)",
            target.display(),
            preview.width,
            preview.height,
            bytes.len()
        );
        Ok(target)
    }

    // -----------------------------------------------------------------------
    // EasyComparer (CHR-11)
    // -----------------------------------------------------------------------

    /// 지금 선택을 A/B 스냅샷으로 고정한다.
    ///
    /// # Errors
    ///
    /// 문서가 없거나, 선택이 이미지가 아니거나, 모델을 찾지 못하면 메시지.
    pub fn compare_capture(&mut self, side: CompareSide) -> Result<(), String> {
        let Some(path) = self.selected.clone() else {
            return Err("선택된 노드가 없다".to_owned());
        };
        let doc_path = self
            .document
            .as_ref()
            .map(|document| document.path().to_path_buf())
            .ok_or_else(|| "열린 문서가 없다".to_owned())?;
        self.charsim.ensure_linker(&doc_path);
        self.charsim.poll_linker();
        let Some(document) = self.document.as_mut() else {
            return Err("열린 문서가 없다".to_owned());
        };
        let area = charsim::area_of(document, &path)
            .ok_or_else(|| "이 문서에는 비교할 카드가 없다".to_owned())?;
        let snapshot = charsim::snapshot(document, &self.charsim, &path, area)?;
        let label = snapshot.label();
        self.easycompare.set(side, snapshot);
        // 좌우 합성 PNG를 위해 카드도 이때 그려 둔다(원본 `EasyComparer.SaveTooltip`).
        self.charsim.ensure_font();
        if let Ok((card, _title, _kind, grade)) =
            charsim::build::build(document, &mut self.charsim, &path, area, &doc_path)
        {
            let mut options = wcr_render::tooltip::PaintOptions::default();
            if let Some(grade) = grade {
                options.frame = wcr_render::tooltip::FrameStyle::for_grade(grade);
            }
            let image = wcr_render::tooltip::paint_card(&card, self.charsim.glyph(), &options);
            self.easycompare.set_card(side, image);
        }
        self.status = format!("{} 스냅샷: {label}", side.label());
        Ok(())
    }

    /// 비교 탭 미리보기를 최신 입력으로 다시 그린다(같은 입력이면 아무 것도 하지 않는다).
    pub fn refresh_compare(&mut self, ctx: &egui::Context) {
        if !self.easycompare.needs_paint() {
            return;
        }
        self.charsim.ensure_font();
        let glyph = self.charsim.glyph();
        if let Err(error) = self.easycompare.rebuild(ctx, glyph) {
            self.easycompare.error = Some(error);
        }
    }

    /// 비교 패널을 `export_dir`에 PNG로 저장한다.
    ///
    /// # Errors
    ///
    /// 그려진 패널이 없거나 인코드·파일 쓰기가 실패하면 메시지.
    pub fn export_compare_png(&mut self) -> Result<PathBuf, String> {
        let preview = self
            .easycompare
            .preview
            .as_ref()
            .ok_or_else(|| "비교 패널이 없다".to_owned())?;
        let bytes = preview
            .image
            .to_png()
            .map_err(|error| format!("PNG를 만들지 못했다: {error}"))?;
        let name = self.easycompare.png_name();
        std::fs::create_dir_all(&self.export_dir)
            .map_err(|error| format!("저장 폴더를 만들지 못했다: {error}"))?;
        let target = unique_export_path(&self.export_dir, &name);
        std::fs::write(&target, &bytes)
            .map_err(|error| format!("PNG를 저장하지 못했다: {error}"))?;
        self.last_export = Some(target.clone());
        self.status = format!("비교 PNG를 저장했다: {}", target.display());
        Ok(target)
    }

    /// A·B 카드를 좌우로 붙인 PNG를 저장한다(원본 `SaveTooltip`의 "구 | 신").
    ///
    /// # Errors
    ///
    /// 두 쪽 카드가 아직 없거나 인코드·파일 쓰기가 실패하면 메시지.
    pub fn export_compare_side_by_side_png(&mut self) -> Result<PathBuf, String> {
        let image = self
            .easycompare
            .side_by_side()
            .ok_or_else(|| "A·B를 모두 고정해야 좌우 합성을 만들 수 있다".to_owned())?;
        let bytes = image
            .to_png()
            .map_err(|error| format!("PNG를 만들지 못했다: {error}"))?;
        let stem = self
            .easycompare
            .png_name()
            .trim_end_matches(".png")
            .to_owned();
        let name = format!("{stem}_ab.png");
        std::fs::create_dir_all(&self.export_dir)
            .map_err(|error| format!("저장 폴더를 만들지 못했다: {error}"))?;
        let target = unique_export_path(&self.export_dir, &name);
        std::fs::write(&target, &bytes)
            .map_err(|error| format!("PNG를 저장하지 못했다: {error}"))?;
        self.last_export = Some(target.clone());
        self.status = format!(
            "좌우 합성 PNG를 저장했다: {} ({}×{})",
            target.display(),
            image.width,
            image.height
        );
        Ok(target)
    }

    // -----------------------------------------------------------------------
    // 카탈로그 · 일괄 내보내기 (Slice 3)
    // -----------------------------------------------------------------------

    /// 문자열 사전이 준비됐으면 카탈로그 목록을 갱신한다(안 바뀌면 그대로).
    pub fn refresh_catalog(&mut self) {
        if let Some(doc_path) = self
            .document
            .as_ref()
            .map(|document| document.path().to_path_buf())
        {
            self.charsim.ensure_linker(&doc_path);
        }
        self.charsim.poll_linker();
        self.catalog
            .rebuild_if_needed(&self.charsim.linker, self.charsim.linker_rev());
    }

    /// 카탈로그 항목의 모델 노드로 이동한다(미리보기는 CharaSim 탭이 만든다).
    ///
    /// # Errors
    ///
    /// 문서가 없거나 그 ID의 노드가 이 문서에 없으면 메시지.
    pub fn catalog_jump(&mut self, kind: CharaSimKind, id: i32) -> Result<(), String> {
        let Some(document) = self.document.as_ref() else {
            return Err("열린 문서가 없다".to_owned());
        };
        let path = crate::catalog::locate(document, kind, id).ok_or_else(|| {
            format!(
                "이 문서에서 {} {id}의 노드를 찾지 못했다 — 해당 세트를 열어야 한다",
                kind.label()
            )
        })?;
        self.jump_to(&path);
        self.status = format!("카탈로그: {} {id} — {}", kind.label(), path.display());
        Ok(())
    }

    /// 카탈로그에서 고른 항목을 비교 스냅샷으로 고정한다.
    ///
    /// # Errors
    ///
    /// [`Self::catalog_jump`]와 같다.
    pub fn catalog_capture(
        &mut self,
        kind: CharaSimKind,
        id: i32,
        side: CompareSide,
    ) -> Result<(), String> {
        self.catalog_jump(kind, id)?;
        self.compare_capture(side)
    }

    /// 카탈로그 종류를 바꾼다(다음 프레임에 목록을 다시 만든다).
    pub fn set_catalog_kind(&mut self, kind: CatalogKind) {
        if self.catalog.kind != kind {
            self.catalog.kind = kind;
            self.catalog.invalidate();
        }
    }

    /// 일괄 내보내기를 시작한다.
    ///
    /// # Errors
    ///
    /// 열린 문서가 없거나 이미 실행 중이거나 스레드를 만들지 못하면 메시지.
    pub fn start_batch(&mut self) -> Result<(), String> {
        if self.batch.running() {
            return Err("이미 내보내는 중이다".to_owned());
        }
        let document = self
            .document
            .as_ref()
            .map(|document| document.path().to_path_buf())
            .ok_or_else(|| "열린 문서가 없다".to_owned())?;
        let output = if self.batch.output.as_os_str().is_empty() {
            self.export_dir.join("tooltip-batch")
        } else {
            self.batch.output.clone()
        };
        let request = BatchRequest {
            document,
            folder: self.batch.folder.trim().to_owned(),
            filter: self.batch.filter,
            output: output.clone(),
            max_items: self.batch.max_items.max(1),
        };
        let session = BatchSession::spawn(request)?;
        self.batch.output = output.clone();
        self.batch.errors.clear();
        self.batch.error_count = 0;
        self.batch.progress = (0, 0, 0, 0);
        self.batch.last = None;
        self.batch.session = Some(session);
        self.batch.status = format!("내보내는 중… (저장 폴더: {})", output.display());
        Ok(())
    }

    /// 진행 상황을 읽고, 끝났으면 결과를 반영한다(프레임마다 한 번).
    pub fn poll_batch(&mut self) {
        let Some(session) = self.batch.session.as_ref() else {
            return;
        };
        self.batch.progress = session.progress().snapshot();
        let Some(result) = session.poll() else {
            return;
        };
        let final_progress = session.progress().snapshot();
        // `session`의 대여를 끝낸 뒤 세션을 버린다(드롭이 스레드를 join한다).
        self.batch.session = None;
        match result {
            Ok(done) => {
                self.batch.progress = (
                    final_progress.0,
                    final_progress.1,
                    done.written,
                    done.error_count,
                );
                self.batch.errors = done.errors;
                self.batch.error_count = done.error_count;
                self.batch.last = Some(format!(
                    "{}건 저장 · 오류 {}건 · 건너뜀 {}건 · {:.1}초{}",
                    done.written,
                    done.error_count,
                    done.skipped,
                    done.elapsed_ms as f64 / 1000.0,
                    if done.truncated {
                        " · 상한 도달"
                    } else {
                        ""
                    }
                ));
                self.batch.status = if done.cancelled {
                    format!("취소됨 — {}", self.batch.last.clone().unwrap_or_default())
                } else {
                    self.batch.last.clone().unwrap_or_default()
                };
                self.status = self.batch.status.clone();
            }
            Err(error) => {
                self.batch.progress = final_progress;
                self.batch.status = format!("내보내기 실패: {error}");
                self.status = self.batch.status.clone();
            }
        }
    }

    /// 선택한 캔버스를 `export_dir/<경로>.png`로 저장한다(EXP-02).
    ///
    /// RGBA8 디코드 결과를 [`wcr_core::export::encode_rgba8`]로 PNG 인코드한다.
    ///
    /// # Errors
    ///
    /// 캔버스가 아니거나, 디코드·인코드·파일 쓰기가 실패하면 메시지.
    pub fn export_selected_canvas_png(&mut self) -> Result<PathBuf, String> {
        let path = self
            .selected
            .clone()
            .ok_or_else(|| "선택된 노드가 없다".to_owned())?;
        let canvas = self
            .document
            .as_ref()
            .and_then(|document| document.canvas_at(&path))
            .ok_or_else(|| "캔버스 노드가 아니다".to_owned())?;

        let pixels = {
            let document = self
                .document
                .as_mut()
                .ok_or_else(|| "문서가 없다".to_owned())?;
            let image = document.open_image_for(&path)?;
            image
                .decode_canvas(&canvas)
                .map_err(|err| format!("캔버스를 디코드하지 못했다: {err}"))?
        };
        let bytes = wcr_core::export::encode_rgba8(pixels.width, pixels.height, &pixels.rgba8)
            .map_err(|err| format!("PNG를 만들지 못했다: {err}"))?;

        std::fs::create_dir_all(&self.export_dir)
            .map_err(|err| format!("저장 폴더를 만들지 못했다: {err}"))?;
        let stem = sanitize_file_stem(&path.display(), "canvas");
        let target = unique_export_path(&self.export_dir, &format!("{stem}.png"));
        std::fs::write(&target, &bytes).map_err(|err| format!("PNG를 저장하지 못했다: {err}"))?;

        self.last_export = Some(target.clone());
        self.status = format!(
            "PNG를 저장했다: {} ({}×{}, {}바이트)",
            target.display(),
            pixels.width,
            pixels.height,
            bytes.len()
        );
        Ok(target)
    }

    /// 선택한 사운드 노드를 재생한다(MAP-11).
    ///
    /// 같은 노드의 클립이 이미 올라와 있으면 이어서 재생한다. 다른 노드면 추출·디코드해 교체한다.
    ///
    /// # Errors
    ///
    /// 사운드 노드가 아니거나, 추출·디코드·백엔드 호출이 실패하면 메시지.
    pub fn play_selected_sound(&mut self) -> Result<(), String> {
        let path = self
            .selected
            .clone()
            .ok_or_else(|| "선택된 노드가 없다".to_owned())?;
        let key = path.key();
        if self.audio.clip_key() != Some(key.as_str()) {
            let clip = self.sound_clip(&path)?;
            self.audio.load(key, clip)?;
        }
        self.audio.play()?;
        self.status = format!("사운드: {}", self.audio.status_text());
        Ok(())
    }

    /// 사운드를 일시정지한다(재생 중이 아니면 아무 것도 하지 않는다).
    pub fn pause_sound(&mut self) {
        if let Err(error) = self.audio.pause() {
            self.status = format!("일시정지 실패: {error}");
            return;
        }
        self.status = format!("사운드: {}", self.audio.status_text());
    }

    /// 사운드를 정지한다(위치 0).
    pub fn stop_sound(&mut self) {
        self.audio.stop();
        self.status = format!("사운드: {}", self.audio.status_text());
    }

    /// 볼륨을 바꾼다(0.0~1.0).
    pub fn set_volume(&mut self, volume: f32) {
        self.audio.set_volume(volume);
        self.settings.volume = self.audio.volume();
    }

    /// 프레임 시간만큼 재생 위치를 진행시킨다(UI가 매 프레임 호출).
    pub fn tick_audio(&mut self, delta: std::time::Duration) {
        self.audio.tick(delta);
    }

    /// 실제 출력 장치가 있으면 cpal 백엔드로 바꾼다(MAP-11). 없으면 무음 모드를 유지한다.
    ///
    /// 테스트·헤드리스는 [`AppState::empty`]의 무음 엔진을 그대로 써서 결정적이고,
    /// **앱 실행 경로만** 이 함수를 부른다. 볼륨은 유지한다.
    ///
    /// 장치가 열렸으면 백엔드 이름을, 아니면 `None`을 돌려준다.
    pub fn enable_device_audio(&mut self) -> Option<String> {
        let volume = self.audio.volume();
        self.audio = AudioEngine::with_device(volume);
        if !self.audio.device_available() {
            return None;
        }
        Some(self.audio.backend_name().to_owned())
    }

    /// 노드의 사운드를 재생 가능한 클립으로 만든다(`Sound_DX8` 추출 → 포맷 판정).
    fn sound_clip(&mut self, path: &NodePath) -> Result<AudioClip, String> {
        let sound = self
            .document
            .as_ref()
            .and_then(|document| document.sound_at(path))
            .ok_or_else(|| "사운드 노드가 아니다".to_owned())?;
        let extracted = {
            let document = self
                .document
                .as_mut()
                .ok_or_else(|| "문서가 없다".to_owned())?;
            let image = document.open_image_for(path)?;
            image
                .extract_sound(&sound)
                .map_err(|err| format!("사운드를 추출하지 못했다: {err}"))?
        };
        let format = match extracted.kind {
            WzSoundType::Mp3 => AudioFormat::Mp3,
            WzSoundType::Pcm => AudioFormat::Wav,
            WzSoundType::Binary | WzSoundType::Unknown => AudioFormat::Other,
        };
        Ok(AudioClip::new(path.display(), format, extracted.bytes))
    }

    /// 비교 탭 "바뀐 항목만" 토글을 바꾸고 설정에 저장한다.
    pub fn set_only_changes(&mut self, only_changes: bool) {
        self.only_changes = only_changes;
        // 비교 탭의 종류 필터와 같은 뜻이 되게 맞춘다(변경만 = 추가·제거 숨김).
        self.compare.show = [true, !only_changes, !only_changes];
        self.settings.only_changes = only_changes;
        self.save_settings();
    }

    /// 검색 결과(슬래시 포함 노드명 포함)로 트리를 연 뒤 이동한다.
    pub fn jump_to_search_hit(&mut self, hit: &wcr_core::query::SearchHit) {
        let resolved = self
            .document
            .as_mut()
            .and_then(|doc| path_from_hit_indices(doc, &hit.indices))
            .unwrap_or_else(|| crate::tabs::search::path_from_hit(hit));
        self.jump_to(&resolved);
    }
}

/// 검색 결과의 `indices`만을 따라 문서에서 실제 `NodePath`를 복원한다(노드 이름에 `/`가 있어도 안전).
fn path_from_hit_indices(document: &mut Document, indices: &[usize]) -> Option<NodePath> {
    let mut path = NodePath::root();
    for &index in indices {
        let child_name = {
            let children = document.children(&path)?;
            children.get(index)?.name.clone()
        };
        path = path.join(index, child_name);
        if document.is_image_node(&path) && document.ensure_open(&path).is_err() {
            return None;
        }
    }
    Some(path)
}

/// 캔버스 포맷 코드의 이름(원본 `Wz_TextureFormat`).
fn texture_format_name(code: i32) -> &'static str {
    match code {
        1 => "ARGB4444",
        2 => "ARGB8888",
        257 => "ARGB1555",
        513 => "RGB565",
        769 => "R16",
        1026 => "DXT3",
        2050 => "DXT5",
        2304 => "A8",
        2562 => "RGBA1010102",
        4097 => "DXT1",
        4098 => "BC7",
        4100 => "RGBA32F",
        _ => "알 수 없는 포맷",
    }
}

/// MCV 헤더를 프로퍼티 표 줄로 만든다(WZ-09). 디코드는 하지 않는다.
fn video_rows(header: &wcr_wz::McvHeader, rows: &mut Vec<(String, String)>) {
    rows.push(("코덱".to_owned(), header.four_cc_text()));
    rows.push((
        "크기".to_owned(),
        format!("{} × {}", header.width, header.height),
    ));
    rows.push(("프레임".to_owned(), header.frame_count().to_string()));
    rows.push(("MCV 플래그".to_owned(), header.data_flag.describe()));
    rows.push((
        "재생 시간".to_owned(),
        format_nanos_ms(header.duration_ns()),
    ));
    if let Some(first) = header.frames.first() {
        rows.push(("첫 프레임 지연".to_owned(), format_nanos_ms(first.delay_ns)));
    }
}

/// 나노초를 `123.456ms`처럼 적는다(정수 ms면 소수점 없이).
fn format_nanos_ms(nanos: i64) -> String {
    let sign = if nanos < 0 { "-" } else { "" };
    let magnitude = nanos.unsigned_abs();
    let millis = magnitude / 1_000_000;
    let rest = magnitude % 1_000_000;
    if rest == 0 {
        format!("{sign}{millis}ms")
    } else {
        let fraction = format!("{rest:06}");
        format!("{sign}{millis}.{}ms", fraction.trim_end_matches('0'))
    }
}

/// 사운드 종류의 표시 이름.
fn sound_type_name(kind: WzSoundType) -> &'static str {
    match kind {
        WzSoundType::Mp3 => "MP3",
        WzSoundType::Pcm => "PCM (WAV)",
        WzSoundType::Binary => "바이너리",
        WzSoundType::Unknown => "알 수 없음",
    }
}

/// 뷰어가 그릴 씬(맵 레이어 데모).
fn demo_scene() -> Scene {
    let mut scene = Scene::new();
    scene.push(SceneLayer::new(-10, "back"));
    scene.push(SceneLayer::new(0, "layer0"));
    scene.push(SceneLayer::new(5, "object"));
    scene.push(SceneLayer::new(10, "front"));
    scene
}

#[cfg(test)]
mod tests {
    use super::AppState;

    #[test]
    fn nanos_are_shown_as_milliseconds() {
        use super::format_nanos_ms;
        assert_eq!(format_nanos_ms(0), "0ms");
        assert_eq!(format_nanos_ms(120_000_000), "120ms");
        assert_eq!(format_nanos_ms(33_366_667), "33.366667ms");
        assert_eq!(format_nanos_ms(1_500_000), "1.5ms");
        assert_eq!(format_nanos_ms(-500_000), "-0.5ms");
        assert_eq!(format_nanos_ms(i64::MIN), "-9223372036854.775808ms");
    }
    use crate::export_path::sanitize_file_stem;
    use crate::path::NodePath;
    use wcr_wz::testkit;

    fn temp_file(name: &str, bytes: &[u8]) -> std::path::PathBuf {
        use std::sync::atomic::{AtomicU64, Ordering};
        // 시각만으로는 병렬 테스트가 같은 폴더를 받아 서로의 픽스처를 지울 수 있다(맥 해상도 ~1µs).
        static COUNTER: AtomicU64 = AtomicU64::new(0);
        let dir = std::env::temp_dir().join(format!(
            "wcr-app-state-{}-{}",
            std::process::id(),
            COUNTER.fetch_add(1, Ordering::Relaxed)
        ));
        std::fs::create_dir_all(&dir).expect("temp dir");
        let path = dir.join(name);
        std::fs::write(&path, bytes).expect("fixture write");
        path
    }

    fn child_path(state: &AppState, parent: &NodePath, name: &str) -> NodePath {
        let children = state
            .document()
            .and_then(|document| document.children(parent))
            .expect("자식 목록");
        let index = children
            .iter()
            .position(|child| child.name == name)
            .expect(name);
        parent.join(index, name)
    }

    #[test]
    fn opening_wz_selects_root_and_lists_children() {
        let path = temp_file(testkit::WZ_FILE_NAME, &testkit::sample_wz_bytes());
        let mut state = AppState::empty();
        state.open_path(&path).expect("open");

        assert!(state.selected.as_ref().is_some_and(NodePath::is_root));
        assert!(state.expanded.contains(&NodePath::root()));
        assert!(state.status.contains("열림"));

        let root = state.selection_info().expect("루트 정보");
        assert!(root.children.is_some());
        assert_eq!(root.name, "String.wz");

        std::fs::remove_dir_all(path.parent().expect("parent")).ok();
    }

    #[test]
    fn select_expands_ancestors_and_opens_image_node() {
        let path = temp_file(testkit::WZ_FILE_NAME, &testkit::sample_wz_bytes());
        let mut state = AppState::empty();
        state.open_path(&path).expect("open");
        let mob = child_path(&state, &NodePath::root(), "Mob.img");

        let children = state
            .document()
            .and_then(|document| document.children(&mob));
        assert!(children.is_none(), "선택 전에는 이미지 안이 안 보인다");

        state.select(&mob);
        assert!(state.expanded.contains(&mob));
        assert_eq!(state.selected.as_ref(), Some(&mob));

        let info = state.selection_info().expect("이미지 노드 정보");
        assert!(info.image_openable);
        assert!(info.children.is_some_and(|count| count > 0));

        std::fs::remove_dir_all(path.parent().expect("parent")).ok();
    }

    #[test]
    fn duplicate_names_have_distinct_paths_and_values() {
        let path = temp_file(testkit::WZ_FILE_NAME, &testkit::sample_wz_bytes());
        let mut state = AppState::empty();
        state.open_path(&path).expect("open");
        let mob = child_path(&state, &NodePath::root(), "Mob.img");
        state.select(&mob);

        let children = state
            .document()
            .and_then(|document| document.children(&mob))
            .expect("Mob.img 자식")
            .to_vec();
        let duplicates: Vec<(usize, &wcr_wz::WzNode)> = children
            .iter()
            .enumerate()
            .filter(|(_, node)| node.name == "dup")
            .collect();
        assert_eq!(duplicates.len(), 2);

        let first = mob.join(duplicates[0].0, "dup");
        let second = mob.join(duplicates[1].0, "dup");
        assert_ne!(first.key(), second.key());

        state.select(&first);
        let first_info = state.selection_info().expect("첫 번째 dup");
        state.select(&second);
        let second_info = state.selection_info().expect("두 번째 dup");

        assert_ne!(first_info.summary, second_info.summary);
        assert!(second_info.rows.iter().any(|(key, _)| key == "중복 이름"));

        std::fs::remove_dir_all(path.parent().expect("parent")).ok();
    }

    #[test]
    fn canvas_selection_builds_preview_texture() {
        let path = temp_file(testkit::WZ_FILE_NAME, &testkit::sample_wz_bytes());
        let mut state = AppState::empty();
        state.open_path(&path).expect("open");
        let mob = child_path(&state, &NodePath::root(), "Mob.img");
        state.select(&mob);
        let icon = child_path(&state, &mob, testkit::WZ_CANVAS_NODE);
        state.select(&icon);

        let info = state.selection_info().expect("캔버스 정보");
        assert!(info.canvas.is_some());

        let ctx = egui::Context::default();
        state.sync_preview(&ctx);
        let preview = state.preview.ready().expect("미리보기 텍스처");
        assert_eq!((preview.width, preview.height), (8, 8));
        assert!(state.preview.error().is_none());

        std::fs::remove_dir_all(path.parent().expect("parent")).ok();
    }

    #[test]
    fn sound_export_writes_extracted_bytes() {
        let path = temp_file(testkit::WZ_FILE_NAME, &testkit::sample_wz_bytes());
        let mut state = AppState::empty();
        state.open_path(&path).expect("open");
        state.export_dir = path.parent().expect("parent").join("export");
        let mob = child_path(&state, &NodePath::root(), "Mob.img");
        state.select(&mob);
        let sfx = child_path(&state, &mob, "sfx");
        state.select(&sfx);

        let written = state.export_selected_sound().expect("사운드 저장");
        assert!(written.is_file());
        let bytes = std::fs::read(&written).expect("저장 파일 읽기");
        assert!(bytes.starts_with(b"RIFF"), "PCM은 WAV 헤더가 붙는다");

        std::fs::remove_dir_all(path.parent().expect("parent")).ok();
    }

    #[test]
    fn broken_image_reports_error_only_for_that_node() {
        let path = temp_file(testkit::WZ_FILE_NAME, &testkit::sample_wz_bytes());
        let mut state = AppState::empty();
        state.open_path(&path).expect("open");
        let broken = child_path(&state, &NodePath::root(), "Broken.img");

        state.select(&broken);
        let info = state.selection_info().expect("깨진 이미지 정보");
        assert!(info.image_error.is_some());

        // 다른 노드는 여전히 정상이다.
        let mob = child_path(&state, &NodePath::root(), "Mob.img");
        state.select(&mob);
        assert!(
            state
                .selection_info()
                .expect("정상 이미지")
                .image_error
                .is_none()
        );

        std::fs::remove_dir_all(path.parent().expect("parent")).ok();
    }

    #[test]
    fn filter_text_is_kept_but_starts_empty() {
        let mut state = AppState::empty();
        assert!(state.filter.is_empty());
        state.filter = "dup".to_owned();
        assert_eq!(state.filter, "dup");
    }

    #[test]
    fn export_names_are_sanitized() {
        assert_eq!(sanitize_file_stem("Mob.img/sfx", "sound"), "Mob.img_sfx");
        assert_eq!(sanitize_file_stem("사운드 1", "sound"), "사운드_1");
        assert_eq!(sanitize_file_stem("///", "sound"), "___");
    }

    #[test]
    fn failed_canvas_preview_caches_by_key_and_revision() {
        let path = temp_file(testkit::WZ_FILE_NAME, &testkit::sample_wz_bytes());
        let mut state = AppState::empty();
        state.open_path(&path).expect("open");
        let mob = child_path(&state, &NodePath::root(), "Mob.img");
        state.select(&mob);
        let icon = child_path(&state, &mob, testkit::WZ_CANVAS_NODE);
        state.select(&icon);

        let rev = state.document().expect("doc").revision();
        state.preview = super::PreviewState::Failed {
            key: icon.key(),
            revision: rev,
            error: "cached decode error".to_owned(),
        };
        let ctx = egui::Context::default();
        state.sync_preview(&ctx);
        assert_eq!(
            state.preview.error(),
            Some("cached decode error"),
            "같은 키·리비전에서는 실패 캐시를 재사용해야 한다"
        );

        // 문서 리비전이 바뀌면 다시 시도해 실제 텍스처를 만든다.
        state.bump_document_revision();
        state.sync_preview(&ctx);
        assert!(state.preview.is_ready());
        assert!(state.preview.error().is_none());

        std::fs::remove_dir_all(path.parent().expect("parent")).ok();
    }

    #[test]
    fn selection_info_caches_until_revision_or_selection_changes() {
        let path = temp_file(testkit::WZ_FILE_NAME, &testkit::sample_wz_bytes());
        let mut state = AppState::empty();
        state.open_path(&path).expect("open");
        let mob = child_path(&state, &NodePath::root(), "Mob.img");
        state.select(&mob);

        let first = state.selection_info().expect("first");
        assert_eq!(first.name, "Mob.img");
        if let Some((_, _, cached)) = state.selection_cache.as_mut() {
            cached.summary = "cached-marker".to_owned();
        }
        let second = state.selection_info().expect("second hit");
        assert_eq!(
            second.summary, "cached-marker",
            "같은 (선택, 리비전)에서는 재계산 없이 캐시를 돌려줘야 한다"
        );

        state.bump_document_revision();
        let third = state.selection_info().expect("recomputed");
        assert_ne!(third.summary, "cached-marker");

        std::fs::remove_dir_all(path.parent().expect("parent")).ok();
    }

    #[test]
    fn open_path_clears_audio_search_batch_and_keeps_font_cache() {
        let path = temp_file(testkit::WZ_FILE_NAME, &testkit::sample_wz_bytes());
        let mut state = AppState::empty();
        state.open_path(&path).expect("open");
        let mob = child_path(&state, &NodePath::root(), "Mob.img");
        state.select(&mob);
        let sfx = child_path(&state, &mob, "sfx");
        state.select(&sfx);
        state.play_selected_sound().expect("사운드 재생");
        assert!(state.audio.clip().is_some());

        state.search.error = Some("이전 검색 오류".to_owned());
        state.batch.last = Some("이전 일괄 작업".to_owned());
        // 이전 문서의 비교 결과·스킵 선택은 새 문서로 넘어가지 않는다(Minor).
        state.compare.result = Some(wcr_core::compare::tree::DiffResult::default());
        state.compare.settings.skip.insert("String".to_owned());
        state.charsim.ensure_font();
        assert!(state.charsim.font_checked());
        let prev_rev = state.charsim.linker_rev();

        state.open_path(&path).expect("reopen");
        assert!(state.audio.clip().is_none());
        assert_eq!(
            state.audio.state(),
            wcr_render::audio::PlaybackState::Stopped
        );
        assert!(state.search.error.is_none());
        assert!(state.batch.last.is_none());
        assert!(state.compare.result.is_none(), "이전 비교 결과가 남았다");
        assert!(
            state.compare.settings.skip.is_empty(),
            "이전 스킵 선택이 남았다"
        );
        assert!(state.charsim.font_checked());
        assert!(state.charsim.preview.is_none());
        assert_ne!(state.charsim.linker_rev(), prev_rev);

        std::fs::remove_dir_all(path.parent().expect("parent")).ok();
    }

    #[test]
    fn jump_to_search_hit_uses_indices_even_when_path_contains_extra_slashes() {
        let path = temp_file(testkit::WZ_FILE_NAME, &testkit::sample_wz_bytes());
        let mut probe = crate::document::Document::open(&path).expect("probe");
        let mob_index = probe
            .root()
            .children
            .iter()
            .position(|node| node.name == "Mob.img")
            .expect("Mob.img");
        let mob_probe = NodePath::root().join(mob_index, "Mob.img");
        probe.ensure_open(&mob_probe).expect("open Mob.img");
        let dup_index = probe
            .children(&mob_probe)
            .expect("Mob.img 자식")
            .iter()
            .position(|node| node.name == "dup")
            .expect("dup");
        drop(probe);

        let mut state = AppState::empty();
        state.open_path(&path).expect("open");
        let hit = wcr_core::query::SearchHit {
            name_path: "Mob.img/name/with/slashes".to_owned(),
            indices: vec![mob_index, dup_index],
            type_name: "Int".to_owned(),
            value: String::new(),
        };
        state.jump_to_search_hit(&hit);
        assert_eq!(state.selected, Some(mob_probe.join(dup_index, "dup")));

        std::fs::remove_dir_all(path.parent().expect("parent")).ok();
    }

    #[test]
    fn export_selected_canvas_and_sound_avoid_overwriting_existing_files() {
        let path = temp_file(testkit::WZ_FILE_NAME, &testkit::sample_wz_bytes());
        let mut state = AppState::empty();
        state.open_path(&path).expect("open");
        state.export_dir = path.parent().expect("parent").join("exports");

        let mob = child_path(&state, &NodePath::root(), "Mob.img");
        state.select(&mob);
        let sfx = child_path(&state, &mob, "sfx");
        state.select(&sfx);
        let s1 = state.export_selected_sound().expect("첫 사운드 저장");
        let s2 = state.export_selected_sound().expect("둘째 사운드 저장");
        assert_ne!(s1, s2);
        assert!(s1.is_file() && s2.is_file());
        assert!(
            s2.file_name()
                .and_then(|name| name.to_str())
                .is_some_and(|name| name.ends_with("-1.wav")),
            "두 번째 사운드 이름이 겹친다: {}",
            s2.display()
        );

        let icon = child_path(&state, &mob, testkit::WZ_CANVAS_NODE);
        state.select(&icon);
        let p1 = state.export_selected_canvas_png().expect("첫 PNG 저장");
        let p2 = state.export_selected_canvas_png().expect("둘째 PNG 저장");
        assert_ne!(p1, p2);
        assert!(p1.is_file() && p2.is_file());
        assert!(
            p2.file_name()
                .and_then(|name| name.to_str())
                .is_some_and(|name| name.ends_with("-1.png")),
            "두 번째 PNG 이름이 겹친다: {}",
            p2.display()
        );

        std::fs::remove_dir_all(path.parent().expect("parent")).ok();
    }

    #[test]
    fn sanitize_file_stem_escapes_windows_device_names() {
        assert_eq!(sanitize_file_stem("CON", "export"), "CON_");
        assert_eq!(sanitize_file_stem("aux.txt", "export"), "aux_.txt");
        assert_eq!(sanitize_file_stem("", "export"), "export");
    }
}
