//! 화면 상태. UI와 데이터를 분리해 두면 `egui_kittest`가 상태를 직접 검사할 수 있다.
//!
//! 문서(`Document`)는 테스트가 파일에서 열고, 이 구조체는 **선택·펼침·검색·미리보기**만 들고 있다.
//! 선택과 펼침은 이름이 아니라 [`NodePath`]로 관리하므로 같은 이름의 노드가 여럿 있어도 섞이지 않는다.

use std::collections::HashSet;
use std::fmt;
use std::path::{Path, PathBuf};

use egui::TextureHandle;
use wcr_core::{Difference, StringLinker};
use wcr_render::Scene;
use wcr_render::SceneLayer;
use wcr_render::audio::{AudioClip, AudioEngine, AudioFormat};
use wcr_wz::texture::decode::DecodedPixels;
use wcr_wz::{WzCanvas, WzNode, WzSound, WzSoundType, WzValue};

use crate::charsim::{self, CharaSimKind, CharaSimState};
use crate::dialog::{DialogMode, FileDialog};
use crate::document::{Document, UolInfo};
use crate::fixture;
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
    /// 선택 노드가 캔버스일 때의 미리보기.
    pub preview: Option<CanvasPreview>,
    /// 미리보기 실패 메시지(그 노드만 실패한다).
    pub preview_error: Option<String>,
    /// 사운드 내보내기 폴더.
    pub export_dir: PathBuf,
    /// 마지막으로 저장한 파일.
    pub last_export: Option<PathBuf>,
    /// 비교 기준(구 버전, 스타터 데모).
    pub base: WzNode,
    /// 비교 대상(신 버전, 스타터 데모).
    pub target: WzNode,
    /// 문자열 사전(`string.wz`).
    pub linker: StringLinker,
    /// CharaSim 탭 상태(툴팁 카드 미리보기·문자열 사전).
    pub charsim: CharaSimState,
    /// MapRender 탭 상태(맵 합성·카메라 — MAP-01~04).
    pub maprender: MapRenderState,
    /// 마지막 비교 결과.
    pub differences: Vec<Difference>,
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
        let mut linker = StringLinker::new();
        linker.insert(
            wcr_core::string_linker::StringTable::Mob,
            100_100,
            wcr_core::string_linker::StringResult {
                name: "달팽이".to_owned(),
                ..Default::default()
            },
        );
        linker.insert(
            wcr_core::string_linker::StringTable::Mob,
            100_101,
            wcr_core::string_linker::StringResult {
                name: "파란 달팽이".to_owned(),
                ..Default::default()
            },
        );

        Self {
            document: None,
            selected: None,
            expanded: HashSet::new(),
            filter: String::new(),
            open_path_input: String::new(),
            status: "문서를 열지 않았습니다 — 위 경로 칸에 .wz·.ms 파일이나 폴더를 넣고 '열기'를 누르세요."
                .to_owned(),
            preview: None,
            preview_error: None,
            export_dir: std::env::temp_dir().join("wcr-export"),
            last_export: None,
            base: fixture::demo_tree(),
            target: fixture::demo_tree_next(),
            linker,
            charsim: CharaSimState::default(),
            maprender: MapRenderState::default(),
            differences: Vec::new(),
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
        self.search.cancel();
        self.expanded.clear();
        self.expanded.insert(NodePath::root());
        self.selected = Some(NodePath::root());
        self.filter.clear();
        self.tree = VisibleTree::default();
        self.pending_jump = None;
        self.expanded_rev = self.expanded_rev.wrapping_add(1);
        self.preview = None;
        self.preview_error = None;
        self.last_export = None;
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
        self.selected = Some(path.clone());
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

    /// 펼치기/접기. 이미지 노드를 펼칠 때는 이미지를 연다.
    pub fn toggle(&mut self, path: &NodePath) {
        if self.expanded.remove(path) {
            // 접기도 펼침 집합을 바꾸므로 평탄화 캐시를 무효화해야 한다
            // (예전에는 펼칠 때만 올려서 접은 뒤에도 자식 행이 남았다).
            self.expanded_rev = self.expanded_rev.wrapping_add(1);
            return;
        }
        if let Some(document) = self.document.as_mut() {
            let _ = document.ensure_open(path);
        }
        self.expanded.insert(path.clone());
        self.expanded_rev = self.expanded_rev.wrapping_add(1);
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
        let paths = document.collect_paths(EXPAND_ALL_LIMIT);
        let containers: Vec<NodePath> = paths
            .into_iter()
            .filter(|path| !document.is_image_node(path))
            .collect();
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
        let paths: Vec<NodePath> = self.expanded.iter().cloned().collect();
        let Some(document) = self.document.as_mut() else {
            return false;
        };
        // 펼쳐 둔 이미지·선택 경로는 LRU 축출에서 지킨다(화면이 접히지 않게).
        let mut pinned: Vec<String> = paths.iter().map(NodePath::key).collect();
        if let Some(selected) = self.selected.as_ref() {
            for depth in 0..=selected.len() {
                pinned.push(selected.prefix(depth).key());
            }
        }
        document.set_pinned(pinned);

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
        let Some(canvas) = self
            .document
            .as_ref()
            .and_then(|document| document.canvas_at(&path))
        else {
            self.clear_preview();
            return;
        };

        let key = path.key();
        if self
            .preview
            .as_ref()
            .is_some_and(|preview| preview.key == key)
        {
            return;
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
                self.preview = Some(CanvasPreview {
                    key,
                    handle,
                    width: pixels.width,
                    height: pixels.height,
                });
                self.preview_error = None;
            }
            Err(message) => {
                self.preview = None;
                self.preview_error = Some(message);
            }
        }
    }

    fn clear_preview(&mut self) {
        self.preview = None;
        self.preview_error = None;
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
        let stem = sanitize_file_stem(&path.display());
        let target = self
            .export_dir
            .join(format!("{stem}.{}", extracted.extension()));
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

    /// CharaSim 탭의 미리보기를 최신 선택에 맞춘다(장비/아이템 노드만).
    ///
    /// 같은 선택이면 다시 그리지 않는다. 장비/아이템이 아니면 미리보기를 비우고 조용히 돌아간다.
    /// 문자열 사전은 워커 스레드가 읽으며(`CharaSimState::ensure_linker`), 아직 준비되지 않았으면
    /// 이번 프레임은 비우고 돌아간다(다음 프레임에 이어서 만든다).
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

        let (name, document_title, document_path, root_name) = {
            let Some(document) = self.document.as_ref() else {
                return;
            };
            let Some(node) = document.node(&path) else {
                return;
            };
            let root_name = path.steps().next().map(|step| step.name.clone());
            (
                node.name.clone(),
                document.title().to_owned(),
                document.path().to_path_buf(),
                root_name,
            )
        };

        let image_name = self
            .document
            .as_ref()
            .and_then(|document| document.image_ancestor(&path))
            .and_then(|(image_path, _)| {
                self.document
                    .as_ref()
                    .and_then(|document| document.node(&image_path))
                    .map(|node| node.name.clone())
            });
        let Some(area) =
            charsim::detect_area(&document_title, root_name.as_deref(), image_name.as_deref())
        else {
            return;
        };
        // 세트가 종류를 정본으로 정하되, `Item` 세트 안의 1xxxxxx(픽스처)만 장비로 되돌린다.
        // 이름이 숫자가 아닌 깊은 노드(예: `info/price`)는 위로 올라가 모델을 찾으므로 그대로 둔다.
        let kind =
            charsim::classify_in_area(area, &name).map_or_else(|| area.kind(), |(kind, _)| kind);

        self.charsim.ensure_data_root(&document_path);
        self.charsim.ensure_linker(&document_path);
        self.charsim.ensure_font();
        if self.charsim.linker_loading() {
            return;
        }

        let Self {
            document, charsim, ..
        } = self;
        let Some(document) = document.as_mut() else {
            return;
        };

        let built = (|| -> Result<(wcr_core::chara::tooltip::TooltipCard, String), String> {
            let (image_path, inner) = document
                .image_ancestor(&path)
                .ok_or_else(|| "이미지 노드가 아니다".to_owned())?;
            document.ensure_open(&image_path)?;
            let image = document.open_image_for(&path)?;
            let inner_path = inner.name_path();
            let image_name = image_path
                .last()
                .map_or(String::new(), |step| step.name.clone());
            let Some((model_path, id)) =
                charsim::find_model_root(kind, &image.root, &image_name, &inner_path)
            else {
                return Err(format!(
                    "{}에서 {} 모델을 찾지 못했다 (선택: {}, 이미지 루트 '{}({}자식)', 안쪽 '{}')",
                    image_path.key(),
                    kind.label(),
                    name,
                    image.root.name,
                    image.root.children.len(),
                    inner_path
                ));
            };
            let root = if model_path.is_empty() {
                &image.root
            } else {
                image
                    .root
                    .find_path(&model_path)
                    .ok_or_else(|| format!("이미지 안에서 {model_path}를 찾지 못했다"))?
            };

            match kind {
                CharaSimKind::Gear => {
                    let gear = wcr_core::chara::Gear::from_node(id, root)
                        .map_err(|error| format!("장비를 읽지 못했다: {error}"))?;
                    let icon = charsim.icon(&document_path, root, image);
                    let req_level = gear.value(wcr_core::chara::GearPropType::ReqLevel);
                    let mut potentials = Vec::new();
                    for slot in &gear.option_slots {
                        if slot.option == 0 {
                            continue;
                        }
                        if let Some(potential) = charsim.potential(*slot, req_level)
                            && potential.applies_to(gear.gear_type)
                        {
                            potentials.push(potential);
                        }
                    }
                    let sources = wcr_core::chara::tooltip::GearCardSources {
                        icon,
                        potentials,
                        additional_potentials: Vec::new(),
                    };
                    let title = charsim
                        .linker
                        .eqp(id)
                        .map_or_else(|| format!("{id}"), |entry| entry.name.clone());
                    Ok((
                        wcr_core::chara::tooltip::gear_card_with_sources(
                            &gear,
                            &charsim.linker,
                            &sources,
                        ),
                        title,
                    ))
                }
                CharaSimKind::Item => {
                    let item = wcr_core::chara::Item::from_node(id, root)
                        .map_err(|error| format!("아이템을 읽지 못했다: {error}"))?;
                    let icon = charsim.icon(&document_path, root, image);
                    let title = charsim
                        .linker
                        .item(id)
                        .map_or_else(|| format!("{id}"), |entry| entry.name.clone());
                    Ok((
                        wcr_core::chara::tooltip::item_card_with_icon(&item, &charsim.linker, icon),
                        title,
                    ))
                }
                CharaSimKind::Skill => {
                    let skill = wcr_core::chara::Skill::from_node(id, root);
                    let max = skill.max_level().max(1);
                    charsim.skill_max = max;
                    if charsim.skill_level <= 0 {
                        charsim.skill_level = 1;
                    }
                    if charsim.skill_level > max {
                        charsim.skill_level = max;
                    }
                    let level = charsim.skill_level;
                    let text = charsim.linker.skill_text(id);
                    let title = text
                        .map(|text| text.name.clone())
                        .or_else(|| {
                            charsim
                                .linker
                                .get(wcr_core::string_linker::StringTable::Skill, id)
                                .map(|entry| entry.name.clone())
                        })
                        .unwrap_or_else(|| format!("{id}"));
                    Ok((
                        wcr_core::chara::tooltip::skill_card(&skill, text, level, &charsim.linker),
                        title,
                    ))
                }
                CharaSimKind::Mob => {
                    let mob = wcr_core::chara::Mob::from_node(id, root);
                    let portrait = charsim.mob_portrait(&document_path, root, image);
                    let locations = charsim.mob_locations(id);
                    let title = charsim
                        .linker
                        .mob(id)
                        .map_or_else(|| format!("{id}"), |entry| entry.name.clone());
                    Ok((
                        wcr_core::chara::tooltip::mob_card(
                            &mob,
                            &charsim.linker,
                            portrait,
                            &locations,
                        ),
                        title,
                    ))
                }
                CharaSimKind::Npc => {
                    let npc = wcr_core::chara::Npc::from_node(id, root);
                    let portrait = charsim.npc_portrait(&document_path, root, image);
                    let locations = charsim.npc_locations(id);
                    let title = charsim
                        .linker
                        .npc(id)
                        .map_or_else(|| format!("{id}"), |entry| entry.name.clone());
                    Ok((
                        wcr_core::chara::tooltip::npc_card(
                            &npc,
                            &charsim.linker,
                            portrait,
                            &locations,
                        ),
                        title,
                    ))
                }
                CharaSimKind::SetItem => {
                    let set = wcr_core::chara::SetItem::from_node(id, root);
                    // 세트 효과의 잠재 옵션 참조를 먼저 전부 해석한다(카드 빌더는 콜백만 쓴다).
                    let mut resolved = std::collections::BTreeMap::new();
                    for effect in set.effects.values() {
                        for prop in &effect.props {
                            let wcr_core::chara::setitem::SetItemEffectProp::Option(options) = prop
                            else {
                                continue;
                            };
                            for option in options {
                                if let Some(potential) = charsim.potential(*option, 0) {
                                    resolved.insert((option.option, option.level), potential);
                                }
                            }
                        }
                    }
                    let lookup = |option: wcr_core::chara::setitem::OptionRef| {
                        resolved.get(&(option.option, option.level)).cloned()
                    };
                    let title = set
                        .name
                        .clone()
                        .or_else(|| {
                            charsim
                                .linker
                                .get(wcr_core::string_linker::StringTable::SetItem, id)
                                .map(|entry| entry.name.clone())
                        })
                        .unwrap_or_else(|| format!("세트 {id}"));
                    Ok((
                        wcr_core::chara::tooltip::setitem_card(&set, &charsim.linker, &lookup),
                        title,
                    ))
                }
            }
        })();

        match built {
            Ok((card, title)) => {
                if let Err(error) = charsim.build_preview(ctx, &key, kind, card, title) {
                    charsim.error = Some(error);
                }
            }
            Err(error) => charsim.error = Some(error),
        }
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
        let stem = sanitize_file_stem(&path.display());
        let target = self.export_dir.join(format!("{stem}.png"));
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

    /// 비교를 다시 계산한다(스타터 데모 트리).
    pub fn recompute_diff(&mut self) {
        self.differences = wcr_core::diff(&self.base, &self.target);
        self.status = format!("비교 완료: 차이 {}건", self.differences.len());
    }
}

