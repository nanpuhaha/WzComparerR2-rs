//! 화면 상태. UI와 데이터를 분리해 두면 `egui_kittest`가 상태를 직접 검사할 수 있다.
//!
//! 문서(`Document`)는 테스트가 파일에서 열고, 이 구조체는 **선택·펼침·검색·미리보기**만 들고 있다.
//! 선택과 펼침은 이름이 아니라 [`NodePath`]로 관리하므로 같은 이름의 노드가 여럿 있어도 섞이지 않는다.

use std::collections::HashSet;
use std::fmt;
use std::path::{Path, PathBuf};

use egui::TextureHandle;
use wcr_core::{Difference, StringLinker};
use wcr_render::{Scene, SceneLayer};
use wcr_wz::texture::decode::DecodedPixels;
use wcr_wz::{WzCanvas, WzNode, WzSound, WzSoundType, WzValue};

use crate::document::{Document, UolInfo};
use crate::fixture;
use crate::path::NodePath;

/// 미리보기 텍스처 이름 접두(진단용).
const PREVIEW_TEXTURE_PREFIX: &str = "wcr-canvas:";
/// `모두 펼치기`가 만들어 두는 최대 경로 수(거대한 WZ에서 UI가 얼지 않게).
const EXPAND_ALL_LIMIT: usize = 20_000;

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
    /// 마지막 비교 결과.
    pub differences: Vec<Difference>,
    /// 비교 탭에서 바뀐 항목만 볼지 여부.
    pub only_changes: bool,
    /// 미리보기 씬 그래프(MAP-01). 렌더 계층과의 연결 지점을 보여 준다.
    pub scene: Scene,
}

impl AppState {
    /// 아무 문서도 열지 않은 상태.
    #[must_use]
    pub fn empty() -> Self {
        let mut linker = StringLinker::new();
        linker.insert("Mob", 100_100, "달팽이");
        linker.insert("Mob", 100_101, "파란 달팽이");
        linker.insert("Item", 200_000, "빨간 포션");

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
            differences: Vec::new(),
            only_changes: true,
            scene: demo_scene(),
        }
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
        self.expanded.clear();
        self.expanded.insert(NodePath::root());
        self.selected = Some(NodePath::root());
        self.filter.clear();
        self.preview = None;
        self.preview_error = None;
        self.last_export = None;
        self.status = summary;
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
        for depth in 0..=path.len() {
            self.expanded.insert(path.prefix(depth));
        }
        if let Some(document) = self.document.as_mut() {
            let _ = document.ensure_open(path);
        }
        self.status = if path.is_root() {
            "루트를 선택했다".to_owned()
        } else {
            format!("선택: {}", path.display())
        };
        self.selected = Some(path.clone());
    }

    /// 펼치기/접기. 이미지 노드를 펼칠 때는 이미지를 연다.
    pub fn toggle(&mut self, path: &NodePath) {
        if self.expanded.remove(path) {
            return;
        }
        if let Some(document) = self.document.as_mut() {
            let _ = document.ensure_open(path);
        }
        self.expanded.insert(path.clone());
    }

    /// 지금 보이는 노드를 모두 펼친다(이미지는 이미 열린 것만).
    pub fn expand_all(&mut self) {
        if let Some(document) = self.document.as_ref() {
            let paths = document.collect_paths(EXPAND_ALL_LIMIT);
            self.expanded.extend(paths);
            self.status = format!("트리를 모두 펼쳤다({}개 경로)", self.expanded.len());
        }
    }

    /// 모두 접는다(루트만 남긴다).
    pub fn collapse_all(&mut self) {
        self.expanded.clear();
        self.expanded.insert(NodePath::root());
        self.status = "트리를 모두 접었다".to_owned();
    }

    /// 펼쳐 둔 이미지 노드들을 실제로 연다(실패는 그 항목에 기록된다).
    pub fn ensure_expanded_images(&mut self) {
        let paths: Vec<NodePath> = self.expanded.iter().cloned().collect();
        let Some(document) = self.document.as_mut() else {
            return;
        };
        for path in paths {
            let _ = document.ensure_open(&path);
        }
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

    /// 비교를 다시 계산한다(스타터 데모 트리).
    pub fn recompute_diff(&mut self) {
        self.differences = wcr_core::diff(&self.base, &self.target);
        self.status = format!("비교 완료: 차이 {}건", self.differences.len());
    }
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
