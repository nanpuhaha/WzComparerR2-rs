//! 스파인 2.x 바이너리(`*.skel`) 판독 (ANI-03).
//!
//! WzComparerR2의 `Spine.V2` 런타임은 **Spine 2.1 계열**이다(원본 코드가
//! `SkinnedMeshAttachment`, `AttachmentKeyTuple` 같은 2.1 전용 타입을 쓴다). 그래서 판독기도
//! 공식 `spine-runtimes 2.1` 의 `spine-csharp/SkeletonBinary.cs`(`ReadSkeletonData`·
//! `ReadAttachment`·`ReadAnimation`)의 바이트 배치를 그대로 옮겼다. 4.x 판독기
//! ([`super::binary`])와 레이아웃이 거의 모든 절에서 다르다.
//!
//! * **헤더** — `hash`(문자열), `version`(문자열), `width`·`height`(float), `nonessential`.
//!   `nonessential`이면 `imagesPath`(문자열) 하나만 더 있다(fps 필드는 2.x에 없다).
//! * **뼈** — 이름, 부모(1부터, 0=없음), `x`·`y`·`scaleX`·`scaleY`·`rotation`·`length`,
//!   `flipX`·`flipY`·`inheritScale`·`inheritRotation`(bool), nonessential이면 색 int 하나.
//!   (3.x의 `shear`·`transformMode`는 2.x에 없다.)
//! * **슬롯** — 이름, 뼈, 색 int(4바이트 RGBA), 첨부 이름, `additiveBlending`(bool).
//!   (3.x의 `darkColor`·`blendMode` varint는 2.x에 없다.)
//! * **IK 제약** — 이름, 뼈 개수·목록, 대상, `mix`, `bendDirection` (3.x의 `order`가 없다).
//! * **첨부** 4종 — 리전(0)·바운딩박스(1)·메시(2)·스킨드메시(3). 메시는
//!   `path`·UV·삼각형·정점·색·`hullLength` 순서이고, nonessential이면 `edges`·폭·높이가 붙는다.
//!   스킨드메시는 정점마다 뼈 가중치(float)를 읽는다.
//! * **애니메이션** — 슬롯(색·첨부), 뼈(회전·이동·크기·`flipX`·`flipY`), IK, FFD(deform),
//!   그리기 순서, 이벤트. (3.x의 Transform/Path 제약 타임라인은 없다.)
//! * **커브** — 키마다 1바이트(0=선형, 1=계단, 2=베지어)이고 베지어는 **채널 수와 무관하게
//!   4 float** 하나다(3.6도 같다. 4.x만 채널마다 4 float).
//!
//! # 이식 범위
//!
//! 화면에 그리는 데 필요한 만큼만 모델([`super::SkeletonData`])에 담는다. 읽기만 하고
//! 적용하지 않는 타임라인(IK·FFD·`flipX`/`flipY`)은 바이트를 정확히 건너뛴다 — 건너뛰기만
//! 틀려도 뒤의 모든 데이터가 어긋나므로, 그 배치는 원본과 같게 유지한다.
//!
//! 합성 픽스처로만 검증한다(로컬 실데이터에 2.x `.skel` 표본이 없다 — 4.1만 있다).

use super::{
    AnimationData, Attachment, AttachmentKey, BlendMode, BoneData, BoneKey, BoneTimelineKind,
    ColorKey, Curve, MeshAttachment, RegionAttachment, SkeletonData, Skin, SlotData, SpineError,
    Timeline,
};