/// 같은 이름의 파일이 있으면 `-2`, `-3` …을 붙인 경로를 고른다(앞 파일을 덮어쓰지 않는다).
pub(crate) fn unique_export_path(dir: &std::path::Path, name: &str) -> PathBuf {
    let first = dir.join(name);
    if !first.exists() {
        return first;
    }
    let stem = name.strip_suffix(".png").unwrap_or(name);
    for sequence in 2..=9999 {
        let candidate = dir.join(format!("{stem}-{sequence}.png"));
        if !candidate.exists() {
            return candidate;
        }
    }
    let stamp = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|value| value.as_nanos())
        .unwrap_or(0);
    dir.join(format!("{stem}-{stamp}.png"))
}

/// `/`·공백·따옴표를 파일 이름에 안전한 글자로 바꾼다.
fn sanitize_file_stem(path: &str) -> String {
    let mut out = String::with_capacity(path.len());
    for ch in path.chars() {
        if ch.is_alphanumeric() || matches!(ch, '-' | '_' | '.') {
            out.push(ch);
        } else {
            out.push('_');
        }
    }
    if out.is_empty() {
        "sound".to_owned()
    } else {
        out
    }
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
    use super::{AppState, sanitize_file_stem};
    use crate::path::NodePath;
    use wcr_wz::testkit;

    fn temp_file(name: &str, bytes: &[u8]) -> std::path::PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "wcr-app-state-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|elapsed| elapsed.as_nanos())
                .unwrap_or_default()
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
        let preview = state.preview.as_ref().expect("미리보기 텍스처");
        assert_eq!((preview.width, preview.height), (8, 8));
        assert!(state.preview_error.is_none());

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
        assert_eq!(sanitize_file_stem("Mob.img/sfx"), "Mob.img_sfx");
        assert_eq!(sanitize_file_stem("사운드 1"), "사운드_1");
        assert_eq!(sanitize_file_stem("///"), "___");
    }
}
