//! 뷰어 내보내기 확장 — XML 덤프(EXP-01)와 애니메이션 GIF/APNG(EXP-03).
//!
//! 원본은 `MainForm`의 "XML로 내보내기"(선택한 `Wz_Image`)와 `PictureBoxEx`의
//! "GIF로 저장"(캔버스 애니메이션)이 이 일을 한다. 여기서는 뷰어에서 고른 노드를 그대로 쓴다.
//!
//! 프레임 합성은 WZ 애니메이션 규약을 따른다: `stand/0`, `stand/1`, … 의 각 프레임은
//! 캔버스(또는 캔버스를 가진 노드)이고 `origin`이 기준점, `delay`가 표시 시간(ms)이다.
//! 프레임마다 origin이 같으므로 **공통 기준점**에 맞춰 한 캔버스에 겹쳐 놓고 인코드한다.

use std::path::PathBuf;

use wcr_core::export::xml::{XmlBinarySource, XmlDumpOptions, dump_as_xml};
use wcr_core::{AnimationFrame, encode_apng, encode_gif, encode_rgba8};
use wcr_wz::{WzCanvas, WzImage, WzNode, WzValue};

use crate::document::Document;
use crate::export_path::unique_export_path;
use crate::path::NodePath;
use crate::state::AppState;

/// 애니메이션 출력 형식.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AnimationFormat {
    /// GIF89a(1비트 알파·256색).
    Gif,
    /// APNG(전체 알파).
    Apng,
}

impl AnimationFormat {
    /// 확장자.
    #[must_use]
    pub const fn extension(self) -> &'static str {
        match self {
            Self::Gif => "gif",
            Self::Apng => "png",
        }
    }

    /// 화면 표시 이름.
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::Gif => "GIF",
            Self::Apng => "APNG",
        }
    }

    /// 인코드한다.
    ///
    /// # Errors
    ///
    /// 프레임이 없거나 크기가 어긋나면 오류 문구.
    pub fn encode(self, frames: &[AnimationFrame]) -> Result<Vec<u8>, String> {
        match self {
            Self::Gif => encode_gif(frames).map_err(|error| error.to_string()),
            Self::Apng => encode_apng(frames).map_err(|error| error.to_string()),
        }
    }
}

/// 프레임 하나(합성 전).
struct RawFrame {
    width: u32,
    height: u32,
    rgba: Vec<u8>,
    origin: (i32, i32),
    delay_ms: u32,
}

/// 노드에서 애니메이션 프레임을 모아 한 캔버스에 합성한다.
///
/// `frames`가 2장 미만이면 정지 그림이다(오류로 돌려준다).
///
/// # Errors
///
/// 이미지 밖 노드이거나, 이미지를 열지 못하거나, 프레임 캔버스를 디코드하지 못하면 메시지.
pub fn capture_animation(
    document: &mut Document,
    path: &NodePath,
) -> Result<Vec<AnimationFrame>, String> {
    let (image_path, inner) = document
        .image_ancestor(path)
        .ok_or_else(|| "이미지 안 노드만 애니메이션으로 만들 수 있다".to_owned())?;
    document.ensure_open(&image_path)?;
    let image = document.open_image_for(path)?;
    let inner_name = inner.name_path();
    let node = if inner_name.is_empty() {
        &image.root
    } else {
        image
            .root
            .find_path(&inner_name)
            .ok_or_else(|| format!("노드를 찾을 수 없다: {inner_name}"))?
    };
    let raw = collect_frames(image, node, &inner_name)?;
    if raw.len() < 2 {
        return Err(format!(
            "애니메이션 프레임이 {}장뿐이다 — 프레임이 2장 이상인 노드(예: stand)를 고르세요",
            raw.len()
        ));
    }
    compose(raw)
}

