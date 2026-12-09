//! 스파인 스켈레톤 데이터 모델과 JSON 판독 (MAP-12 / ANI-03).
//!
//! 원본은 C# Spine 런타임(NuGet)을 그대로 쓴다. 여기서는 런타임을 새로 포팅하지 않고
//! **화면에 필요한 만큼**만 읽는다: 뼈·슬롯·스킨·리전/메시 첨부·애니메이션 타임라인
//! (rotate·translate·scale·shear·attachment·color·drawOrder).
//!
//! 지원 버전:
//!
//! * JSON — Spine 2.x와 4.x 문서(필드 이름 차이는 [`SkeletonData::from_json`]이 흡수한다).
//! * 바이너리 — Spine 4.1은 [`binary`], 2.1은 [`binary_v2`]가 읽는다(레이아웃이 거의 모든
//!   절에서 다르다). 그 밖의 버전(4.0/4.2·3.x)은 [`SpineError::UnsupportedVersion`]으로
//!   알리고 JSON 경로를 쓰게 한다(로컬 실데이터는 4.1이다).
//!
//! # 원본과 같은 점
//!
//! * `skins`는 2.x의 배열 형식과 4.x의 이름 객체 형식을 모두 읽는다.
//! * 첨부 `path`가 없으면 첨부 이름을 쓴다(원본 `Attachment.path` 기본값).
//! * 애니메이션 키프레임의 커브는 `linear`/`stepped`/`curve`(3차 베지어)를 읽는다.
//! * `setup` 포즈에서 시작해 타임라인을 적용한 뒤 월드 변환을 갱신한다.

pub mod atlas;
pub mod binary;
pub mod binary_v2;
pub mod json;
pub mod pose;

use std::collections::BTreeMap;
use std::sync::Arc;

pub use atlas::{Atlas, AtlasPage, AtlasRegion};
pub use pose::{SpinePose, SpineQuad};

use json::Json;

/// 스켈레톤 데이터 오류.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SpineError {
    /// JSON 문법 오류.
    Json(String),
    /// 애틀러스 문법 오류.
    Atlas(String),
    /// 바이너리 판독 오류.
    Binary(String),
    /// 지원하지 않는 스파인 버전.
    UnsupportedVersion(String),
    /// 필수 필드가 없다.
    Missing(String),
}

impl std::fmt::Display for SpineError {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Json(message) => write!(formatter, "스파인 JSON: {message}"),
            Self::Atlas(message) => write!(formatter, "스파인 애틀러스: {message}"),
            Self::Binary(message) => write!(formatter, "스파인 바이너리: {message}"),
            Self::UnsupportedVersion(version) => {
                write!(formatter, "지원하지 않는 스파인 버전: {version}")
            }
            Self::Missing(field) => write!(formatter, "스파인 필드가 없다: {field}"),
        }
    }
}

/// 뼈 변환 모드(원본 `BoneData.TransformMode`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum TransformMode {
    /// 일반.
    #[default]
    Normal,
    /// 회전·반전 없이 이동만.
    OnlyTranslation,
    /// 반전·회전 없음.
    NoRotationOrReflection,
    /// 크기 없음.
    NoScale,
    /// 크기·반전 없음.
    NoScaleOrReflection,
}

impl TransformMode {
    /// 원본 열거형 값(0~4).
    #[must_use]
    pub const fn from_code(code: i32) -> Self {
        match code {
            1 => Self::OnlyTranslation,
            2 => Self::NoRotationOrReflection,
            3 => Self::NoScale,
            4 => Self::NoScaleOrReflection,
            _ => Self::Normal,
        }
    }

    /// JSON 문자열.
    #[must_use]
    pub fn from_name(name: &str) -> Self {
        match name {
            "onlyTranslation" => Self::OnlyTranslation,
            "noRotationOrReflection" => Self::NoRotationOrReflection,
            "noScale" => Self::NoScale,
            "noScaleOrReflection" => Self::NoScaleOrReflection,
            _ => Self::Normal,
        }
    }
}

/// 혼합 모드(원본 `BlendMode`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum BlendMode {
    /// 보통 알파 합성.
    #[default]
    Normal,
    /// 가산.
    Additive,
    /// 곱.
    Multiply,
    /// 스크린.
    Screen,
}

impl BlendMode {
    /// 원본 열거형 값(0~3).
    #[must_use]
    pub const fn from_code(code: i32) -> Self {
        match code {
            1 => Self::Additive,
            2 => Self::Multiply,
            3 => Self::Screen,
            _ => Self::Normal,
        }
    }
}

/// 뼈 하나(원본 `BoneData`).
#[derive(Debug, Clone, PartialEq, Default)]
pub struct BoneData {
    /// 이름.
    pub name: String,
    /// 부모 뼈 인덱스(루트면 `None`).
    pub parent: Option<usize>,
    /// `rotation`(도).
    pub rotation: f32,
    /// `x`.
    pub x: f32,
    /// `y`.
    pub y: f32,
    /// `scaleX`.
    pub scale_x: f32,
    /// `scaleY`.
    pub scale_y: f32,
    /// `shearX`.
    pub shear_x: f32,
    /// `shearY`.
    pub shear_y: f32,
    /// `length`.
    pub length: f32,
    /// `transform`.
    pub transform: TransformMode,
}

/// 슬롯 하나(원본 `SlotData`).
#[derive(Debug, Clone, PartialEq)]
pub struct SlotData {
    /// 이름.
    pub name: String,
    /// 붙는 뼈 인덱스.
    pub bone: usize,
    /// 기본 첨부 이름.
    pub attachment: Option<String>,
    /// 색(r,g,b,a, 0~1).
    pub color: [f32; 4],
    /// 어두운 색(4.x).
    pub dark: [f32; 4],
    /// 혼합 모드.
    pub blend: BlendMode,
}