/// 바이너리를 읽어 스켈레톤 데이터를 만든다(2.x 전용).
///
/// # Errors
///
/// 형식 오류·미지원 버전이면 [`SpineError`]를 돌려준다.
pub fn read(bytes: &[u8]) -> Result<SkeletonData, SpineError> {
    let mut reader = Reader::new(bytes);
    let _hash = reader.read_string()?.unwrap_or_default();
    let version = reader.read_string()?.unwrap_or_default();
    let mut parts = version.split('.');
    let major = parts.next().and_then(|part| part.parse::<i32>().ok());
    if major != Some(2) {
        return Err(SpineError::UnsupportedVersion(format!(
            "{version} (2.x 바이너리 판독기는 2.x만 읽는다)"
        )));
    }
    let mut data = SkeletonData {
        version,
        fps: 30.0,
        ..SkeletonData::default()
    };
    data.width = reader.read_f32()?;
    data.height = reader.read_f32()?;
    let nonessential = reader.read_bool()?;
    if nonessential {
        // 2.x에는 fps가 없고 imagesPath만 있다(3.x와 다르다).
        let _images = reader.read_string()?;
    }

    // 뼈.
    let bone_count = reader.read_varint()?.max(0);
    for _ in 0..bone_count {
        let name = reader
            .read_string()?
            .ok_or_else(|| SpineError::Binary("뼈 이름이 없다".to_owned()))?;
        let parent = match reader.read_varint()?.max(0) {
            0 => None,
            index => Some((index - 1) as usize),
        };
        let x = reader.read_f32()?;
        let y = reader.read_f32()?;
        let scale_x = reader.read_f32()?;
        let scale_y = reader.read_f32()?;
        let rotation = reader.read_f32()?;
        let length = reader.read_f32()?;
        // `flipX`·`flipY`·`inheritScale`·`inheritRotation` — 2.x는 불리언 4개다.
        let _flip_x = reader.read_bool()?;
        let _flip_y = reader.read_bool()?;
        let _inherit_scale = reader.read_bool()?;
        let _inherit_rotation = reader.read_bool()?;
        if nonessential {
            reader.read_i32()?;
        }
        data.bones.push(BoneData {
            name,
            parent,
            rotation,
            x,
            y,
            scale_x,
            scale_y,
            shear_x: 0.0,
            shear_y: 0.0,
            length,
            transform: super::TransformMode::Normal,
        });
    }

    // IK 제약 — (이름, 뼈 개수·목록, 대상, mix, bendDirection). `order`가 없다.
    let ik_count = reader.read_varint()?.max(0);
    for _ in 0..ik_count {
        reader.read_string()?;
        let bones = reader.read_varint()?.max(0);
        for _ in 0..bones {
            reader.read_varint()?;
        }
        reader.read_varint()?;
        reader.read_f32()?;
        reader.read_i8()?;
    }

    // 슬롯.
    let slot_count = reader.read_varint()?.max(0);
    for _ in 0..slot_count {
        let name = reader
            .read_string()?
            .ok_or_else(|| SpineError::Binary("슬롯 이름이 없다".to_owned()))?;
        let bone = reader.read_varint()?.max(0) as usize;
        let color = reader.read_color()?;
        let attachment = reader.read_string()?;
        let additive = reader.read_bool()?;
        data.slots.push(SlotData {
            name,
            bone,
            attachment,
            color,
            dark: [0.0; 4],
            blend: if additive {
                BlendMode::Additive
            } else {
                BlendMode::Normal
            },
        });
    }

    // 기본 스킨, 이름 스킨.
    if let Some(skin) = reader.read_skin("default", nonessential)? {
        data.default_skin = skin;
    }
    let skin_count = reader.read_varint()?.max(0);
    for _ in 0..skin_count {
        let name = reader
            .read_string()?
            .ok_or_else(|| SpineError::Binary("스킨 이름이 없다".to_owned()))?;
        let skin = reader.read_skin(&name, nonessential)?;
        if let Some(skin) = skin {
            data.skins.insert(skin.name.clone(), skin);
        }
    }

    // 이벤트 정의 — (이름, intValue varint-, floatValue, 문자열).
    let event_count = reader.read_varint()?.max(0);
    for _ in 0..event_count {
        reader.read_string()?;
        reader.read_varint_signed()?;
        reader.read_f32()?;
        reader.read_string()?;
    }

    // 애니메이션.
    let animation_count = reader.read_varint()?.max(0);
    for _ in 0..animation_count {
        let name = reader
            .read_string()?
            .ok_or_else(|| SpineError::Binary("애니메이션 이름이 없다".to_owned()))?;
        let animation = reader.read_animation(&name)?;
        data.animations.insert(name, animation);
    }
    if reader.position != bytes.len() {
        data.warnings.push(format!(
            "바이너리 뒤에 {}바이트가 남았다",
            bytes.len().saturating_sub(reader.position)
        ));
    }
    Ok(data)
}

/// 2.1 슬롯 타임라인 종류(`SkeletonBinary`의 `TIMELINE_COLOR`·`TIMELINE_ATTACHMENT`).
///
/// 3.6의 0·1과 다르다 — 2.1은 뼈(0·1·2·5·6)와 슬롯(3·4)이 한 값 공간을 쓴다.
const SLOT_ATTACHMENT: u8 = 3;
const SLOT_COLOR: u8 = 4;
/// 2.1 뼈 타임라인 종류(SCALE 0, ROTATE 1, TRANSLATE 2, FLIPX 5, FLIPY 6).
const BONE_SCALE: u8 = 0;
const BONE_ROTATE: u8 = 1;
const BONE_TRANSLATE: u8 = 2;
const BONE_FLIP_X: u8 = 5;
const BONE_FLIP_Y: u8 = 6;
/// 2.1 첨부 종류.
const ATTACHMENT_REGION: u8 = 0;
const ATTACHMENT_BOUNDING_BOX: u8 = 1;
const ATTACHMENT_MESH: u8 = 2;
const ATTACHMENT_SKINNED_MESH: u8 = 3;