/// 프레임 노드를 훑어 (캔버스, origin, delay)를 모은다.
///
/// 두 모양을 모두 받는다.
/// * `stand/0`,`stand/1`,… — 실제 WZ 애니메이션(각 프레임이 캔버스).
/// * `stand/0/canvas` — 합성 픽스처처럼 프레임 노드가 캔버스를 자식으로 가진 모양.
fn collect_frames(
    image: &WzImage,
    node: &WzNode,
    node_path: &str,
) -> Result<Vec<RawFrame>, String> {
    let mut frames = Vec::new();
    // `0`이 있으면 프레임 목록이다. `0`이 캔버스 하나뿐인 정지 그림과 구분한다.
    if node.find("0").is_some() {
        let mut index = 0_usize;
        while let Some(child) = node.find(&index.to_string()) {
            let child_path = join_path(node_path, &index.to_string());
            match frame_of(image, child, &child_path)? {
                Some(frame) => frames.push(frame),
                None => {
                    // `0` 아래에 또 디렉터리가 있으면 그 안의 `0`,`1`,…을 프레임으로 본다.
                    let mut nested = 0_usize;
                    while let Some(inner) = child.find(&nested.to_string()) {
                        let inner_path = join_path(&child_path, &nested.to_string());
                        if let Some(frame) = frame_of(image, inner, &inner_path)? {
                            frames.push(frame);
                        }
                        nested += 1;
                    }
                }
            }
            index += 1;
        }
    } else if let Some(frame) = frame_of(image, node, node_path)? {
        frames.push(frame);
    }
    Ok(frames)
}

fn join_path(parent: &str, name: &str) -> String {
    if parent.is_empty() {
        name.to_owned()
    } else {
        format!("{parent}/{name}")
    }
}

/// `base` 노드의 **부모**를 기준으로 상대 경로(`../stand/0`)를 푼다.
fn resolve_relative(base: &str, url: &str) -> Option<String> {
    let mut parts: Vec<&str> = base.split('/').filter(|part| !part.is_empty()).collect();
    parts.pop();
    for segment in url.trim_matches('/').split('/') {
        match segment {
            "" | "." => {}
            ".." => {
                parts.pop()?;
            }
            other => parts.push(other),
        }
    }
    Some(parts.join("/"))
}

/// `_inlink`/`_outlink` URL을 **이 이미지 안** 경로로 푼다(다른 이미지를 가리키면 `None`).
fn resolve_link(url: &str) -> Option<String> {
    let mut parts = Vec::new();
    for segment in url.trim_matches('/').split('/') {
        if segment.is_empty() || segment == "." {
            continue;
        }
        if segment == ".." {
            parts.pop()?;
            continue;
        }
        // `_outlink`는 `Set/분류/_Canvas/x.img/...`처럼 다른 이미지를 가리킨다 — 여기서는 못 연다.
        if segment.to_ascii_lowercase().ends_with(".img") {
            return None;
        }
        parts.push(segment);
    }
    Some(parts.join("/"))
}

/// 노드(또는 그 자식 캔버스)가 1×1 자리표시자인가 — 링크가 붙는 모양이다.
fn has_placeholder_canvas(node: &WzNode) -> bool {
    let canvas = match &node.value {
        WzValue::Canvas(canvas) => Some(canvas),
        _ => node.children.iter().find_map(|child| match &child.value {
            WzValue::Canvas(canvas) => Some(canvas),
            _ => None,
        }),
    };
    canvas.is_some_and(|canvas| canvas.width == 1 && canvas.height == 1)
}

/// 노드 하나가 `Uol`/`_inlink`면 이 이미지 안 실제 노드로 따라간다(깊이 4까지).
fn follow_links<'a>(
    image: &'a WzImage,
    node: &'a WzNode,
    path: &str,
) -> Option<(&'a WzNode, String)> {
    let mut current = node;
    let mut current_path = path.to_owned();
    for _ in 0..4 {
        let next = match &current.value {
            WzValue::Uol(url) => resolve_relative(&current_path, url),
            _ => {
                // 링크는 1×1 자리표시자에만 붙는다(실제 그림을 든 캔버스는 따라가지 않는다).
                if !has_placeholder_canvas(current) {
                    None
                } else {
                    let link = current
                        .children
                        .iter()
                        .find(|child| matches!(child.name.as_str(), "_inlink" | "_outlink"));
                    match link.map(|child| &child.value) {
                        Some(WzValue::String(url)) => resolve_link(url),
                        _ => None,
                    }
                }
            }
        };
        let Some(target) = next else {
            break;
        };
        current = image.root.find_path(&target)?;
        current_path = target;
    }
    Some((current, current_path))
}