impl Default for SlotData {
    fn default() -> Self {
        Self {
            name: String::new(),
            bone: 0,
            attachment: None,
            color: [1.0, 1.0, 1.0, 1.0],
            dark: [0.0, 0.0, 0.0, 0.0],
            blend: BlendMode::Normal,
        }
    }
}

/// 리전 첨부(원본 `RegionAttachment`).
#[derive(Debug, Clone, PartialEq, Default)]
pub struct RegionAttachment {
    /// 그림 이름(애틀러스 리전).
    pub path: String,
    /// `x`.
    pub x: f32,
    /// `y`.
    pub y: f32,
    /// `rotation`(도).
    pub rotation: f32,
    /// `scaleX`.
    pub scale_x: f32,
    /// `scaleY`.
    pub scale_y: f32,
    /// `width`.
    pub width: f32,
    /// `height`.
    pub height: f32,
}

impl RegionAttachment {
    /// 비어 있지 않은 첨부인가(폭·높이가 0이면 그리지 않는다).
    #[must_use]
    pub fn is_drawable(&self) -> bool {
        self.width > 0.0 && self.height > 0.0
    }
}

/// 메시 첨부(원본 `MeshAttachment`).
#[derive(Debug, Clone, PartialEq, Default)]
pub struct MeshAttachment {
    /// 그림 이름.
    pub path: String,
    /// 정점(x,y 쌍).
    pub vertices: Vec<f32>,
    /// UV(u,v 쌍).
    pub uvs: Vec<f32>,
    /// 삼각형 인덱스.
    pub triangles: Vec<u16>,
    /// 바운딩 사각형(x,y,width,height — 없으면 0).
    pub bounds: [f32; 4],
}

/// 첨부 종류.
#[derive(Debug, Clone, PartialEq)]
pub enum Attachment {
    /// 리전.
    Region(RegionAttachment),
    /// 메시.
    Mesh(MeshAttachment),
    /// 점.
    Point,
    /// 바운딩 박스.
    BoundingBox,
    /// 클리핑.
    Clipping,
    /// 경로.
    Path,
    /// 연결 메시(원본은 부모 메시를 복사한다 — 여기서는 그림만 쓴다).
    LinkedMesh(RegionAttachment),
    /// 모르는 종류(경고 없이 건너뛴다).
    Unknown,
}

impl Attachment {
    /// 그림 이름.
    #[must_use]
    pub fn path(&self) -> Option<&str> {
        match self {
            Self::Region(region) | Self::LinkedMesh(region) => Some(&region.path),
            Self::Mesh(mesh) => Some(&mesh.path),
            _ => None,
        }
    }
}

/// 스킨 하나 — (슬롯 인덱스, 첨부 이름) → 첨부.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Skin {
    /// 이름.
    pub name: String,
    /// 첨부.
    pub attachments: BTreeMap<(usize, String), Attachment>,
}

/// 키프레임 커브.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub enum Curve {
    /// 선형.
    #[default]
    Linear,
    /// 계단(값 유지).
    Stepped,
    /// 3차 베지어(x1, y1, x2, y2).
    Bezier([f32; 4]),
}

/// 뼈 타임라인 종류.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BoneTimelineKind {
    /// 회전(도).
    Rotate,
    /// 이동(x,y).
    Translate,
    /// 이동 x만(4.x `TranslateX` 타임라인).
    TranslateX,
    /// 이동 y만.
    TranslateY,
    /// 크기(x,y).
    Scale,
    /// 크기 x만.
    ScaleX,
    /// 크기 y만.
    ScaleY,
    /// 전단(x,y).
    Shear,
    /// 전단 x만.
    ShearX,
    /// 전단 y만.
    ShearY,
}

/// 뼈 키프레임 하나. `values`는 종류에 따라 `[angle, 0]`/`[x, y]`다.
#[derive(Debug, Clone, PartialEq)]
pub struct BoneKey {
    /// 시각(초).
    pub time: f32,
    /// 값.
    pub values: [f32; 2],
    /// 다음 키까지의 커브.
    pub curve: Curve,
}

/// 색 키프레임 하나(r,g,b,a).
#[derive(Debug, Clone, PartialEq)]
pub struct ColorKey {
    /// 시각(초).
    pub time: f32,
    /// 색.
    pub color: [f32; 4],
    /// 커브.
    pub curve: Curve,
}

/// 첨부 키프레임 하나.
#[derive(Debug, Clone, PartialEq)]
pub struct AttachmentKey {
    /// 시각(초).
    pub time: f32,
    /// 첨부 이름(없으면 첨부 해제).
    pub name: Option<String>,
}

/// 타임라인.
#[derive(Debug, Clone, PartialEq)]
pub enum Timeline {
    /// 뼈 회전·이동·크기·전단.
    Bone {
        /// 뼈 인덱스.
        bone: usize,
        /// 종류.
        kind: BoneTimelineKind,
        /// 키.
        keys: Vec<BoneKey>,
    },
    /// 슬롯 색.
    Color {
        /// 슬롯 인덱스.
        slot: usize,
        /// 키.
        keys: Vec<ColorKey>,
    },
    /// 슬롯 첨부.
    Attachment {
        /// 슬롯 인덱스.
        slot: usize,
        /// 키.
        keys: Vec<AttachmentKey>,
    },
    /// 그리기 순서 — 키마다 (슬롯 인덱스, 오프셋) 쌍. 오프셋은 음수일 수 있다.
    DrawOrder {
        /// 키.
        keys: Vec<(f32, Vec<(usize, i32)>)>,
    },
}

/// 애니메이션 하나.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct AnimationData {
    /// 이름.
    pub name: String,
    /// 길이(초).
    pub duration: f32,
    /// 타임라인.
    pub timelines: Vec<Timeline>,
}