/// 정수·실수 판독기(빅엔디언).
struct Reader<'a> {
    bytes: &'a [u8],
    position: usize,
}

impl<'a> Reader<'a> {
    fn new(bytes: &'a [u8]) -> Self {
        Self { bytes, position: 0 }
    }

    fn need(&self, count: usize) -> Result<(), SpineError> {
        if self.bytes.len().saturating_sub(self.position) < count {
            return Err(SpineError::Binary(format!(
                "바이너리가 {}바이트에서 끝났다(위치 {}, 필요 {count}바이트)",
                self.bytes.len(),
                self.position
            )));
        }
        Ok(())
    }

    /// 남은 바이트로 만들 수 있는 원소 수 상한(손상된 개수로 큰 `Vec`을 잡지 않게).
    fn remaining_capacity(&self, bytes_each: usize) -> usize {
        let each = bytes_each.max(1);
        self.bytes
            .len()
            .saturating_sub(self.position)
            .checked_div(each)
            .unwrap_or(0)
    }

    fn read_u8(&mut self) -> Result<u8, SpineError> {
        self.need(1)?;
        let value = self.bytes[self.position];
        self.position += 1;
        Ok(value)
    }

    fn read_i8(&mut self) -> Result<i8, SpineError> {
        Ok(self.read_u8()? as i8)
    }

    fn read_bool(&mut self) -> Result<bool, SpineError> {
        Ok(self.read_u8()? != 0)
    }

    /// 고정 4바이트 정수(원본 `ReadInt(Stream)` — 색·해시에 쓴다).
    fn read_i32(&mut self) -> Result<i32, SpineError> {
        self.need(4)?;
        let value = i32::from_be_bytes([
            self.bytes[self.position],
            self.bytes[self.position + 1],
            self.bytes[self.position + 2],
            self.bytes[self.position + 3],
        ]);
        self.position += 4;
        Ok(value)
    }

    fn read_f32(&mut self) -> Result<f32, SpineError> {
        Ok(f32::from_bits(self.read_i32()? as u32))
    }

    /// `varint+`.
    fn read_varint(&mut self) -> Result<i32, SpineError> {
        let mut byte = self.read_u8()?;
        let mut result = u32::from(byte & 0x7f);
        if byte & 0x80 != 0 {
            byte = self.read_u8()?;
            result |= u32::from(byte & 0x7f) << 7;
            if byte & 0x80 != 0 {
                byte = self.read_u8()?;
                result |= u32::from(byte & 0x7f) << 14;
                if byte & 0x80 != 0 {
                    byte = self.read_u8()?;
                    result |= u32::from(byte & 0x7f) << 21;
                    if byte & 0x80 != 0 {
                        byte = self.read_u8()?;
                        result |= u32::from(byte & 0x7f) << 28;
                    }
                }
            }
        }
        Ok(result as i32)
    }

    /// `varint-`(부호 최적화 — 원본 `ReadInt(input, false)`).
    fn read_varint_signed(&mut self) -> Result<i32, SpineError> {
        let value = u32::try_from(self.read_varint()?).unwrap_or(0);
        Ok(((value >> 1) as i32) ^ -((value & 1) as i32))
    }

    /// 문자열 — 길이 접두, 0=null, 1=빈 문자열.
    fn read_string(&mut self) -> Result<Option<String>, SpineError> {
        let count = self.read_varint()?;
        match count {
            0 => Ok(None),
            1 => Ok(Some(String::new())),
            count if count > 1 => {
                let length = (count - 1) as usize;
                self.need(length)?;
                let text =
                    String::from_utf8_lossy(&self.bytes[self.position..self.position + length])
                        .into_owned();
                self.position += length;
                Ok(Some(text))
            }
            count => Err(SpineError::Binary(format!("문자열 길이가 음수다: {count}"))),
        }
    }

    /// 색 4바이트(r,g,b,a 순서 — 원본은 색 int를 이 순서로 쓴다).
    fn read_color(&mut self) -> Result<[f32; 4], SpineError> {
        let r = self.read_u8()?;
        let g = self.read_u8()?;
        let b = self.read_u8()?;
        let a = self.read_u8()?;
        Ok([
            f32::from(r) / 255.0,
            f32::from(g) / 255.0,
            f32::from(b) / 255.0,
            f32::from(a) / 255.0,
        ])
    }

    /// `ReadFloatArray` — 개수(varint+) 뒤에 float들.
    fn read_floats(&mut self) -> Result<Vec<f32>, SpineError> {
        let count = self.read_varint()?.max(0);
        let mut values = Vec::with_capacity((count as usize).min(self.remaining_capacity(4)));
        for _ in 0..count {
            values.push(self.read_f32()?);
        }
        Ok(values)
    }