/// 노드 하나(또는 그 자식 캔버스)를 프레임으로 바꾼다.
fn frame_of(image: &WzImage, node: &WzNode, path: &str) -> Result<Option<RawFrame>, String> {
    let Some((resolved, _resolved_path)) = follow_links(image, node, path) else {
        // `_outlink`처럼 다른 이미지에 있는 그림은 여기서 열 수 없다(1×1 자리표시자를 합성하지 않는다).
        return Ok(None);
    };
    let canvas_node = if matches!(resolved.value, WzValue::Canvas(_)) {
        Some(resolved)
    } else {
        resolved
            .children
            .iter()
            .find(|child| matches!(child.value, WzValue::Canvas(_)))
    };
    let Some(canvas_node) = canvas_node else {
        return Ok(None);
    };
    let WzValue::Canvas(canvas) = &canvas_node.value else {
        return Ok(None);
    };
    let decoded = image
        .decode_canvas(canvas)
        .map_err(|error| format!("{}: 캔버스를 디코드하지 못했다: {error}", node.name))?;
    // `Uol` 프레임은 값이 문자열 하나라 origin·delay 자식이 없다 — 가리키는 프레임에서 읽는다.
    let timing = if matches!(node.value, WzValue::Uol(_)) {
        resolved
    } else {
        node
    };
    Ok(Some(RawFrame {
        width: decoded.width,
        height: decoded.height,
        rgba: decoded.rgba8,
        origin: vector(timing.find("origin")).unwrap_or((0, 0)),
        delay_ms: delay(timing),
    }))
}

fn vector(node: Option<&WzNode>) -> Option<(i32, i32)> {
    match node.map(|node| &node.value) {
        Some(WzValue::Vector { x, y }) => Some((*x, *y)),
        _ => None,
    }
}

fn delay(node: &WzNode) -> u32 {
    let value = match node.find("delay").map(|child| &child.value) {
        Some(WzValue::Int(value)) => *value,
        Some(WzValue::Short(value)) => i32::from(*value),
        Some(WzValue::Long(value)) => i32::try_from(*value).unwrap_or(100),
        _ => 100,
    };
    // 원본 `FrameAnimator`도 음수·0 지연을 그대로 쓰지 않는다.
    u32::try_from(value).unwrap_or(100).max(10)
}

/// 합성 캔버스의 픽셀 수 상한(`Rgba8Image::MAX_PIXELS`와 같다 — 약 64 MiB RGBA).
const MAX_COMPOSE_PIXELS: u64 = wcr_render::tooltip::Rgba8Image::MAX_PIXELS as u64;

/// 프레임들을 공통 기준점에 맞춰 합성한다.
///
/// `origin`은 WZ에서 신뢰할 수 없는 `i32` 값이라 `anchor - origin`·`+ width`를 `i32`로 하면
/// 잘린다(빼기·곱셈 오버플로 패닉). 여기서는 `i64`로 계산하고, 합성 캔버스가 픽셀 상한을
/// 넘으면 할당하지 않고 오류를 돌려준다.
fn compose(frames: Vec<RawFrame>) -> Result<Vec<AnimationFrame>, String> {
    let anchor_x = frames
        .iter()
        .map(|frame| i64::from(frame.origin.0))
        .max()
        .unwrap_or(0);
    let anchor_y = frames
        .iter()
        .map(|frame| i64::from(frame.origin.1))
        .max()
        .unwrap_or(0);
    let mut width: i64 = 1;
    let mut height: i64 = 1;
    for frame in &frames {
        let left = anchor_x.saturating_sub(i64::from(frame.origin.0));
        let top = anchor_y.saturating_sub(i64::from(frame.origin.1));
        width = width.max(left.saturating_add(i64::from(frame.width)));
        height = height.max(top.saturating_add(i64::from(frame.height)));
    }
    let pixels = u64::try_from(width)
        .ok()
        .zip(u64::try_from(height).ok())
        .and_then(|(width, height)| width.checked_mul(height));
    let Some(pixels) = pixels else {
        return Err(format!("합성 캔버스 크기가 넘친다: {width}x{height}"));
    };
    if pixels > MAX_COMPOSE_PIXELS {
        return Err(format!(
            "합성 캔버스가 상한({MAX_COMPOSE_PIXELS}픽셀)을 넘는다: {width}x{height} — 프레임 origin을 확인하세요"
        ));
    }
    let width = u32::try_from(width).map_err(|_| "합성 폭이 넘친다".to_owned())?;
    let height = u32::try_from(height).map_err(|_| "합성 높이가 넘친다".to_owned())?;

    let mut out = Vec::with_capacity(frames.len());
    for frame in frames {
        let offset_x = anchor_x.saturating_sub(i64::from(frame.origin.0));
        let offset_y = anchor_y.saturating_sub(i64::from(frame.origin.1));
        let size = (width as usize)
            .checked_mul(height as usize)
            .and_then(|pixels| pixels.checked_mul(4))
            .ok_or_else(|| "합성 캔버스 크기가 넘친다".to_owned())?;
        let mut target = vec![0_u8; size];
        blit(
            &frame.rgba,
            frame.width,
            frame.height,
            &mut target,
            width,
            height,
            i32::try_from(offset_x).unwrap_or(i32::MAX),
            i32::try_from(offset_y).unwrap_or(i32::MAX),
        );
        out.push(AnimationFrame::new(width, height, target, frame.delay_ms));
    }
    Ok(out)
}