/// 스켈레톤 데이터 전체.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct SkeletonData {
    /// `skeleton/spine`.
    pub version: String,
    /// `skeleton/x`.
    pub x: f32,
    /// `skeleton/y`.
    pub y: f32,
    /// `skeleton/width`.
    pub width: f32,
    /// `skeleton/height`.
    pub height: f32,
    /// `skeleton/fps`.
    pub fps: f32,
    /// 뼈.
    pub bones: Vec<BoneData>,
    /// 슬롯.
    pub slots: Vec<SlotData>,
    /// 기본 스킨.
    pub default_skin: Skin,
    /// 이름별 스킨.
    pub skins: BTreeMap<String, Skin>,
    /// 이름별 애니메이션.
    pub animations: BTreeMap<String, AnimationData>,
    /// 읽는 동안 남긴 진단.
    pub warnings: Vec<String>,
}

impl SkeletonData {
    /// 스킨에서 첨부를 찾는다(기본 스킨 → 이름 스킨 순, 원본 `Skeleton.SetSkin`과 같다).
    #[must_use]
    pub fn attachment(&self, skin: Option<&str>, slot: usize, name: &str) -> Option<&Attachment> {
        if let Some(skin_name) = skin
            && let Some(skin) = self.skins.get(skin_name)
            && let Some(attachment) = skin
                .attachments
                .get(&(slot, name.to_owned()))
                .or_else(|| skin.attachments.get(&(usize::MAX, name.to_owned())))
        {
            return Some(attachment);
        }
        self.default_skin
            .attachments
            .get(&(slot, name.to_owned()))
            .or_else(|| {
                self.default_skin
                    .attachments
                    .get(&(usize::MAX, name.to_owned()))
            })
    }

    /// 애니메이션 이름 목록(이름 순).
    #[must_use]
    pub fn animation_names(&self) -> Vec<String> {
        self.animations.keys().cloned().collect()
    }

    /// JSON 문서를 읽는다.
    ///
    /// # Errors
    ///
    /// JSON 문법 오류, 필수 필드 누락, 지원하지 않는 버전.
    pub fn from_json(text: &str) -> Result<Self, SpineError> {
        let root = json::parse(text).map_err(SpineError::Json)?;
        Self::from_json_value(&root)
    }

    fn from_json_value(root: &Json) -> Result<Self, SpineError> {
        let skeleton = root.get("skeleton");
        let version = skeleton
            .and_then(|skeleton| skeleton.get("spine"))
            .and_then(Json::as_str)
            .unwrap_or("0.0")
            .to_owned();
        let major = version
            .split('.')
            .next()
            .and_then(|major| major.parse::<u32>().ok())
            .unwrap_or(0);
        if major != 2 && major != 3 && major != 4 {
            return Err(SpineError::UnsupportedVersion(version));
        }
        let mut data = Self {
            version,
            x: skeleton
                .and_then(|skeleton| skeleton.get("x"))
                .and_then(Json::as_f32)
                .unwrap_or(0.0),
            y: skeleton
                .and_then(|skeleton| skeleton.get("y"))
                .and_then(Json::as_f32)
                .unwrap_or(0.0),
            width: skeleton
                .and_then(|skeleton| skeleton.get("width"))
                .and_then(Json::as_f32)
                .unwrap_or(0.0),
            height: skeleton
                .and_then(|skeleton| skeleton.get("height"))
                .and_then(Json::as_f32)
                .unwrap_or(0.0),
            fps: skeleton
                .and_then(|skeleton| skeleton.get("fps"))
                .and_then(Json::as_f32)
                .unwrap_or(30.0),
            ..Self::default()
        };

        // 뼈 — 이름 → 인덱스.
        let mut bone_index: BTreeMap<String, usize> = BTreeMap::new();
        for (index, bone) in root
            .get("bones")
            .map_or(&[][..], Json::items)
            .iter()
            .enumerate()
        {
            let name = bone
                .get("name")
                .and_then(Json::as_str)
                .ok_or_else(|| SpineError::Missing("bones[].name".to_owned()))?
                .to_owned();
            let parent_name = bone.get("parent").and_then(Json::as_str);
            let parent = parent_name.and_then(|parent| bone_index.get(parent).copied());
            if parent_name.is_some() && parent.is_none() {
                data.warnings
                    .push(format!("뼈 {name}의 부모 {parent_name:?}를 찾지 못했다"));
            }
            bone_index.insert(name.clone(), index);
            data.bones.push(BoneData {
                name,
                parent,
                rotation: number(bone, "rotation"),
                x: number(bone, "x"),
                y: number(bone, "y"),
                scale_x: bone
                    .get("scaleX")
                    .map_or(1.0, |value| value.as_f32().unwrap_or(1.0)),
                scale_y: bone
                    .get("scaleY")
                    .map_or(1.0, |value| value.as_f32().unwrap_or(1.0)),
                shear_x: number(bone, "shearX"),
                shear_y: number(bone, "shearY"),
                length: number(bone, "length"),
                transform: bone
                    .get("transform")
                    .and_then(Json::as_str)
                    .map_or(TransformMode::Normal, TransformMode::from_name),
            });
        }
        if data.bones.is_empty() {
            return Err(SpineError::Missing("bones".to_owned()));
        }

        // 슬롯.
        let mut slot_index: BTreeMap<String, usize> = BTreeMap::new();
        for (index, slot) in root
            .get("slots")
            .map_or(&[][..], Json::items)
            .iter()
            .enumerate()
        {
            let name = slot
                .get("name")
                .and_then(Json::as_str)
                .ok_or_else(|| SpineError::Missing("slots[].name".to_owned()))?
                .to_owned();
            let bone_name = slot.get("bone").and_then(Json::as_str).unwrap_or("");
            let bone = bone_index
                .get(bone_name)
                .copied()
                .ok_or_else(|| SpineError::Missing(format!("slot {name}의 뼈 {bone_name}")))?;
            slot_index.insert(name.clone(), index);
            data.slots.push(SlotData {
                name,
                bone,
                attachment: slot
                    .get("attachment")
                    .and_then(Json::as_str)
                    .map(str::to_owned),
                color: color(slot.get("color"), [1.0, 1.0, 1.0, 1.0]),
                dark: color(slot.get("dark"), [0.0, 0.0, 0.0, 0.0]),
                blend: slot.get("blend").and_then(Json::as_str).map_or(
                    BlendMode::Normal,
                    |blend| match blend {
                        "additive" => BlendMode::Additive,
                        "multiply" => BlendMode::Multiply,
                        "screen" => BlendMode::Screen,
                        _ => BlendMode::Normal,
                    },
                ),
            });
        }

        // 스킨 — 2.x 배열 형식, 4.x 이름 객체 형식.
        let skins = root.get("skins");
        let mut read_skin = |name: String, value: &Json| {
            let skin = read_skin_value(&name, value, &slot_index, &mut data.warnings);
            if name == "default" {
                data.default_skin = skin.clone();
            }
            data.skins.insert(name, skin);
        };
        match skins {
            Some(Json::Array(items)) => {
                for item in items {
                    let name = item
                        .get("name")
                        .and_then(Json::as_str)
                        .unwrap_or("default")
                        .to_owned();
                    read_skin(name, item);
                }
            }
            Some(Json::Object(entries)) => {
                for (name, value) in entries {
                    read_skin(name.clone(), value);
                }
            }
            _ => {}
        }

        // 애니메이션.
        if let Some(animations) = root.get("animations") {
            for (name, animation) in animations.entries() {
                if let Some(data_animation) = read_animation(
                    name,
                    animation,
                    &bone_index,
                    &slot_index,
                    major >= 4,
                    &mut data.warnings,
                ) {
                    data.animations.insert(name.clone(), data_animation);
                }
            }
        }
        Ok(data)
    }
}

