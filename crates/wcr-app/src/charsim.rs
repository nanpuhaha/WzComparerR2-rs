//! CharaSim 탭 상태 — 툴팁 카드 미리보기·PNG 저장 (CHR-10 1차).
//!
//! 선택한 `.img`가 장비(`NNNNNNNN.img`)나 아이템(`NNNNNN.img`)이면 [`Gear`]/[`Item`]을 만들고
//! [`wcr_core::chara::tooltip`]의 카드를 [`wcr_render::tooltip::paint_card`]로 RGBA8에 그려
//! 화면 텍스처로 올린다. 화면과 PNG가 같은 픽셀이다(EXP-02 인코더 재사용).
//!
//! # 문자열 사전
//!
//! 장비 이름은 `String.wz`의 `Eqp.img`에서 온다. 문서를 열 때 옆에서 `String.wz`를 찾아
//! [`StringLinker`]를 채운다(없으면 이름이 `(null)`). 찾는 순서는
//! `문서 폴더/String.wz` → `문서 폴더/../String/String.wz` → `문서 폴더/../String.wz` →
//! `문서 폴더/String/String.wz`다.
//!
//! # 폰트
//!
//! 글자는 `ab_glyph`로 그린다. 시스템에서 찾은 한글 폰트를 쓰고([`crate::fonts`]),
//! 없으면 **네모 글리프 스텁**으로 그리되 탭에 경고를 띄운다(픽셀·레이아웃은 그대로 검증 가능).

use std::path::{Path, PathBuf};
use std::sync::mpsc::{Receiver, TryRecvError};

use wcr_core::chara::tooltip::{IconImage, TooltipCard};
use wcr_core::string_linker::{SourceArea, StringLinker};
use wcr_render::tooltip::{
    AbGlyphSource, GlyphSource, PaintOptions, Rgba8Image, StubGlyphSource, paint_card,
};
use wcr_wz::{LoadOptions, WzNode, WzPackage, WzValue};

/// 미리보기 텍스처 이름 접두사.
const TEXTURE_PREFIX: &str = "wcr-charsim-";

/// 카드 종류.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CharaSimKind {
    /// 장비.
    Gear,
    /// 아이템(비장비).
    Item,
}

impl CharaSimKind {
    /// 화면 표시 이름.
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::Gear => "장비",
            Self::Item => "아이템",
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
}

/// `_outlink` 아이콘 해석기 — 옆의 `_Canvas` 세트에서 실제 픽셀을 읽는다.
///
/// 최신 `Character.wz`는 아이콘 캔버스를 `_Canvas` 세트로 분리하고, 장비 이미지에는
/// `_outlink = "Character/Cap/_Canvas/01000000.img/info/iconRaw"`와 1×1 자리표시자만 둔다.
/// 1×1을 그대로 그리면 카드에 아이콘이 없는 것과 같다. 여기서는 outlink 경로의 `_Canvas/`
/// 뒤쪽으로 문서 폴더의 `_Canvas/_Canvas.wz`를 열어 그 캔버스를 디코드한다(세트는 한 번만 연다).
#[derive(Debug, Default)]
pub struct LinkedCanvasCache {
    /// 문서 폴더 → 연 `_Canvas` 패키지(열기 실패는 `None`).
    packages: std::collections::BTreeMap<PathBuf, Option<WzPackage>>,
    /// 마지막 해석 실패 이유(탭 진단용).
    pub last_error: Option<String>,
}

impl LinkedCanvasCache {
    /// outlink 하나를 해석한다.
    #[must_use]
    pub fn icon(&mut self, document_dir: &Path, outlink: &str) -> Option<IconImage> {
        const MARKER: &str = "/_Canvas/";
        let Some(position) = outlink.find(MARKER) else {
            self.last_error = Some(format!("_outlink 경로에 /_Canvas/가 없다: {outlink}"));
            return None;
        };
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

        let folder = document_dir.join("_Canvas");
        if !self.packages.contains_key(&folder) {
            let path = folder.join("_Canvas.wz");
            let opened = if path.is_file() {
                WzPackage::open_with(
                    &path,
                    LoadOptions {
                        use_base_wz: true,
                        auto_detect_ext_files: true,
                        use_split_wz: true,
                    },
                )
                .ok()
            } else {
                None
            };
            self.packages.insert(folder.clone(), opened);
        }
        let Some(Some(package)) = self.packages.get(&folder) else {
            self.last_error = Some(format!(
                "{}에서 _Canvas 세트를 열지 못했다: {outlink}",
                folder.display()
            ));
            return None;
        };
        let Some(node) = package.root.find(image_name) else {
            self.last_error = Some(format!("_Canvas에 {image_name}이 없다: {outlink}"));
            return None;
        };
        let canvas_image = match package.open_image(node) {
            Ok(image) => image,
            Err(error) => {
                self.last_error = Some(format!("{image_name}을 열지 못했다: {error}"));
                return None;
            }
        };
        let Some(target) = canvas_image.root.find_path(&inner_path) else {
            self.last_error = Some(format!("_Canvas/{inner_path}가 없다"));
            return None;
        };
        let WzValue::Canvas(canvas) = &target.value else {
            self.last_error = Some(format!("_Canvas/{inner_path}가 캔버스가 아니다"));
            return None;
        };
        decode_canvas_icon(&canvas_image, canvas, &inner_path)
    }
}