    /// `ReadShortArray` — 개수(varint+) 뒤에 빅엔디언 2바이트들.
    fn read_shorts(&mut self) -> Result<Vec<u16>, SpineError> {
        let count = self.read_varint()?.max(0);
        let mut values = Vec::with_capacity((count as usize).min(self.remaining_capacity(2)));
        for _ in 0..count {
            let high = self.read_u8()?;
            let low = self.read_u8()?;
            values.push((u16::from(high) << 8) | u16::from(low));
        }
        Ok(values)
    }

    /// `ReadIntArray` — 개수(varint+) 뒤에 varint+들.
    fn read_ints(&mut self) -> Result<Vec<i32>, SpineError> {
        let count = self.read_varint()?.max(0);
        let mut values = Vec::with_capacity((count as usize).min(self.remaining_capacity(1)));
        for _ in 0..count {
            values.push(self.read_varint()?);
        }
        Ok(values)
    }

    /// 커브 하나 — 종류 1바이트, 베지어는 **채널 수와 무관하게 4 float**.
    fn read_curve(&mut self) -> Result<Curve, SpineError> {
        match self.read_u8()? {
            1 => Ok(Curve::Stepped),
            2 => Ok(Curve::Bezier([
                self.read_f32()?,
                self.read_f32()?,
                self.read_f32()?,
                self.read_f32()?,
            ])),
            _ => Ok(Curve::Linear),
        }
    }

    /// 스킨 — 슬롯 수(varint+)가 0이면 없다.
    fn read_skin(&mut self, name: &str, nonessential: bool) -> Result<Option<Skin>, SpineError> {
        let slot_count = self.read_varint()?.max(0);
        if slot_count == 0 {
            return Ok(None);
        }
        let mut skin = Skin {
            name: name.to_owned(),
            ..Skin::default()
        };
        for _ in 0..slot_count {
            let slot_index = self.read_varint()?.max(0) as usize;
            let attachment_count = self.read_varint()?.max(0);
            for _ in 0..attachment_count {
                let attachment_name = self
                    .read_string()?
                    .ok_or_else(|| SpineError::Binary("첨부 이름이 없다".to_owned()))?;
                let attachment = self.read_attachment(&attachment_name, nonessential)?;
                skin.attachments
                    .insert((slot_index, attachment_name), attachment);
            }
        }
        Ok(Some(skin))
    }

    fn read_attachment(
        &mut self,
        attachment_name: &str,
        nonessential: bool,
    ) -> Result<Attachment, SpineError> {
        let name = self
            .read_string()?
            .unwrap_or_else(|| attachment_name.to_owned());
        let kind = self.read_u8()?;
        match kind {
            ATTACHMENT_REGION => {
                let path = self.read_string()?.unwrap_or_else(|| name.clone());
                let x = self.read_f32()?;
                let y = self.read_f32()?;
                let scale_x = self.read_f32()?;
                let scale_y = self.read_f32()?;
                let rotation = self.read_f32()?;
                let width = self.read_f32()?;
                let height = self.read_f32()?;
                let _color = self.read_color()?;
                Ok(Attachment::Region(RegionAttachment {
                    path,
                    x,
                    y,
                    rotation,
                    scale_x,
                    scale_y,
                    width,
                    height,
                }))
            }
            ATTACHMENT_BOUNDING_BOX => {
                // 2.x 바운딩박스는 가중치 플래그 없이 float 배열 하나다.
                let _vertices = self.read_floats()?;
                Ok(Attachment::BoundingBox)
            }
            ATTACHMENT_MESH => {
                let path = self.read_string()?.unwrap_or_else(|| name.clone());
                let uvs = self.read_floats()?;
                let triangles = self.read_shorts()?;
                let vertices = self.read_floats()?;
                let _color = self.read_color()?;
                let _hull = self.read_varint()?;
                let mut bounds = [0.0; 4];
                if nonessential {
                    let _edges = self.read_ints()?;
                    bounds[2] = self.read_f32()?;
                    bounds[3] = self.read_f32()?;
                }
                Ok(Attachment::Mesh(MeshAttachment {
                    path,
                    vertices,
                    uvs,
                    triangles,
                    bounds,
                }))
            }
            ATTACHMENT_SKINNED_MESH => {
                let path = self.read_string()?.unwrap_or_else(|| name.clone());
                let uvs = self.read_floats()?;
                let triangles = self.read_shorts()?;
                let vertex_count = self.read_varint()?.max(0);
                // 정점마다 (뼈 개수 float) + (뼈 인덱스·가중치 float 4개 × 개수).
                for _ in 0..vertex_count {
                    let bones = self.read_f32()? as i32;
                    if bones <= 0 {
                        continue;
                    }
                    let floats = bones
                        .checked_mul(4)
                        .ok_or_else(|| SpineError::Binary("뼈 가중치 개수가 넘쳤다".to_owned()))?;
                    for _ in 0..floats {
                        self.read_f32()?;
                    }
                }
                let _color = self.read_color()?;
                let _hull = self.read_varint()?;
                let mut bounds = [0.0; 4];
                if nonessential {
                    let _edges = self.read_ints()?;
                    bounds[2] = self.read_f32()?;
                    bounds[3] = self.read_f32()?;
                }
                // 가중치(스키닝)는 모델에 자리가 없다 — 그림 이름·UV·삼각형만 남긴다.
                Ok(Attachment::Mesh(MeshAttachment {
                    path,
                    vertices: Vec::new(),
                    uvs,
                    triangles,
                    bounds,
                }))
            }
            other => Err(SpineError::Binary(format!(
                "모르는 첨부 종류 {other}({name})"
            ))),
        }
    }