/// 스킨 하나를 읽는다. 4.x는 `attachments`, 2.x는 스킨 객체 바로 아래에 슬롯 표가 온다.
fn read_skin_value(
    name: &str,
    value: &Json,
    slot_index: &BTreeMap<String, usize>,
    warnings: &mut Vec<String>,
) -> Skin {
    let mut skin = Skin {
        name: name.to_owned(),
        ..Skin::default()
    };
    let attachment_root = value.get("attachments").unwrap_or(value);
    for (slot_name, slot_attachments) in attachment_root.entries() {
        // 4.x는 슬롯 이름이 하위 객체의 키다. 2.x도 같다.
        let Some(slot) = slot_index.get(slot_name).copied() else {
            warnings.push(format!("스킨 {name}의 슬롯 {slot_name}을 찾지 못했다"));
            continue;
        };
        for (attachment_name, attachment) in slot_attachments.entries() {
            let parsed = read_attachment(attachment_name, attachment, warnings);
            skin.attachments
                .insert((slot, attachment_name.clone()), parsed);
        }
    }
    skin
}

fn read_attachment(name: &str, value: &Json, warnings: &mut Vec<String>) -> Attachment {
    let kind = value.get("type").and_then(Json::as_str).unwrap_or("region");
    let path = value
        .get("path")
        .and_then(Json::as_str)
        .unwrap_or(name)
        .to_owned();
    match kind {
        "region" => Attachment::Region(RegionAttachment {
            path,
            x: number(value, "x"),
            y: number(value, "y"),
            rotation: number(value, "rotation"),
            scale_x: value
                .get("scaleX")
                .map_or(1.0, |v| v.as_f32().unwrap_or(1.0)),
            scale_y: value
                .get("scaleY")
                .map_or(1.0, |v| v.as_f32().unwrap_or(1.0)),
            width: number(value, "width"),
            height: number(value, "height"),
        }),
        "mesh" => Attachment::Mesh(read_mesh(path, value)),
        "linkedmesh" => Attachment::LinkedMesh(RegionAttachment {
            path,
            width: number(value, "width"),
            height: number(value, "height"),
            ..RegionAttachment::default()
        }),
        "point" => Attachment::Point,
        "boundingbox" => Attachment::BoundingBox,
        "clipping" => Attachment::Clipping,
        "path" => Attachment::Path,
        other => {
            warnings.push(format!("모르는 첨부 종류 {other}({name})"));
            Attachment::Unknown
        }
    }
}

fn read_mesh(path: String, value: &Json) -> MeshAttachment {
    let vertices = value.get("vertices").map(Json::floats).unwrap_or_default();
    let uvs = value.get("uvs").map(Json::floats).unwrap_or_default();
    let triangles = value
        .get("triangles")
        .map(|triangles| {
            triangles
                .items()
                .iter()
                .filter_map(|value| value.as_f64().map(|value| value as u16))
                .collect()
        })
        .unwrap_or_default();
    let mut bounds = [0.0; 4];
    if let Some(width) = value.get("width").and_then(Json::as_f32) {
        bounds[2] = width;
    }
    if let Some(height) = value.get("height").and_then(Json::as_f32) {
        bounds[3] = height;
    }
    MeshAttachment {
        path,
        vertices,
        uvs,
        triangles,
        bounds,
    }
}