/// 알파 합성(소스 오버)으로 한 장을 덮어 놓는다.
#[allow(clippy::too_many_arguments)]
fn blit(
    source: &[u8],
    source_width: u32,
    source_height: u32,
    target: &mut [u8],
    target_width: u32,
    target_height: u32,
    offset_x: i32,
    offset_y: i32,
) {
    // 크기·버퍼가 어긋나면 아무것도 하지 않는다(라이브러리 코드에서 인덱스 패닉을 내지 않는다).
    let (Some(source_len), Some(target_len)) = (
        (source_width as usize)
            .checked_mul(source_height as usize)
            .and_then(|pixels| pixels.checked_mul(4)),
        (target_width as usize)
            .checked_mul(target_height as usize)
            .and_then(|pixels| pixels.checked_mul(4)),
    ) else {
        return;
    };
    if target.len() < target_len || source.len() < source_len {
        return;
    }
    for y in 0..source_height as i64 {
        let ty = y + i64::from(offset_y);
        if ty < 0 || ty >= i64::from(target_height) {
            continue;
        }
        for x in 0..source_width as i64 {
            let tx = x + i64::from(offset_x);
            if tx < 0 || tx >= i64::from(target_width) {
                continue;
            }
            let source_index = ((y as usize * source_width as usize) + x as usize) * 4;
            let target_index = ((ty as usize * target_width as usize) + tx as usize) * 4;
            let alpha = u32::from(source[source_index + 3]);
            if alpha == 0 {
                continue;
            }
            if alpha == 255 {
                target[target_index..target_index + 4]
                    .copy_from_slice(&source[source_index..source_index + 4]);
                continue;
            }
            let destination_alpha = u32::from(target[target_index + 3]);
            let out_alpha = alpha + destination_alpha * (255 - alpha) / 255;
            for channel in 0..3 {
                let source_value = u32::from(source[source_index + channel]);
                let destination_value = u32::from(target[target_index + channel]);
                let value = (source_value * alpha
                    + destination_value * destination_alpha * (255 - alpha) / 255)
                    / out_alpha.max(1);
                target[target_index + channel] = value.min(255) as u8;
            }
            target[target_index + 3] = out_alpha.min(255) as u8;
        }
    }
}

/// 선택 노드의 XML 덤프 본문과 기본 파일 이름.
///
/// # Errors
///
/// 선택이 없거나 이미지를 열지 못하면 메시지.
pub fn dump_selected_xml(state: &mut AppState) -> Result<(String, String), String> {
    let path = state
        .selected
        .clone()
        .ok_or_else(|| "트리에서 노드를 먼저 고르세요".to_owned())?;
    let display = path.name_path();
    let document = state
        .document
        .as_mut()
        .ok_or_else(|| "문서가 없다".to_owned())?;

    // 이미지 안쪽이면 그 이미지에서 덤프한다(원본 `DumpAsXml`은 `Wz_Image`의 노드를 쓴다).
    if let Some((image_path, inner)) = document.image_ancestor(&path) {
        if document.is_image_node(&path) {
            // 선택한 노드가 이미지 그 자체 — 이미지 루트부터.
            document.ensure_open(&image_path)?;
            let image = document.open_image_for(&path)?;
            let binaries = ImageBinaries {
                image,
                root_inner: "",
            };
            let xml = dump_as_xml(&image.root, &XmlDumpOptions::default(), &binaries);
            return Ok((xml, xml_file_name(&display)));
        }
        document.ensure_open(&image_path)?;
        let image = document.open_image_for(&path)?;
        let inner_name = inner.name_path();
        let node = image
            .root
            .find_path(&inner_name)
            .ok_or_else(|| format!("노드를 찾을 수 없다: {inner_name}"))?;
        let binaries = ImageBinaries {
            image,
            root_inner: &inner_name,
        };
        // 덤프 루트의 이름을 그대로 쓰기 위해 노드 참조를 넘긴다.
        let xml = dump_as_xml(node, &XmlDumpOptions::default(), &binaries);
        return Ok((xml, xml_file_name(&display)));
    }

    // 컨테이너 수준(이미지 밖) — 캔버스·사운드 바이트는 없다.
    let node = document
        .node(&path)
        .ok_or_else(|| "노드를 찾을 수 없다".to_owned())?;
    let xml = dump_as_xml(
        node,
        &XmlDumpOptions::default(),
        &wcr_core::export::NoBinary,
    );
    Ok((xml, xml_file_name(&display)))
}