    fn read_animation(&mut self, name: &str) -> Result<AnimationData, SpineError> {
        let mut animation = AnimationData {
            name: name.to_owned(),
            duration: 0.0,
            timelines: Vec::new(),
        };
        let mut duration = 0.0_f32;

        // 슬롯 타임라인 — 색(0), 첨부(1).
        let slot_timelines = self.read_varint()?.max(0);
        for _ in 0..slot_timelines {
            let slot = self.read_varint()?.max(0) as usize;
            let kinds = self.read_varint()?.max(0);
            for _ in 0..kinds {
                let kind = self.read_u8()?;
                let frame_count = self.read_varint()?.max(0);
                match kind {
                    SLOT_COLOR => {
                        let keys = self.read_color_keys(frame_count)?;
                        if let Some(last) = keys.last() {
                            duration = duration.max(last.time);
                        }
                        animation.timelines.push(Timeline::Color { slot, keys });
                    }
                    SLOT_ATTACHMENT => {
                        let mut keys = Vec::with_capacity(
                            (frame_count as usize).min(self.remaining_capacity(5)),
                        );
                        for _ in 0..frame_count {
                            keys.push(AttachmentKey {
                                time: self.read_f32()?,
                                name: self.read_string()?,
                            });
                        }
                        if let Some(last) = keys.last() {
                            duration = duration.max(last.time);
                        }
                        animation
                            .timelines
                            .push(Timeline::Attachment { slot, keys });
                    }
                    other => {
                        return Err(SpineError::Binary(format!("모르는 슬롯 타임라인 {other}")));
                    }
                }
            }
        }

        // 뼈 타임라인 — 회전(0), 이동(1), 크기(2), flipX(3), flipY(4).
        let bone_timelines = self.read_varint()?.max(0);
        for _ in 0..bone_timelines {
            let bone = self.read_varint()?.max(0) as usize;
            let kinds = self.read_varint()?.max(0);
            for _ in 0..kinds {
                let kind = self.read_u8()?;
                let frame_count = self.read_varint()?.max(0);
                match kind {
                    BONE_ROTATE | BONE_TRANSLATE | BONE_SCALE => {
                        let timeline_kind = match kind {
                            BONE_ROTATE => BoneTimelineKind::Rotate,
                            BONE_TRANSLATE => BoneTimelineKind::Translate,
                            _ => BoneTimelineKind::Scale,
                        };
                        let channels = if kind == BONE_ROTATE { 1 } else { 2 };
                        let keys = self.read_bone_keys(frame_count, channels)?;
                        if let Some(last) = keys.last() {
                            duration = duration.max(last.time);
                        }
                        animation.timelines.push(Timeline::Bone {
                            bone,
                            kind: timeline_kind,
                            keys,
                        });
                    }
                    BONE_FLIP_X | BONE_FLIP_Y => {
                        // 2.x의 뒤집기 타임라인은 (시각, 불리언)이고 커브가 없다.
                        for _ in 0..frame_count {
                            let time = self.read_f32()?;
                            let _flip = self.read_bool()?;
                            duration = duration.max(time);
                        }
                    }
                    other => {
                        return Err(SpineError::Binary(format!("모르는 뼈 타임라인 {other}")));
                    }
                }
            }
        }

        // IK 제약 타임라인 — (시각, mix, bendDirection) + 커브.
        let ik = self.read_varint()?.max(0);
        for _ in 0..ik {
            let _index = self.read_varint()?;
            let frames = self.read_varint()?.max(0);
            for frame in 0..frames {
                duration = duration.max(self.read_f32()?);
                let _mix = self.read_f32()?;
                let _bend = self.read_i8()?;
                if frame + 1 < frames {
                    self.read_curve()?;
                }
            }
        }

        // FFD(deform) 타임라인 — (스킨, 슬롯, 첨부) × 프레임(시각, 바뀐 정점 구간).
        let ffd = self.read_varint()?.max(0);
        for _ in 0..ffd {
            let _skin = self.read_varint()?;
            let slots = self.read_varint()?.max(0);
            for _ in 0..slots {
                let _slot = self.read_varint()?;
                let attachments = self.read_varint()?.max(0);
                for _ in 0..attachments {
                    let _attachment = self.read_string()?;
                    let frames = self.read_varint()?.max(0);
                    for frame in 0..frames {
                        duration = duration.max(self.read_f32()?);
                        let end = self.read_varint()?.max(0);
                        if end > 0 {
                            let _start = self.read_varint()?.max(0);
                            for _ in 0..end {
                                self.read_f32()?;
                            }
                        }
                        if frame + 1 < frames {
                            self.read_curve()?;
                        }
                    }
                }
            }
        }

        // 그리기 순서 — 프레임마다 (바뀐 슬롯 수, 슬롯·오프셋 쌍들) 뒤에 시각이 온다.
        let draw_order_count = self.read_varint()?.max(0);
        if draw_order_count > 0 {
            let mut keys =
                Vec::with_capacity((draw_order_count as usize).min(self.remaining_capacity(4)));
            for _ in 0..draw_order_count {
                let offset_count = self.read_varint()?.max(0);
                let mut offsets =
                    Vec::with_capacity((offset_count as usize).min(self.remaining_capacity(2)));
                for _ in 0..offset_count {
                    let slot = self.read_varint()?.max(0) as usize;
                    let offset = self.read_varint()?;
                    offsets.push((slot, offset));
                }
                let time = self.read_f32()?;
                duration = duration.max(time);
                keys.push((time, offsets));
            }
            animation.timelines.push(Timeline::DrawOrder { keys });
        }

        // 이벤트 타임라인 — (시각, 이벤트, intValue, floatValue, [문자열]).
        let event_count = self.read_varint()?.max(0);
        for _ in 0..event_count {
            duration = duration.max(self.read_f32()?);
            let _index = self.read_varint()?;
            let _int_value = self.read_varint_signed()?;
            let _float_value = self.read_f32()?;
            if self.read_bool()? {
                self.read_string()?;
            }
        }

        animation.duration = duration;
        Ok(animation)
    }