fn read_animation(
    name: &str,
    value: &Json,
    bone_index: &BTreeMap<String, usize>,
    slot_index: &BTreeMap<String, usize>,
    absolute_curves: bool,
    warnings: &mut Vec<String>,
) -> Option<AnimationData> {
    let mut animation = AnimationData {
        name: name.to_owned(),
        duration: number(value, "duration").max(0.0),
        timelines: Vec::new(),
    };
    if let Some(bones) = value.get("bones") {
        for (bone_name, bone) in bones.entries() {
            let Some(bone_index) = bone_index.get(bone_name).copied() else {
                warnings.push(format!("애니메이션 {name}의 뼈 {bone_name}을 찾지 못했다"));
                continue;
            };
            // 4.x는 한 축만 있는 타임라인을 `translatex`/`scaleY`처럼 소문자 이름으로 쓴다.
            let kinds = [
                ("rotate", BoneTimelineKind::Rotate),
                ("translate", BoneTimelineKind::Translate),
                ("translatex", BoneTimelineKind::TranslateX),
                ("translatey", BoneTimelineKind::TranslateY),
                ("scale", BoneTimelineKind::Scale),
                ("scalex", BoneTimelineKind::ScaleX),
                ("scaley", BoneTimelineKind::ScaleY),
                ("shear", BoneTimelineKind::Shear),
                ("shearx", BoneTimelineKind::ShearX),
                ("sheary", BoneTimelineKind::ShearY),
            ];
            for (key, kind) in kinds {
                if let Some(keys) = bone.get(key) {
                    let kind = axis_kind(keys, kind);
                    let mut keys = read_bone_keys(keys, kind);
                    if !absolute_curves {
                        absolutize_bone_curves(&mut keys);
                    }
                    if !keys.is_empty() {
                        animation.timelines.push(Timeline::Bone {
                            bone: bone_index,
                            kind,
                            keys,
                        });
                    }
                }
            }
            if bone.get("deform").is_some() {
                warnings.push(format!(
                    "애니메이션 {name}의 deform 타임라인은 아직 적용하지 않는다"
                ));
            }
        }
    }
    if let Some(slots) = value.get("slots") {
        for (slot_name, slot) in slots.entries() {
            let Some(slot_index) = slot_index.get(slot_name).copied() else {
                warnings.push(format!(
                    "애니메이션 {name}의 슬롯 {slot_name}을 찾지 못했다"
                ));
                continue;
            };
            // 3.x는 `color` 하나, 4.x는 `rgba`/`rgb`/`alpha`/`rgba2`/`rgb2`로 나뉘다.
            // `rgb`·`alpha`는 알파·rgb 중 하나만 건드리므로 나머지를 NaN(유지)으로 둔다.
            let color_keys = [
                ("rgba", SlotColorKind::Rgba),
                ("rgb", SlotColorKind::Rgb),
                ("alpha", SlotColorKind::Alpha),
                ("rgba2", SlotColorKind::Rgba),
                ("rgb2", SlotColorKind::Rgb),
                ("color", SlotColorKind::Rgba),
            ];
            for (key, kind) in color_keys {
                let Some(color_value) = slot.get(key) else {
                    continue;
                };
                let mut keys: Vec<ColorKey> = color_value
                    .items()
                    .iter()
                    .map(|key| {
                        // `color`(3.x/RGBA) 또는 `light`(RGBA2/RGB2). 없으면 NaN(기존 색 유지).
                        let source = key.get("color").or_else(|| key.get("light"));
                        let parsed = match kind {
                            SlotColorKind::Rgba => color(source, [f32::NAN; 4]),
                            SlotColorKind::Rgb => {
                                let mut parsed = color(source, [f32::NAN; 4]);
                                parsed[3] = f32::NAN;
                                parsed
                            }
                            SlotColorKind::Alpha => {
                                [f32::NAN, f32::NAN, f32::NAN, number(key, "value")]
                            }
                        };
                        ColorKey {
                            time: number(key, "time"),
                            color: parsed,
                            curve: read_curve(key),
                        }
                    })
                    .collect();
                keys.sort_by(|left, right| left.time.total_cmp(&right.time));
                if !absolute_curves {
                    absolutize_color_curves(&mut keys);
                }
                if !keys.is_empty() {
                    animation.timelines.push(Timeline::Color {
                        slot: slot_index,
                        keys,
                    });
                }
                break;
            }
            if let Some(attachment) = slot.get("attachment") {
                let keys: Vec<AttachmentKey> = attachment
                    .items()
                    .iter()
                    .map(|key| AttachmentKey {
                        time: number(key, "time"),
                        name: key.get("name").and_then(Json::as_str).map(str::to_owned),
                    })
                    .collect();
                if !keys.is_empty() {
                    animation.timelines.push(Timeline::Attachment {
                        slot: slot_index,
                        keys,
                    });
                }
            }
        }
    }
    if let Some(draw_order) = value.get("drawOrder") {
        let keys: Vec<(f32, Vec<(usize, i32)>)> = draw_order
            .items()
            .iter()
            .map(|key| {
                let offsets = key
                    .get("offsets")
                    .map(|offsets| {
                        offsets
                            .items()
                            .iter()
                            .filter_map(|offset| {
                                // 4.x는 슬롯 이름과 (음수 가능한) 오프셋을 쓴다.
                                let slot = offset
                                    .get("slot")
                                    .and_then(Json::as_str)
                                    .and_then(|name| slot_index.get(name).copied())?;
                                let value = offset.get("offset").and_then(Json::as_f64)?;
                                Some((slot, value as i32))
                            })
                            .collect()
                    })
                    .unwrap_or_default();
                (number(key, "time"), offsets)
            })
            .collect();
        if !keys.is_empty() {
            animation.timelines.push(Timeline::DrawOrder { keys });
        }
    }
    if animation.duration <= 0.0 {
        // 길이가 없으면 마지막 키 시각을 쓴다(원본 `Animation.duration`은 필수지만 파일에
        // 빠진 경우가 있다).
        let mut last = 0.0_f32;
        for timeline in &animation.timelines {
            match timeline {
                Timeline::Bone { keys, .. } => {
                    last = last.max(keys.last().map_or(0.0, |key| key.time));
                }
                Timeline::Color { keys, .. } => {
                    last = last.max(keys.last().map_or(0.0, |key| key.time));
                }
                Timeline::Attachment { keys, .. } => {
                    last = last.max(keys.last().map_or(0.0, |key| key.time));
                }
                Timeline::DrawOrder { keys } => {
                    last = last.max(keys.last().map_or(0.0, |key| key.0));
                }
            }
        }
        animation.duration = last;
    }
    Some(animation)
}