/// XML 덤프 파일 이름 — 노드 경로를 `.`으로 잇고 [`sanitize_file_stem`]으로 다듬는다.
///
/// 그대로 쓰면 루트 선택(빈 이름)이 `.xml`, 노드 `CON`이 `CON.xml`, `a\..\evil`이 경로를
/// 벗어나는 이름이 된다.
fn xml_file_name(display: &str) -> String {
    let stem = crate::export_path::sanitize_file_stem(&display.replace('/', "."), "export");
    format!("{stem}.xml")
}

/// 덤프 루트가 속한 이미지에서 캔버스 PNG·사운드 바이트를 꺼낸다.
struct ImageBinaries<'a> {
    image: &'a WzImage,
    root_inner: &'a str,
}

impl ImageBinaries<'_> {
    fn node(&self, node_path: &str) -> Option<&WzNode> {
        let full = if self.root_inner.is_empty() {
            node_path.to_owned()
        } else if node_path.is_empty() {
            self.root_inner.to_owned()
        } else {
            format!("{}/{}", self.root_inner, node_path)
        };
        if full.is_empty() {
            Some(&self.image.root)
        } else {
            self.image.root.find_path(&full)
        }
    }
}

impl XmlBinarySource for ImageBinaries<'_> {
    fn canvas_page_png(&self, node_path: &str, page: usize) -> Option<Vec<u8>> {
        let node = self.node(node_path)?;
        let WzValue::Canvas(canvas) = &node.value else {
            return None;
        };
        canvas_page_png(self.image, canvas, page)
    }

    fn sound_bytes(&self, node_path: &str) -> Option<Vec<u8>> {
        let node = self.node(node_path)?;
        let WzValue::Sound(sound) = &node.value else {
            return None;
        };
        self.image
            .extract_sound(sound)
            .ok()
            .map(|sound| sound.bytes)
    }

    fn raw_data_bytes(&self, node_path: &str) -> Option<Vec<u8>> {
        let node = self.node(node_path)?;
        let WzValue::RawData(data) = &node.value else {
            return None;
        };
        self.image.raw_data_bytes(data).ok()
    }

    fn video_bytes(&self, node_path: &str) -> Option<Vec<u8>> {
        let node = self.node(node_path)?;
        let WzValue::Video(video) = &node.value else {
            return None;
        };
        self.image.video_bytes(video).ok()
    }
}

fn canvas_page_png(image: &WzImage, canvas: &WzCanvas, page: usize) -> Option<Vec<u8>> {
    let decoded = image.decode_canvas_page(canvas, page).ok()?;
    encode_rgba8(decoded.width, decoded.height, &decoded.rgba8).ok()
}

impl AppState {
    /// 선택 노드를 XML로 저장한다(원본 `XML로 내보내기`).
    ///
    /// # Errors
    ///
    /// 선택·이미지·파일 쓰기 중 실패.
    pub fn export_selected_xml(&mut self) -> Result<PathBuf, String> {
        let (xml, name) = dump_selected_xml(self)?;
        std::fs::create_dir_all(&self.export_dir)
            .map_err(|error| format!("저장 폴더를 만들지 못했다: {error}"))?;
        let target = unique_export_path(&self.export_dir, &name);
        std::fs::write(&target, xml.as_bytes())
            .map_err(|error| format!("XML을 저장하지 못했다: {error}"))?;
        self.last_export = Some(target.clone());
        self.status = format!("XML로 내보냈다: {}", target.display());
        Ok(target)
    }

