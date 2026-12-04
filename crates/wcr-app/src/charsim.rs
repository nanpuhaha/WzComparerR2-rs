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

/// CharaSim 탭 상태.
#[derive(Debug, Default)]
pub struct CharaSimState {
    /// 문자열 사전.
    pub linker: StringLinker,
    /// 이 문서에 대해 사전을 채웠는가(문서 경로).
    linker_for: Option<PathBuf>,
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

    /// 문서 경로에 맞는 `String.wz`를 찾아 사전을 채운다(한 번만).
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
            return;
        };
        match load_string_wz(&string_path, &mut self.linker) {
            Ok(count) => {
                self.linker_source = Some(string_path);
                if count == 0 {
                    self.linker_error = Some("String.wz에 아는 문자열 이미지가 없다".to_owned());
                }
            }
            Err(error) => {
                self.linker_error = Some(format!("String.wz를 읽지 못했다: {error}"));
            }
        }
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
#[must_use]
pub fn string_candidates(document_path: &Path) -> Vec<PathBuf> {
    let Some(dir) = document_path.parent() else {
        return Vec::new();
    };
    let parent = dir.parent();
    let mut out = vec![dir.join("String.wz")];
    if let Some(parent) = parent {
        out.push(parent.join("String").join("String.wz"));
        out.push(parent.join("String.wz"));
    }
    out.push(dir.join("String").join("String.wz"));
    out
}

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
        assert_eq!(candidates[1], Path::new("/data/String/String.wz"));
        assert_eq!(candidates[2], Path::new("/data/String.wz"));
    }

    #[test]
    fn missing_string_wz_is_none() {
        assert!(find_string_wz(Path::new("/no/such/folder/Item.wz")).is_none());
    }
}