/// 슬롯 색 타임라인의 종류(4.x JSON은 `rgba`/`rgb`/`alpha`로 나뉜다).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum SlotColorKind {
    Rgba,
    Rgb,
    Alpha,
}

/// x/y 타임라인 중 한 축만 있는 JSON(4.x `TranslateX` 등)을 축 종류로 바꾼다.
fn axis_kind(value: &Json, kind: BoneTimelineKind) -> BoneTimelineKind {
    let has_x = value
        .items()
        .iter()
        .any(|key| key.get("x").and_then(Json::as_f64).is_some());
    let has_y = value
        .items()
        .iter()
        .any(|key| key.get("y").and_then(Json::as_f64).is_some());
    match (kind, has_x, has_y) {
        (BoneTimelineKind::Translate, true, false) => BoneTimelineKind::TranslateX,
        (BoneTimelineKind::Translate, false, true) => BoneTimelineKind::TranslateY,
        (BoneTimelineKind::Scale, true, false) => BoneTimelineKind::ScaleX,
        (BoneTimelineKind::Scale, false, true) => BoneTimelineKind::ScaleY,
        (BoneTimelineKind::Shear, true, false) => BoneTimelineKind::ShearX,
        (BoneTimelineKind::Shear, false, true) => BoneTimelineKind::ShearY,
        _ => kind,
    }
}

fn read_bone_keys(value: &Json, kind: BoneTimelineKind) -> Vec<BoneKey> {
    let mut keys: Vec<BoneKey> = value
        .items()
        .iter()
        .map(|key| {
            let values = match kind {
                // 4.x는 rotate 키에 `value`, 3.x는 `angle`을 쓴다.
                BoneTimelineKind::Rotate => [
                    key.get("value")
                        .or_else(|| key.get("angle"))
                        .and_then(Json::as_f32)
                        .unwrap_or(0.0),
                    0.0,
                ],
                BoneTimelineKind::TranslateX => [number(key, "value"), 0.0],
                BoneTimelineKind::TranslateY => [0.0, number(key, "value")],
                BoneTimelineKind::Translate => [number(key, "x"), number(key, "y")],
                BoneTimelineKind::ScaleX => [scale_value(key, "value"), 1.0],
                BoneTimelineKind::ScaleY => [1.0, scale_value(key, "value")],
                BoneTimelineKind::Scale => [scale_value(key, "x"), scale_value(key, "y")],
                BoneTimelineKind::ShearX => [number(key, "value"), 0.0],
                BoneTimelineKind::ShearY => [0.0, number(key, "value")],
                BoneTimelineKind::Shear => [number(key, "x"), number(key, "y")],
            };
            BoneKey {
                time: number(key, "time"),
                values,
                curve: read_curve(key),
            }
        })
        .collect();
    keys.sort_by(|left, right| left.time.total_cmp(&right.time));
    keys
}

fn scale_value(key: &Json, name: &str) -> f32 {
    key.get(name).and_then(Json::as_f32).unwrap_or(1.0)
}

/// 3.x/2.x JSON의 커브는 `[0, 1]` 정규화 좌표다(4.x는 (시간, 값) 절대 좌표).
///
/// 둘 다 절대 좌표로 맞춰 두어야 보간식 하나로 평가할 수 있다.
fn absolutize_bone_curves(keys: &mut [BoneKey]) {
    for index in 0..keys.len().saturating_sub(1) {
        let time1 = keys[index].time;
        let time2 = keys[index + 1].time;
        let value1 = keys[index].values[0];
        let value2 = keys[index + 1].values[0];
        keys[index].curve = absolutize_curve(keys[index].curve, time1, time2, value1, value2);
    }
}

fn absolutize_color_curves(keys: &mut [ColorKey]) {
    for index in 0..keys.len().saturating_sub(1) {
        let time1 = keys[index].time;
        let time2 = keys[index + 1].time;
        // 첫 유한 채널(없으면 알파)을 기준으로 정화한다.
        let channel = (0..4)
            .find(|channel| keys[index].color[*channel].is_finite())
            .unwrap_or(3);
        let value1 = keys[index].color[channel];
        let value2 = keys[index + 1].color[channel];
        keys[index].curve = absolutize_curve(keys[index].curve, time1, time2, value1, value2);
    }
}

fn absolutize_curve(curve: Curve, time1: f32, time2: f32, value1: f32, value2: f32) -> Curve {
    let Curve::Bezier([cx1, cy1, cx2, cy2]) = curve else {
        return curve;
    };
    let time_span = time2 - time1;
    let value_span = value2 - value1;
    let value = |offset: f32| {
        if value_span.abs() > f32::EPSILON && value1.is_finite() {
            value1 + offset * value_span
        } else {
            offset
        }
    };
    Curve::Bezier([
        time1 + cx1 * time_span,
        value(cy1),
        time1 + cx2 * time_span,
        value(cy2),
    ])
}