    /// 선택 노드의 애니메이션을 GIF/APNG로 저장한다.
    ///
    /// # Errors
    ///
    /// 프레임이 2장 미만이거나 인코드·저장 실패.
    pub fn export_selected_animation(
        &mut self,
        format: AnimationFormat,
    ) -> Result<PathBuf, String> {
        let path = self
            .selected
            .clone()
            .ok_or_else(|| "트리에서 노드를 먼저 고르세요".to_owned())?;
        let document = self
            .document
            .as_mut()
            .ok_or_else(|| "문서가 없다".to_owned())?;
        let frames = capture_animation(document, &path)?;
        let bytes = format.encode(&frames)?;
        let stem = path
            .name_path()
            .replace('/', ".")
            .trim_matches('.')
            .to_owned();
        let name = format!(
            "{}.{}",
            crate::export_path::sanitize_file_stem(&stem, "animation"),
            format.extension()
        );
        std::fs::create_dir_all(&self.export_dir)
            .map_err(|error| format!("저장 폴더를 만들지 못했다: {error}"))?;
        let target = unique_export_path(&self.export_dir, &name);
        std::fs::write(&target, &bytes)
            .map_err(|error| format!("{}를 저장하지 못했다: {error}", format.label()))?;
        self.last_export = Some(target.clone());
        self.status = format!(
            "{}로 저장했다: {} ({}프레임, {}바이트)",
            format.label(),
            target.display(),
            frames.len(),
            bytes.len()
        );
        Ok(target)
    }
}

#[cfg(test)]
mod tests {
    use super::{AnimationFormat, blit, compose};

    #[test]
    fn blit_places_frames_by_offset() {
        let source = [255, 0, 0, 255];
        let mut target = vec![0_u8; 2 * 2 * 4];
        blit(&source, 1, 1, &mut target, 2, 2, 1, 0);
        assert_eq!(&target[4..8], &[255, 0, 0, 255]);
        assert_eq!(&target[0..4], &[0, 0, 0, 0]);
    }

    #[test]
    fn transparent_pixels_leave_target_untouched() {
        let source = [0, 0, 255, 0];
        let mut target = vec![9_u8; 4];
        blit(&source, 1, 1, &mut target, 1, 1, 0, 0);
        assert_eq!(target, vec![9, 9, 9, 9]);
    }

    #[test]
    fn extension_matches_format() {
        assert_eq!(AnimationFormat::Gif.extension(), "gif");
        assert_eq!(AnimationFormat::Apng.extension(), "png");
    }

    #[test]
    fn compose_handles_extreme_origins_without_overflowing() {
        // B3 회귀 — `origin`은 신뢰할 수 없는 i32다.
        let frame = |origin: (i32, i32)| super::RawFrame {
            width: 1,
            height: 1,
            rgba: vec![255, 0, 0, 255],
            origin,
            delay_ms: 100,
        };
        let extreme = compose(vec![frame((10, 0)), frame((i32::MIN, 0))])
            .expect_err("i32::MIN origin은 합성 캔버스를 폭발시킨다");
        assert!(
            extreme.contains("넘") || extreme.contains("상한"),
            "{extreme}"
        );
        let huge = compose(vec![frame((0, 0)), frame((1_000_000_000, 0))])
            .expect_err("상한 없는 거대 캔버스");
        assert!(huge.contains("상한"), "{huge}");
        // 정상 범위는 그대로 합성한다.
        let composed = compose(vec![frame((1, 1)), frame((0, 0))]).expect("합성");
        assert_eq!((composed[0].width, composed[0].height), (2, 2));
    }

    #[test]
    fn uol_frames_resolve_relative_to_their_parent() {
        assert_eq!(
            super::resolve_relative("stand/2", "../stand/0").as_deref(),
            Some("stand/0")
        );
        assert_eq!(
            super::resolve_relative("stand/2", "3").as_deref(),
            Some("stand/3")
        );
        assert_eq!(super::resolve_relative("stand/0", "../../x"), None);
        assert_eq!(
            super::resolve_link("info/icon").as_deref(),
            Some("info/icon")
        );
        // 다른 이미지를 가리키는 `_outlink`는 이 이미지에서 열 수 없다.
        assert_eq!(super::resolve_link("../a"), None);
        assert_eq!(
            super::resolve_link("Character/Cap/_Canvas/x.img/info/icon"),
            None
        );
    }

    #[test]
    fn compose_uses_common_origin() {
        let frames = vec![
            super::RawFrame {
                width: 2,
                height: 2,
                rgba: vec![255; 16],
                origin: (1, 1),
                delay_ms: 100,
            },
            super::RawFrame {
                width: 2,
                height: 2,
                rgba: vec![128; 16],
                origin: (0, 0),
                delay_ms: 200,
            },
        ];
        let composed = compose(frames).expect("합성");
        assert_eq!(composed.len(), 2);
        assert_eq!((composed[0].width, composed[0].height), (3, 3));
        assert_eq!(composed[1].delay_ms, 200);
        assert_eq!(composed[0].rgba.len(), 3 * 3 * 4);
    }
}