/// 캔버스 하나를 [`IconImage`]로 디코드한다.
fn decode_canvas_icon(
    image: &wcr_wz::WzImage,
    canvas: &wcr_wz::WzCanvas,
    path: &str,
) -> Option<IconImage> {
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

    /// 미리보기를 비운다.
    pub fn clear(&mut self) {
        self.preview = None;
        self.error = None;
        self.cache_key = None;
    }

    /// 문서 경로에 맞는 `String.wz`를 **워커 스레드에서** 읽기 시작한다(한 번만).
    ///
    /// 실제 `String.wz`(KMST1208)는 121,570개 항목이라 파싱에 수 초 걸린다. 예전에는 이 함수가
    /// 첫 장비 선택 프레임에서 그 일을 전부 해 창이 멈췄다. 지금은 스레드를 띄우고 바로 돌아오며,
    /// 결과는 [`CharaSimState::poll_linker`]가 프레임마다 걷는다.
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
    ///
    /// 실제 `Character.wz`의 아이콘은 대부분 **`_outlink`**로 옆 `_Canvas` 세트를 가리키고 제자리에는
    /// 1×1 자리표시자만 있다([`LinkedCanvasCache`]). 직접 캔버스면 그 자리에서 디코드한다.
    #[must_use]
    pub fn icon(
        &mut self,
        document_dir: &Path,
        root: &WzNode,
        image: &wcr_wz::WzImage,
    ) -> Option<IconImage> {
        for key in ["info/iconRaw", "info/icon"] {
            if let Some(icon) = self.icon_at(document_dir, root, image, key) {
                return Some(icon);
            }
        }
        None
    }

    fn icon_at(
        &mut self,
        document_dir: &Path,
        root: &WzNode,
        image: &wcr_wz::WzImage,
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
            return self.linked_canvas.icon(document_dir, &target);
        }
        decode_canvas_icon(image, canvas, key)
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
    /// 장비/아이템 노드가 아니면 `Ok(None)`, 모델·그림 디코드가 실패하면 메시지.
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

/// 선택 노드가 장비/아이템 `.img`인지 판별한다.
///
/// WZ의 파일 이름은 둘 다 0으로 채운 8자리(`01002000.img`, `02000000.img`)라서 자릿수로는
/// 구분할 수 없다. 원본은 **트리 위치**(`Character/*` vs `Item/*`)로 구분하지만, 여기서는
/// 아이템 ID 대역(장비 1xxxxxx, 아이템 2xxxxxx~5xxxxxx)으로 판별한다.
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

/// `info/iconRaw` → 카드 아이콘.
#[must_use]
pub fn icon_from(root: &WzNode, path: &str, image: &wcr_wz::WzImage) -> Option<IconImage> {
    let node = root.find_path(path)?;
    let WzValue::Canvas(canvas) = &node.value else {
        return None;
    };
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

#[cfg(test)]
mod tests {
    use std::path::Path;

    use super::{CharaSimKind, classify, find_string_wz, string_candidates};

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
    fn string_candidates_are_ordered() {
        let candidates = string_candidates(Path::new("/data/Item/Item.wz"));
        assert_eq!(candidates[0], Path::new("/data/Item/String.wz"));
        assert_eq!(candidates[1], Path::new("/data/Item/String/String.wz"));
        assert_eq!(candidates[2], Path::new("/data/String.wz"));
        assert_eq!(candidates[3], Path::new("/data/String/String.wz"));
    }

    #[test]
    fn string_candidates_walk_up_for_category_sets() {
        // 실제 배포 모양: `Character/Cap/Cap.wz`의 이름은 루트의 `String/String.wz`에 있다.
        let candidates = string_candidates(Path::new("/root/Character/Cap/Cap.wz"));
        assert!(
            candidates.contains(&Path::new("/root/String/String.wz").to_path_buf()),
            "상위 폴더의 String/String.wz를 보지 않는다: {candidates:?}"
        );
    }

    #[test]
    fn missing_string_wz_is_none() {
        assert!(find_string_wz(Path::new("/no/such/folder/Item.wz")).is_none());
    }
}