/// 키의 커브를 읽는다.
fn read_curve(key: &Json) -> Curve {
    match key.get("curve").and_then(Json::as_str) {
        Some("stepped") => Curve::Stepped,
        Some(_) => Curve::Linear,
        None => {
            if let Some(curve) = key.get("curve") {
                let values = curve.floats();
                if values.len() >= 4 {
                    return Curve::Bezier([values[0], values[1], values[2], values[3]]);
                }
            }
            Curve::Linear
        }
    }
}

fn number(value: &Json, key: &str) -> f32 {
    value.get(key).and_then(Json::as_f32).unwrap_or(0.0)
}

fn color(value: Option<&Json>, fallback: [f32; 4]) -> [f32; 4] {
    if let Some(Json::String(text)) = value {
        // RRGGBB 또는 RRGGBBAA 16진 문자열.
        let parse = |range: std::ops::Range<usize>| -> Option<f32> {
            text.get(range)
                .and_then(|part| u8::from_str_radix(part, 16).ok())
                .map(|value| f32::from(value) / 255.0)
        };
        return [
            parse(0..2).unwrap_or(1.0),
            parse(2..4).unwrap_or(1.0),
            parse(4..6).unwrap_or(1.0),
            parse(6..8).unwrap_or(1.0),
        ];
    }
    if let Some(Json::Array(items)) = value {
        let mut out = fallback;
        for (slot, item) in out.iter_mut().zip(items.iter()) {
            if let Some(value) = item.as_f32() {
                *slot = value;
            }
        }
        return out;
    }
    fallback
}

/// 스켈레톤과 애틀러스, 선택 스킨·애니메이션을 함께 다루는 값.
#[derive(Debug, Clone)]
pub struct SpineAsset {
    /// 스켈레톤.
    pub data: Arc<SkeletonData>,
    /// 애틀러스.
    pub atlas: Atlas,
}

impl SpineAsset {
    /// 데이터와 애틀러스를 묶는다.
    #[must_use]
    pub fn new(data: SkeletonData, atlas: Atlas) -> Self {
        Self {
            data: Arc::new(data),
            atlas,
        }
    }

    /// 애니메이션 이름 목록.
    #[must_use]
    pub fn animation_names(&self) -> Vec<String> {
        self.data.animation_names()
    }

    /// 시각의 포즈를 만든다.
    #[must_use]
    pub fn pose(&self, animation: Option<&str>, time: f32, skin: Option<&str>) -> SpinePose {
        pose::build_pose(&self.data, &self.atlas, animation, time, skin)
    }
}

/// 키프레임 배열에서 시각의 값을 보간한다.
///
/// `values`는 키마다 `width`개 성분을 갖는다. 반환값의 길이는 `width`다.
/// 첫 키보다 이른 시각은 타임라인을 적용하지 않은 것이다 — `fallback`을 돌려준다.
pub(crate) fn sample_keys(keys: &[BoneKey], time: f32, width: usize, fallback: &[f32]) -> Vec<f32> {
    if keys.is_empty() || width == 0 {
        return fallback.to_vec();
    }
    if time < keys[0].time {
        return fallback.to_vec();
    }
    if time == keys[0].time {
        return keys[0].values[..width.min(2)].to_vec();
    }
    for pair in keys.windows(2) {
        let [current, next] = pair else {
            continue;
        };
        if time < next.time {
            let mut out = Vec::with_capacity(width);
            for channel in 0..width {
                let from = current.values.get(channel).copied().unwrap_or(0.0);
                let to = next.values.get(channel).copied().unwrap_or(0.0);
                out.push(match current.curve {
                    Curve::Stepped => from,
                    Curve::Linear => {
                        let span = next.time - current.time;
                        let amount = if span <= 0.0 {
                            0.0
                        } else {
                            ((time - current.time) / span).clamp(0.0, 1.0)
                        };
                        from + (to - from) * amount
                    }
                    curve @ Curve::Bezier(..) => {
                        sample_bezier(curve, current.time, next.time, from, to, time)
                    }
                });
            }
            return out;
        }
    }
    let last = keys.last().map_or(&[] as &[f32], |key| &key.values);
    last[..width.min(2)].to_vec()
}

/// 절대 좌표 3차 베지어에서 `x`의 값.
///
/// 제어점은 원본과 같이 **(시간, 값)** 절대 좌표다(스켈레톤 4.x `CurveTimeline.setBezier`).
/// 예전에는 `[0, 1]` 정규화 커브로 계산해 시간이 1초를 넘는 4.x 애니메이션이 즉시 끝값으로 튀었다.
pub(crate) fn sample_bezier(
    curve: Curve,
    time1: f32,
    time2: f32,
    value1: f32,
    value2: f32,
    x: f32,
) -> f32 {
    let Curve::Bezier([cx1, cy1, cx2, cy2]) = curve else {
        return value1;
    };
    if !(time1.is_finite()
        && time2.is_finite()
        && cx1.is_finite()
        && cx2.is_finite()
        && x.is_finite())
        || time2 <= time1
    {
        return value1;
    }
    let cubic = |a: f32, b: f32, c: f32, d: f32, t: f32| {
        let one = 1.0 - t;
        one * one * one * a + 3.0 * one * one * t * b + 3.0 * one * t * t * c + t * t * t * d
    };
    let mut low = 0.0_f32;
    let mut high = 1.0_f32;
    for _ in 0..24 {
        let mid = (low + high) * 0.5;
        if cubic(time1, cx1, cx2, time2, mid) < x {
            low = mid;
        } else {
            high = mid;
        }
    }
    let t = (low + high) * 0.5;
    cubic(value1, cy1, cy2, value2, t)
}