    /// 뼈 키 — 프레임마다 (시각, 값) 뒤에 커브(마지막 키는 없다).
    fn read_bone_keys(
        &mut self,
        frame_count: i32,
        channels: usize,
    ) -> Result<Vec<BoneKey>, SpineError> {
        if frame_count <= 0 {
            return Ok(Vec::new());
        }
        let mut keys: Vec<BoneKey> =
            Vec::with_capacity((frame_count as usize).min(self.remaining_capacity(4)));
        for frame in 0..frame_count {
            let time = self.read_f32()?;
            let x = self.read_f32()?;
            let y = if channels > 1 { self.read_f32()? } else { 0.0 };
            let curve = if frame + 1 < frame_count {
                self.read_curve()?
            } else {
                Curve::Linear
            };
            keys.push(BoneKey {
                time,
                values: [x, y],
                curve,
            });
        }
        Ok(keys)
    }

    /// 색 키 — 프레임마다 (시각, 색) 뒤에 커브(마지막 키는 없다).
    fn read_color_keys(&mut self, frame_count: i32) -> Result<Vec<ColorKey>, SpineError> {
        if frame_count <= 0 {
            return Ok(Vec::new());
        }
        let mut keys: Vec<ColorKey> =
            Vec::with_capacity((frame_count as usize).min(self.remaining_capacity(5)));
        for frame in 0..frame_count {
            let time = self.read_f32()?;
            let color = self.read_color()?;
            let curve = if frame + 1 < frame_count {
                self.read_curve()?
            } else {
                Curve::Linear
            };
            keys.push(ColorKey { time, color, curve });
        }
        Ok(keys)
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
mod tests {
    use super::{Attachment, read};

    /// 바이너리 작성기 — 공식 2.1 `SkeletonBinary`의 쓰기 순서를 그대로 흉내 낸다.
    struct Writer(Vec<u8>);

    impl Writer {
        fn new() -> Self {
            Self(Vec::new())
        }
        fn string(&mut self, text: &str) -> &mut Self {
            self.varint(text.len() as i32 + 1);
            self.0.extend_from_slice(text.as_bytes());
            self
        }
        fn varint(&mut self, value: i32) -> &mut Self {
            let mut value = value as u32;
            loop {
                if value > 0x7f {
                    self.0.push(((value & 0x7f) | 0x80) as u8);
                    value >>= 7;
                } else {
                    self.0.push(value as u8);
                    break;
                }
            }
            self
        }
        fn color(&mut self, r: u8, g: u8, b: u8, a: u8) -> &mut Self {
            self.0.extend_from_slice(&[r, g, b, a]);
            self
        }
        fn f32(&mut self, value: f32) -> &mut Self {
            self.0.extend_from_slice(&value.to_bits().to_be_bytes());
            self
        }
        fn bool(&mut self, value: bool) -> &mut Self {
            self.0.push(u8::from(value));
            self
        }
        fn byte(&mut self, value: u8) -> &mut Self {
            self.0.push(value);
            self
        }
    }

    /// 2.1 바이너리: 뼈 1·IK 1·슬롯 1·리전+메시 첨부·회전 타임라인(베지어).
    fn sample() -> Vec<u8> {
        let mut w = Writer::new();
        w.string("hash-1").string("2.1.27");
        w.f32(100.0).f32(50.0);
        w.bool(false); // nonessential
        // 뼈 1.
        w.varint(1);
        w.string("root");
        w.varint(0); // 부모 없음
        for value in [0.0_f32, 0.0, 1.0, 1.0, 0.0, 0.0] {
            w.f32(value); // x, y, scaleX, scaleY, rotation, length
        }
        w.bool(false).bool(false).bool(true).bool(true);
        // IK 1 (order 없음).
        w.varint(1);
        w.string("ik");
        w.varint(1);
        w.varint(0);
        w.varint(0);
        w.f32(1.0);
        w.byte(1);
        // 슬롯 1 (색 int, additiveBlending).
        w.varint(1);
        w.string("slot");
        w.varint(0);
        w.color(255, 255, 255, 255);
        w.string("img");
        w.bool(false);
        // 기본 스킨 — 리전 1 + 메시 1.
        w.varint(1);
        w.varint(0);
        w.varint(2);
        w.string("img");
        w.varint(0); // 자체 이름 없음
        w.byte(0); // region
        w.string("img");
        for value in [1.0_f32, 2.0, 1.0, 1.0, 0.0, 32.0, 16.0] {
            w.f32(value); // x, y, scaleX, scaleY, rotation, width, height
        }
        w.color(255, 255, 255, 255);
        w.string("mesh");
        w.varint(0);
        w.byte(2); // mesh
        w.string("mesh");
        w.varint(6); // UV 3개
        for value in [0.0_f32, 1.0, 2.0, 3.0, 4.0, 5.0] {
            w.f32(value);
        }
        w.varint(3); // 삼각형
        w.byte(0).byte(0);
        w.byte(0).byte(1);
        w.byte(1).byte(2);
        w.varint(6); // 정점 3개
        for value in [0.0_f32, 1.0, 2.0, 3.0, 4.0, 5.0] {
            w.f32(value);
        }
        w.color(255, 255, 255, 255);
        w.varint(0); // hullLength
        // 이름 스킨 없음.
        w.varint(0);
        // 이벤트 없음.
        w.varint(0);
        // 애니메이션 1.
        w.varint(1);
        w.string("idle");
        // 슬롯 타임라인: 색 2키(두 번째 키 앞에 베지어 4 float).
        w.varint(1);
        w.varint(0);
        w.varint(1);
        w.byte(4); // color(TIMELINE_COLOR)
        w.varint(2);
        w.f32(0.0);
        w.color(255, 255, 255, 255);
        w.byte(2); // 베지어(첫 키 뒤)
        for value in [0.1_f32, 0.2, 0.3, 0.4] {
            w.f32(value);
        }
        w.f32(1.0);
        w.color(0, 0, 0, 255);
        // 뼈 타임라인: 이동 2키(베지어) — 채널 2지만 커브는 4 float.
        w.varint(1);
        w.varint(0);
        w.varint(1);
        w.byte(2); // translate(TIMELINE_TRANSLATE)
        w.varint(2);
        w.f32(0.0);
        w.f32(10.0);
        w.f32(20.0);
        w.byte(2); // 첫 키 뒤 베지어
        for value in [0.0_f32, 0.0, 1.0, 1.0] {
            w.f32(value);
        }
        w.f32(1.0);
        w.f32(30.0);
        w.f32(40.0);
        // IK·FFD·drawOrder·event 없음.
        for _ in 0..4 {
            w.varint(0);
        }
        w.0
    }

    #[test]
    fn reads_spine_two_one_binary() {
        let data = read(&sample()).expect("2.1 binary");
        assert_eq!(data.version, "2.1.27");
        assert_eq!(data.bones.len(), 1);
        assert_eq!(data.bones[0].name, "root");
        assert_eq!(data.bones[0].length, 0.0);
        assert_eq!(data.slots.len(), 1);
        assert_eq!(data.slots[0].attachment.as_deref(), Some("img"));
        assert_eq!(data.width, 100.0);
        let region = data.attachment(None, 0, "img").expect("리전");
        match region {
            Attachment::Region(region) => {
                assert_eq!((region.width, region.height), (32.0, 16.0));
                assert_eq!((region.rotation, region.x, region.y), (0.0, 1.0, 2.0));
            }
            other => panic!("리전이 아니다: {other:?}"),
        }
        let mesh = data.attachment(None, 0, "mesh").expect("메시");
        match mesh {
            Attachment::Mesh(mesh) => {
                assert_eq!(mesh.triangles.len(), 3);
                assert_eq!(mesh.vertices.len(), 6);
            }
            other => panic!("메시가 아니다: {other:?}"),
        }
        let animation = data.animations.get("idle").expect("애니메이션");
        assert_eq!(animation.duration, 1.0);
        assert_eq!(animation.timelines.len(), 2);
        assert!(data.warnings.is_empty(), "{:?}", data.warnings);
    }

    #[test]
    fn curve_reads_four_floats_per_key_not_per_channel() {
        // 이동 타임라인의 베지어가 채널마다 4 float이면 뒤의 값이 어긋나 커브가 0.3 등으로 깨진다.
        let data = read(&sample()).expect("2.1 binary");
        let animation = data.animations.get("idle").expect("애니메이션");
        let bone = animation
            .timelines
            .iter()
            .find_map(|timeline| match timeline {
                super::Timeline::Bone { keys, .. } => Some(keys),
                _ => None,
            })
            .expect("뼈 타임라인");
        assert_eq!(bone.len(), 2);
        assert_eq!(bone[0].values, [10.0, 20.0]);
        assert_eq!(bone[1].values, [30.0, 40.0], "두 번째 키의 값");
        assert_eq!(bone[1].time, 1.0);
        assert_eq!(bone[0].curve, super::Curve::Bezier([0.0, 0.0, 1.0, 1.0]));
        let color = animation
            .timelines
            .iter()
            .find_map(|timeline| match timeline {
                super::Timeline::Color { keys, .. } => Some(keys),
                _ => None,
            })
            .expect("색 타임라인");
        assert_eq!(color[1].color, [0.0, 0.0, 0.0, 1.0]);
    }

    #[test]
    fn nonessential_skips_bone_color_and_mesh_extras() {
        let mut w = Writer::new();
        w.string("hash").string("2.1.8");
        w.f32(10.0).f32(10.0);
        w.bool(true); // nonessential
        w.string("images"); // 2.x는 fps 없이 경로만
        w.varint(1);
        w.string("root");
        w.varint(0);
        for value in [0.0_f32; 6] {
            w.f32(value);
        }
        w.bool(false).bool(false).bool(true).bool(true);
        w.color(9, 9, 9, 9); // 뼈 색(건너뛴다)
        w.varint(0); // IK
        w.varint(0); // 슬롯
        w.varint(1); // 기본 스킨 슬롯 1
        w.varint(0);
        w.varint(1);
        w.string("mesh");
        w.varint(0);
        w.byte(2); // mesh
        w.string("mesh");
        for _ in 0..2 {
            w.varint(0); // UV·정점 없음
        }
        w.varint(0); // 삼각형 없음
        w.varint(0); // 정점 없음
        w.color(255, 255, 255, 255);
        w.varint(0); // hull
        w.varint(0); // edges
        w.f32(64.0).f32(32.0); // width·height
        w.varint(0); // 이름 스킨
        w.varint(0); // 이벤트
        w.varint(0); // 애니메이션
        let data = read(&w.0).expect("nonessential 2.1 binary");
        assert_eq!(data.bones.len(), 1);
        assert_eq!(data.fps, 30.0);
        match data.attachment(None, 0, "mesh").expect("메시") {
            Attachment::Mesh(mesh) => {
                assert_eq!((mesh.bounds[2], mesh.bounds[3]), (64.0, 32.0));
            }
            other => panic!("메시가 아니다: {other:?}"),
        }
    }

    #[test]
    fn rejects_four_one_binary() {
        let mut w = Writer::new();
        w.string("hash").string("4.1.24");
        w.f32(0.0).f32(0.0);
        let error = read(&w.0).expect_err("4.x");
        assert!(matches!(error, super::SpineError::UnsupportedVersion(_)));
    }

    #[test]
    fn truncated_or_mutated_stream_is_an_error_not_a_panic() {
        let bytes = sample();
        for cut in 0..bytes.len() {
            let _ = read(&bytes[..cut]);
        }
        let mut state = 0x2545_f491_4f6c_dd1d_u64;
        for _ in 0..2_000 {
            let mut copy = bytes.clone();
            for _ in 0..4 {
                state ^= state << 13;
                state ^= state >> 7;
                state ^= state << 17;
                let index = (state as usize) % copy.len();
                copy[index] = (state >> 32) as u8;
            }
            let _ = read(&copy);
        }
    }
}
