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
    let raw = collect_frames(image, node)?;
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
fn collect_frames(image: &WzImage, node: &WzNode) -> Result<Vec<RawFrame>, String> {
    let mut frames = Vec::new();
    // `0`이 있으면 프레임 목록이다. `0`이 캔버스 하나뿐인 정지 그림과 구분한다.
    if node.find("0").is_some() {
        let mut index = 0_usize;
        while let Some(child) = node.find(&index.to_string()) {
            match frame_of(image, child)? {
                Some(frame) => frames.push(frame),
                None => {
                    // `0` 아래에 또 디렉터리가 있으면 그 안의 `0`,`1`,…을 프레임으로 본다.
                    let mut nested = 0_usize;
                    while let Some(inner) = child.find(&nested.to_string()) {
                        if let Some(frame) = frame_of(image, inner)? {
                            frames.push(frame);
                        }
                        nested += 1;
                    }
                    if nested == 0 {
                        break;
                    }
                }
            }
            index += 1;
        }
    } else if let Some(frame) = frame_of(image, node)? {
        frames.push(frame);
    }
    Ok(frames)
}

/// 노드 하나(또는 그 자식 캔버스)를 프레임으로 바꾼다.
fn frame_of(image: &WzImage, node: &WzNode) -> Result<Option<RawFrame>, String> {
    let canvas_node = if matches!(node.value, WzValue::Canvas(_)) {
        Some(node)
    } else {
        node.children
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
    Ok(Some(RawFrame {
        width: decoded.width,
        height: decoded.height,
        rgba: decoded.rgba8,
        origin: vector(node.find("origin")).unwrap_or((0, 0)),
        delay_ms: delay(node),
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

/// 프레임들을 공통 기준점에 맞춰 합성한다.
fn compose(frames: Vec<RawFrame>) -> Result<Vec<AnimationFrame>, String> {
    let anchor_x = frames.iter().map(|frame| frame.origin.0).max().unwrap_or(0);
    let anchor_y = frames.iter().map(|frame| frame.origin.1).max().unwrap_or(0);
    let width = frames
        .iter()
        .map(|frame| {
            let left = anchor_x - frame.origin.0;
            left.max(0) as u32 + frame.width
        })
        .max()
        .unwrap_or(1);
    let height = frames
        .iter()
        .map(|frame| {
            let top = anchor_y - frame.origin.1;
            top.max(0) as u32 + frame.height
        })
        .max()
        .unwrap_or(1);
    let width = width.max(1);
    let height = height.max(1);

    let mut out = Vec::with_capacity(frames.len());
    for frame in frames {
        let mut target = vec![0_u8; width as usize * height as usize * 4];
        let offset_x = (anchor_x - frame.origin.0).max(0);
        let offset_y = (anchor_y - frame.origin.1).max(0);
        blit(
            &frame.rgba,
            frame.width,
            frame.height,
            &mut target,
            width,
            height,
            offset_x,
            offset_y,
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
    for y in 0..source_height as i32 {
        let ty = y + offset_y;
        if ty < 0 || ty >= target_height as i32 {
            continue;
        }
        for x in 0..source_width as i32 {
            let tx = x + offset_x;
            if tx < 0 || tx >= target_width as i32 {
                continue;
            }
            let source_index = ((y as u32 * source_width + x as u32) * 4) as usize;
            let target_index = ((ty as u32 * target_width + tx as u32) * 4) as usize;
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
            return Ok((xml, format!("{}.xml", display.replace('/', "."))));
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
        return Ok((xml, format!("{}.xml", display.replace('/', "."))));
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
    Ok((xml, format!("{}.xml", display.replace('/', "."))))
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