/// 색 키 배열에서 시각의 색을 보간한다.
///
/// 채널이 `NaN`이면 그 채널은 애니메이션하지 않는다(슬롯 `rgb`/`alpha` 타임라인).
pub(crate) fn sample_colors(keys: &[ColorKey], time: f32, fallback: [f32; 4]) -> [f32; 4] {
    if keys.is_empty() {
        return fallback;
    }
    if time < keys[0].time {
        return fallback;
    }
    if time == keys[0].time {
        return keys[0].color;
    }
    for pair in keys.windows(2) {
        let [current, next] = pair else {
            continue;
        };
        if time < next.time {
            let mut out = [0.0_f32; 4];
            for (channel, slot) in out.iter_mut().enumerate() {
                let from = current.color[channel];
                let to = next.color[channel];
                if from.is_nan() || to.is_nan() {
                    *slot = f32::NAN;
                    continue;
                }
                *slot = match current.curve {
                    Curve::Stepped => from,
                    Curve::Linear => {
                        let span = next.time - current.time;
                        let amount = if span <= 0.0 {
                            0.0
                        } else {
                            ((time - current.time) / span).clamp(0.0, 1.0)
                        };
                        from + (to - from) * amount
                    }
                    curve @ Curve::Bezier(..) => {
                        sample_bezier(curve, current.time, next.time, from, to, time)
                    }
                };
            }
            return out;
        }
    }
    keys.last().map_or(fallback, |key| key.color)
}

#[cfg(test)]
mod tests {
    use super::{Curve, SkeletonData, SpineAsset, atlas::Atlas};

    const SKELETON: &str = r#"{
        "skeleton": {"spine": "4.1.24", "width": 200, "height": 100},
        "bones": [
            {"name": "root"},
            {"name": "bone", "parent": "root", "x": 10, "y": 20, "rotation": 0}
        ],
        "slots": [{"name": "slot", "bone": "bone", "attachment": "img"}],
        "skins": {"default": {"attachments": {"slot": {"img": {
            "width": 32, "height": 16, "x": 0, "y": 0
        }}}}},
        "animations": {"idle": {"bones": {"bone": {
            "rotate": [{"time": 0, "angle": 0}, {"time": 1, "angle": 90}],
            "translate": [{"time": 0, "x": 0, "y": 0}, {"time": 1, "x": 100, "y": 0}]
        }}, "duration": 1}}
    }"#;

    const ATLAS: &str = "img.png\nsize:64,64\nimg\nbounds:0,0,32,16\n";

    #[test]
    fn json_skeleton_reads_bones_slots_skin_and_animation() {
        let data = SkeletonData::from_json(SKELETON).expect("skeleton");
        assert_eq!(data.version, "4.1.24");
        assert_eq!(data.bones.len(), 2);
        assert_eq!(data.bones[1].parent, Some(0));
        assert_eq!(data.bones[1].x, 10.0);
        let attachment = data.attachment(None, 0, "img").expect("attachment");
        assert_eq!(attachment.path(), Some("img"));
        let animation = &data.animations["idle"];
        assert_eq!(animation.timelines.len(), 2);
        match &animation.timelines[0] {
            super::Timeline::Bone { kind, keys, .. } => {
                assert_eq!(*kind, super::BoneTimelineKind::Rotate);
                assert_eq!(keys[1].curve, Curve::Linear);
            }
            other => panic!("rotate 타임라인이 아니다: {other:?}"),
        }
    }

    #[test]
    fn pose_at_half_time_interpolates() {
        let asset = SpineAsset::new(
            SkeletonData::from_json(SKELETON).expect("skeleton"),
            Atlas::parse(ATLAS).expect("atlas"),
        );
        let pose = asset.pose(Some("idle"), 0.5, None);
        assert_eq!(pose.quads.len(), 1);
        let quad = &pose.quads[0];
        // 뼈가 (10,20)에서 45도 돌고 x로 50 이동했다 — 중심이 대략 (60,20) 근처다.
        let center_x = quad.corners.iter().map(|corner| corner[0]).sum::<f32>() / 4.0;
        let center_y = quad.corners.iter().map(|corner| corner[1]).sum::<f32>() / 4.0;
        assert!(center_x > 40.0 && center_x < 90.0, "center_x={center_x}");
        assert!(center_y.abs() < 30.0, "center_y={center_y}");
    }

    #[test]
    fn single_axis_translate_keeps_the_other_setup_value() {
        let text = r#"{
            "skeleton": {"spine": "4.1.24"},
            "bones": [{"name": "root", "x": 5, "y": 7}],
            "slots": [{"name": "slot", "bone": "root", "attachment": "img"}],
            "skins": {"default": {"attachments": {"slot": {"img": {"width": 8, "height": 8}}}}},
            "animations": {"move": {"bones": {"root": {
                "translate": [{"time": 0, "x": 5}, {"time": 1, "x": 105}]
            }}, "duration": 1}}
        }"#;
        let asset = SpineAsset::new(
            SkeletonData::from_json(text).expect("skeleton"),
            Atlas::parse("img.png\nsize:16,16\nimg\nbounds:0,0,8,8\n").expect("atlas"),
        );
        let pose = asset.pose(Some("move"), 0.5, None);
        let center_y = pose.quads[0]
            .corners
            .iter()
            .map(|corner| corner[1])
            .sum::<f32>()
            / 4.0;
        // y는 셋업 값 7을 유지해야 한다(예전에는 0으로 덮였다).
        assert!((center_y - 7.0).abs() < 0.5, "center_y={center_y}");
    }

    #[test]
    fn version_two_uses_array_skins() {
        let text = r#"{
            "skeleton": {"spine": "2.1.27"},
            "bones": [{"name": "root"}],
            "slots": [{"name": "slot", "bone": "root"}],
            "skins": [{"name": "default", "slot": {"img": {"width": 8, "height": 8}}}],
            "animations": {}
        }"#;
        let data = SkeletonData::from_json(text).expect("v2 skeleton");
        assert!(data.attachment(None, 0, "img").is_some());
    }
}
