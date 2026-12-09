//! 스파인 2.x 바이너리(`*.skel`) 판독 (ANI-03).
//!
//! 2.x 바이너리는 4.x와 레이아웃이 다르다(원본 WzComparerR2가 쓰는 `Spine.V2.SkeletonBinary`,
//! 공식 런타임 3.6 이전의 2.x 계열):
//!
//! * 헤더 — `hash`(문자열), `version`(문자열), `width`·`height`(float)만 있다.
//!   `x`·`y`·`referenceScale`은 4.x에 추가된 것이고 2.x에는 없다.
//! * `nonessential` 뒤에 `fps`·`images`(문자열)를 건너뛴다(오디오 경로는 4.x).
//! * **문자열 표가 없다** — 모든 문자열은 길이 접두(`varint+`, 0=null)로 인라인이다.
//!   `readStringRef`도 4.x와 달리 문자열 표가 아니라 **전체 문자열**을 읽는다.
//! * 뼈는 `rotation·x·y·scaleX·scaleY·shearX·shearY·length·transformMode`(color는
//!   nonessential일 때 varint가 아니라 `readInt` 4바이트가 아닌 **색 4바이트**)다.
//! * 슬롯은 `color`(4바이트)·`darkColor`(알파 1바이트 + r,g,b 1바이트씩 — 4.x의 `int32`와
//!   다르다)·`attachmentName`·`blendMode`다.
//! * 첨부 종류는 5개(Region 0, BoundingBox 1, Mesh 2, LinkedMesh 3, Path 4)다 — Point·
//!   Clipping은 3.x부터다.
//! * 애니메이션 타임라인 — 슬롯(ATTACHMENT 0, COLOR 1), 뼈(ROTATE 0, TRANSLATE 1, SCALE 2,
//!   SHEAR 3), IK, Transform(5 혼합값), Path(POSITION/SPACING/MIX), Deform, DrawOrder,
//!   Event. 커브는 뒤에 오는 키마다 1바이트(STEPPED) 또는 4 float(베지어)다.
//!
//! 근거: `spine-c 3.6 branch`(2.x 형식을 마지막으로 읽는 C 런타임) `SkeletonBinary.c`의
//! `spSkeletonBinary_readSkeletonData`·`_spSkeletonBinary_readAnimation` — 원본
//! WzComparerR2의 `Spine.V2`와 같은 레이아웃이다. 실제 파일이 없어 표본은 합성 픽스처로만
//! 검증한다(진단 경고를 warnings에 남긴다).

use super::{
    AnimationData, Attachment, AttachmentKey, BlendMode, BoneData, BoneKey, BoneTimelineKind,
    ColorKey, Curve, MeshAttachment, RegionAttachment, SkeletonData, Skin, SlotData, SpineError,
    Timeline, TransformMode,
};

/// 바이너리를 읽어 스켈레톤 데이터를 만든다(2.x 전용).
///
/// # Errors
///
/// 형식 오류·미지원 버전이면 [`SpineError`]를 돌려준다.
pub fn read(bytes: &[u8]) -> Result<SkeletonData, SpineError> {
    let mut reader = Reader::new(bytes);
    let hash = reader.read_string()?.unwrap_or_default();
    let _ = hash;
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
        ..SkeletonData::default()
    };
    data.width = reader.read_f32()?;
    data.height = reader.read_f32()?;
    let nonessential = reader.read_bool()?;
    if nonessential {
        data.fps = reader.read_f32()?;
        let _images = reader.read_string()?;
    } else {
        data.fps = 30.0;
    }

    // 뼈.
    let bone_count = reader.read_varint()?.max(0);
    for index in 0..bone_count {
        let name = reader
            .read_string()?
            .ok_or_else(|| SpineError::Binary("뼈 이름이 없다".to_owned()))?;
        let parent = if index == 0 {
            None
        } else {
            Some(reader.read_varint()?.max(0) as usize)
        };
        data.bones.push(BoneData {
            name,
            parent,
            rotation: reader.read_f32()?,
            x: reader.read_f32()?,
            y: reader.read_f32()?,
            scale_x: reader.read_f32()?,
            scale_y: reader.read_f32()?,
            shear_x: reader.read_f32()?,
            shear_y: reader.read_f32()?,
            length: reader.read_f32()?,
            transform: TransformMode::from_code(reader.read_varint()?),
        });
        if nonessential {
            reader.read_i32()?;
        }
    }

    // 슬롯.
    let slot_count = reader.read_varint()?.max(0);
    for _ in 0..slot_count {
        let name = reader
            .read_string()?
            .ok_or_else(|| SpineError::Binary("슬롯 이름이 없다".to_owned()))?;
        let bone = reader.read_varint()?.max(0) as usize;
        let color = reader.read_color()?;
        // 2.x의 어두운 색은 (a, r, g, b) 4바이트다. 모두 0xff면 어둡지 않다.
        let dark_a = reader.read_u8()?;
        let dark_r = reader.read_u8()?;
        let dark_g = reader.read_u8()?;
        let dark_b = reader.read_u8()?;
        let dark = if dark_a == 0xff && dark_r == 0xff && dark_g == 0xff && dark_b == 0xff {
            [0.0, 0.0, 0.0, 0.0]
        } else {
            [
                f32::from(dark_r) / 255.0,
                f32::from(dark_g) / 255.0,
                f32::from(dark_b) / 255.0,
                f32::from(dark_a) / 255.0,
            ]
        };
        let attachment = reader.read_string()?;
        let blend = BlendMode::from_code(reader.read_varint()?);
        data.slots.push(SlotData {
            name,
            bone,
            attachment,
            color,
            dark,
            blend,
        });
    }

    // IK 제약 — 2.x는 (이름, 순서, 뼈들, 대상 뼈, mix, bendDirection)이다.
    let ik_count = reader.read_varint()?.max(0);
    for _ in 0..ik_count {
        reader.read_string()?;
        reader.read_varint()?;
        let bones = reader.read_varint()?.max(0);
        for _ in 0..bones {
            reader.read_varint()?;
        }
        reader.read_varint()?;
        reader.read_f32()?;
        reader.read_i8()?;
    }

    // Transform 제약 — 2.x는 플래그가 아니라 10개 값을 모두 읽는다
    // (local·relative bool + offset 5개 + mix 4개).
    let transform_count = reader.read_varint()?.max(0);
    for _ in 0..transform_count {
        reader.read_string()?;
        reader.read_varint()?;
        let bones = reader.read_varint()?.max(0);
        for _ in 0..bones {
            reader.read_varint()?;
        }
        reader.read_varint()?;
        let _local = reader.read_bool()?;
        let _relative = reader.read_bool()?;
        for _ in 0..5 {
            reader.read_f32()?;
        }
        for _ in 0..4 {
            reader.read_f32()?;
        }
    }

    // Path 제약 — (이름, 순서, 뼈들, 대상 슬롯, 모드 3개, offsetRotation, position,
    // spacing, rotateMix, translateMix).
    let path_count = reader.read_varint()?.max(0);
    for _ in 0..path_count {
        reader.read_string()?;
        reader.read_varint()?;
        let bones = reader.read_varint()?.max(0);
        for _ in 0..bones {
            reader.read_varint()?;
        }
        reader.read_varint()?;
        reader.read_varint()?;
        reader.read_varint()?;
        reader.read_varint()?;
        reader.read_f32()?;
        reader.read_f32()?;
        reader.read_f32()?;
        reader.read_f32()?;
        reader.read_f32()?;
    }

    // 기본 스킨.
    if let Some(skin) = reader.read_default_skin()? {
        data.default_skin = skin;
    }
    // 이름 스킨 — 2.x는 이름을 **문자열**로 읽는다(stringRef가 아니다).
    let skin_count = reader.read_varint()?.max(0);
    for _ in 0..skin_count {
        let name = reader
            .read_string()?
            .ok_or_else(|| SpineError::Binary("스킨 이름이 없다".to_owned()))?;
        let skin = reader.read_skin_body(&name)?;
        if skin.name == "default" {
            data.default_skin = skin.clone();
        }
        data.skins.insert(skin.name.clone(), skin);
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

/// 2.x 슬롯 타임라인 종류.
const SLOT_ATTACHMENT: u8 = 0;
const SLOT_COLOR: u8 = 1;
/// 뼈 타임라인 종류.
const BONE_ROTATE: u8 = 0;
const BONE_TRANSLATE: u8 = 1;
const BONE_SCALE: u8 = 2;
const BONE_SHEAR: u8 = 3;

/// 정수·실수 판독기(빅엔디언 — 2.x도 빅엔디언이다).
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

    #[allow(dead_code)]
    fn read_i16(&mut self) -> Result<i16, SpineError> {
        self.need(2)?;
        let value = i16::from_be_bytes([self.bytes[self.position], self.bytes[self.position + 1]]);
        self.position += 2;
        Ok(value)
    }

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

    /// `varint-`(부호 최적화).
    fn read_varint_signed(&mut self) -> Result<i32, SpineError> {
        let value = u32::try_from(self.read_varint()?).unwrap_or(0);
        Ok(((value >> 1) as i32) ^ -((value & 1) as i32))
    }

    /// 문자열 — 길이 접_prefix, 0=null.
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

    /// 색 4바이트(r,g,b,a 순서).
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

    /// 기본 스킨 — 슬롯 수를 읽고 0이면 없다. 몸통은 [`Self::read_skin_body`]가 읽는다
    /// (원본 `readSkin`의 `default` 분기와 같다 — 슬롯 수를 한 번만 읽으려고 여기서 판정한다).
    fn read_default_skin(&mut self) -> Result<Option<Skin>, SpineError> {
        let peek = self.position;
        let slot_count = self.read_varint()?.max(0);
        if slot_count == 0 {
            return Ok(None);
        }
        self.position = peek;
        self.read_skin_body("default").map(Some)
    }

    /// 스킨 몸통(슬롯 수 이후).
    fn read_skin_body(&mut self, name: &str) -> Result<Skin, SpineError> {
        let slot_count = self.read_varint()?.max(0);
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
                let attachment = self.read_attachment(&attachment_name)?;
                skin.attachments
                    .insert((slot_index, attachment_name), attachment);
            }
        }
        Ok(skin)
    }

    fn read_attachment(&mut self, attachment_name: &str) -> Result<Attachment, SpineError> {
        let name = self
            .read_string()?
            .unwrap_or_else(|| attachment_name.to_owned());
        let kind = self.read_u8()?;
        match kind {
            0 => {
                let path = self.read_string()?.unwrap_or_else(|| name.clone());
                let rotation = self.read_f32()?;
                let x = self.read_f32()?;
                let y = self.read_f32()?;
                let scale_x = self.read_f32()?;
                let scale_y = self.read_f32()?;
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
            1 => {
                let vertex_count = self.read_varint()?.max(0);
                self.read_vertices(vertex_count)?;
                Ok(Attachment::BoundingBox)
            }
            2 => {
                let path = self.read_string()?.unwrap_or_else(|| name.clone());
                let _color = self.read_color()?;
                let vertex_count = self.read_varint()?.max(0);
                let uv_count = vertex_count
                    .checked_mul(2)
                    .ok_or_else(|| SpineError::Binary("메시 UV 개수가 넘쳤다".to_owned()))?;
                let uvs = self.read_floats(uv_count)?;
                let triangles = self.read_shorts()?;
                let vertices = self.read_vertices(vertex_count)?;
                let _hull = self.read_varint()?;
                Ok(Attachment::Mesh(MeshAttachment {
                    path,
                    vertices,
                    uvs,
                    triangles,
                    bounds: [0.0; 4],
                }))
            }
            3 => {
                let path = self.read_string()?.unwrap_or_else(|| name.clone());
                let _color = self.read_color()?;
                let _skin = self.read_string()?;
                let _parent = self.read_string()?;
                let _inherit_deform = self.read_bool()?;
                Ok(Attachment::LinkedMesh(RegionAttachment {
                    path,
                    ..RegionAttachment::default()
                }))
            }
            4 => {
                let _closed = self.read_bool()?;
                let _constant_speed = self.read_bool()?;
                let vertex_count = self.read_varint()?.max(0);
                self.read_vertices(vertex_count)?;
                let lengths = (vertex_count / 3).max(0);
                for _ in 0..lengths {
                    self.read_f32()?;
                }
                Ok(Attachment::Path)
            }
            other => Err(SpineError::Binary(format!(
                "모르는 첨부 종류 {other}({name})"
            ))),
        }
    }

    fn read_floats(&mut self, count: i32) -> Result<Vec<f32>, SpineError> {
        let count = count.max(0) as usize;
        let mut values = Vec::with_capacity(count.min(self.remaining_capacity(4)));
        for _ in 0..count {
            values.push(self.read_f32()?);
        }
        Ok(values)
    }

    fn read_shorts(&mut self) -> Result<Vec<u16>, SpineError> {
        let count = self.read_varint()?.max(0);
        let mut values = Vec::with_capacity((count as usize).min(self.remaining_capacity(2)));
        for _ in 0..count {
            // 2.x 삼각형은 (첫 바이트 << 8 | 둘째) 빅엔디언이지만 `i16`이 아니라 `u16`이다.
            let high = self.read_u8()?;
            let low = self.read_u8()?;
            values.push((u16::from(high) << 8) | u16::from(low));
        }
        Ok(values)
    }

    /// 키 값 — 채널 수만큼 float(회전 1, 나머지 2). 두 번째 채널이 없으면 0.
    fn read_key_values(&mut self, channels: usize) -> Result<[f32; 2], SpineError> {
        let x = self.read_f32()?;
        let y = if channels > 1 { self.read_f32()? } else { 0.0 };
        Ok([x, y])
    }

    fn read_vertices(&mut self, vertex_count: i32) -> Result<Vec<f32>, SpineError> {
        let vertex_count = vertex_count.max(0);
        let weighted = self.read_bool()?;
        if !weighted {
            let count = vertex_count
                .checked_mul(2)
                .ok_or_else(|| SpineError::Binary("정점 개수가 넘쳤다".to_owned()))?;
            return self.read_floats(count);
        }
        let mut values = Vec::new();
        for _ in 0..vertex_count {
            let bones = self.read_varint()?.max(0);
            for _ in 0..bones {
                self.read_varint()?;
                values.push(self.read_f32()?);
                values.push(self.read_f32()?);
                values.push(self.read_f32()?);
            }
        }
        Ok(values)
    }

    /// 커브 하나.
    fn read_curve(&mut self, channels: usize) -> Result<Curve, SpineError> {
        let kind = self.read_u8()?;
        match kind {
            1 => Ok(Curve::Stepped),
            2 => {
                let mut first = None;
                for channel in 0..channels.max(1) {
                    let values = [
                        self.read_f32()?,
                        self.read_f32()?,
                        self.read_f32()?,
                        self.read_f32()?,
                    ];
                    if channel == 0 {
                        first = Some(Curve::Bezier(values));
                    }
                }
                Ok(first.unwrap_or(Curve::Linear))
            }
            _ => Ok(Curve::Linear),
        }
    }

    fn read_animation(&mut self, name: &str) -> Result<AnimationData, SpineError> {
        let mut animation = AnimationData {
            name: name.to_owned(),
            duration: 0.0,
            timelines: Vec::new(),
        };
        let mut duration = 0.0_f32;

        // 슬롯 타임라인.
        let slot_timelines = self.read_varint()?.max(0);
        for _ in 0..slot_timelines {
            let slot = self.read_varint()?.max(0) as usize;
            let kinds = self.read_varint()?.max(0);
            for _ in 0..kinds {
                let kind = self.read_u8()?;
                let frame_count = self.read_varint()?.max(0);
                match kind {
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
                    SLOT_COLOR => {
                        let keys = self.read_color_keys(frame_count, 4)?;
                        if let Some(last) = keys.last() {
                            duration = duration.max(last.time);
                        }
                        animation.timelines.push(Timeline::Color { slot, keys });
                    }
                    other => {
                        return Err(SpineError::Binary(format!("모르는 슬롯 타임라인 {other}")));
                    }
                }
            }
        }

        // 뼈 타임라인.
        let bone_timelines = self.read_varint()?.max(0);
        for _ in 0..bone_timelines {
            let bone = self.read_varint()?.max(0) as usize;
            let kinds = self.read_varint()?.max(0);
            for _ in 0..kinds {
                let kind = self.read_u8()?;
                let frame_count = self.read_varint()?.max(0);
                let timeline_kind = match kind {
                    BONE_ROTATE => BoneTimelineKind::Rotate,
                    BONE_TRANSLATE => BoneTimelineKind::Translate,
                    BONE_SCALE => BoneTimelineKind::Scale,
                    BONE_SHEAR => BoneTimelineKind::Shear,
                    other => {
                        return Err(SpineError::Binary(format!("모르는 뼈 타임라인 {other}")));
                    }
                };
                // 2.x에는 4.x의 `TranslateX` 같은 단일 채널 타임라인이 없다 —
                // 회전은 값 하나, 이동·크기·전단은 (x, y) 두 값이다.
                let channels = match kind {
                    BONE_ROTATE => 1,
                    _ => 2,
                };
                if frame_count == 0 {
                    continue;
                }
                let mut keys: Vec<BoneKey> =
                    Vec::with_capacity((frame_count as usize).min(self.remaining_capacity(4)));
                let mut time = self.read_f32()?;
                let mut values = self.read_key_values(channels)?;
                for frame in 0..frame_count {
                    keys.push(BoneKey {
                        time,
                        values,
                        curve: Curve::Linear,
                    });
                    if frame + 1 == frame_count {
                        break;
                    }
                    let next_time = self.read_f32()?;
                    let next = self.read_key_values(channels)?;
                    let curve = self.read_curve(channels)?;
                    if let Some(key) = keys.last_mut() {
                        key.curve = curve;
                    }
                    time = next_time;
                    values = next;
                }
                if let Some(last) = keys.last() {
                    duration = duration.max(last.time);
                }
                animation.timelines.push(Timeline::Bone {
                    bone,
                    kind: timeline_kind,
                    keys,
                });
            }
        }

        // IK 제약 타임라인.
        let ik = self.read_varint()?.max(0);
        for _ in 0..ik {
            let _index = self.read_varint()?;
            let frames = self.read_varint()?.max(0);
            for frame in 0..frames {
                let _time = self.read_f32()?;
                let _mix = self.read_f32()?;
                let _bend = self.read_i8()?;
                if frame + 1 < frames {
                    self.read_curve(1)?;
                }
            }
        }
        // Transform 제약 타임라인 — mix 4개(rotate·translate·scale·shear).
        let transforms = self.read_varint()?.max(0);
        for _ in 0..transforms {
            let _index = self.read_varint()?;
            let frames = self.read_varint()?.max(0);
            for frame in 0..frames {
                let _time = self.read_f32()?;
                for _ in 0..4 {
                    self.read_f32()?;
                }
                if frame + 1 < frames {
                    self.read_curve(4)?;
                }
            }
        }
        // Path 제약 타임라인.
        let paths = self.read_varint()?.max(0);
        for _ in 0..paths {
            let _index = self.read_varint()?;
            let kinds = self.read_varint()?.max(0);
            for _ in 0..kinds {
                let _kind = self.read_u8()?;
                let frames = self.read_varint()?.max(0);
                let channels = match _kind {
                    0 | 1 => 1,
                    _ => 2,
                };
                for frame in 0..frames {
                    let _time = self.read_f32()?;
                    for _ in 0..channels {
                        self.read_f32()?;
                    }
                    if frame + 1 < frames {
                        self.read_curve(channels)?;
                    }
                }
            }
        }

        // Deform 타임라인 — 2.x는 (스킨 인덱스, 슬롯, 첨부 이름) 순서다.
        let deform = self.read_varint()?.max(0);
        for _ in 0..deform {
            let _skin = self.read_varint()?;
            let slots = self.read_varint()?.max(0);
            for _ in 0..slots {
                let _slot = self.read_varint()?;
                let attachments = self.read_varint()?.max(0);
                for _ in 0..attachments {
                    let _attachment = self.read_string()?;
                    let frames = self.read_varint()?.max(0);
                    for frame in 0..frames {
                        let _time = self.read_f32()?;
                        let end = self.read_varint()?.max(0);
                        if end > 0 {
                            let _start = self.read_varint()?.max(0);
                            for _ in 0..end {
                                self.read_f32()?;
                            }
                        }
                        if frame + 1 < frames {
                            self.read_curve(1)?;
                        }
                    }
                }
            }
        }

        // Draw order 타임라인.
        let draw_order_count = self.read_varint()?.max(0);
        if draw_order_count > 0 {
            let mut keys =
                Vec::with_capacity((draw_order_count as usize).min(self.remaining_capacity(5)));
            for _ in 0..draw_order_count {
                let time = self.read_f32()?;
                let offset_count = self.read_varint()?.max(0);
                let mut offsets =
                    Vec::with_capacity((offset_count as usize).min(self.remaining_capacity(2)));
                for _ in 0..offset_count {
                    let slot = self.read_varint()?.max(0) as usize;
                    let offset = self.read_varint()?;
                    offsets.push((slot, offset));
                }
                keys.push((time, offsets));
            }
            if let Some(last) = keys.last() {
                duration = duration.max(last.0);
            }
            animation.timelines.push(Timeline::DrawOrder { keys });
        }

        // 이벤트 타임라인.
        let event_count = self.read_varint()?.max(0);
        for _ in 0..event_count {
            let _time = self.read_f32()?;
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

    /// 색 타임라인 키들 — (시각, 색, [커브]) × 프레임.
    fn read_color_keys(
        &mut self,
        frame_count: i32,
        channels: usize,
    ) -> Result<Vec<ColorKey>, SpineError> {
        if frame_count == 0 {
            return Ok(Vec::new());
        }
        let mut keys = Vec::with_capacity((frame_count as usize).min(self.remaining_capacity(5)));
        let mut time = self.read_f32()?;
        let mut color = self.read_color()?;
        for frame in 0..frame_count {
            keys.push(ColorKey {
                time,
                color,
                curve: Curve::Linear,
            });
            if frame + 1 == frame_count {
                break;
            }
            let next_time = self.read_f32()?;
            let next_color = self.read_color()?;
            let curve = self.read_curve(channels)?;
            if let Some(key) = keys.last_mut() {
                key.curve = curve;
            }
            time = next_time;
            color = next_color;
        }
        Ok(keys)
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
mod tests {
    use super::{Attachment, read};

    /// 합성 2.x 바이너리: 뼈 1·슬롯 1·리전 첨부 1(기본 스킨)·회전 타임라인 1.
    fn sample() -> Vec<u8> {
        let mut out = Vec::new();
        let string = |out: &mut Vec<u8>, text: &str| {
            out.push(text.len() as u8 + 1);
            out.extend_from_slice(text.as_bytes());
        };
        let f32be = |out: &mut Vec<u8>, value: f32| {
            out.extend_from_slice(&value.to_bits().to_be_bytes());
        };
        string(&mut out, "hash-1");
        string(&mut out, "2.1.27");
        f32be(&mut out, 100.0); // width
        f32be(&mut out, 50.0); // height
        out.push(0); // nonessential false
        out.push(1); // bones
        string(&mut out, "root");
        for value in [0.0_f32, 0.0, 0.0, 1.0, 1.0, 0.0, 0.0, 0.0] {
            f32be(&mut out, value);
        }
        out.push(0); // transform mode
        out.push(1); // slots
        string(&mut out, "slot");
        out.push(0); // bone
        out.extend_from_slice(&[255, 255, 255, 255]); // color
        out.extend_from_slice(&[255, 255, 255, 255]); // dark(없음)
        string(&mut out, "img"); // attachment
        out.push(0); // blend
        out.push(0); // ik
        out.push(0); // transform
        out.push(0); // path
        // 기본 스킨: 슬롯 1개.
        out.push(1);
        out.push(0); // slot 0
        out.push(1); // attachments
        string(&mut out, "img");
        out.push(0); // 자체 이름 없음
        out.push(0); // region
        string(&mut out, "img"); // path
        for value in [0.0_f32, 0.0, 0.0, 1.0, 1.0, 32.0, 16.0] {
            f32be(&mut out, value);
        }
        out.extend_from_slice(&[255, 255, 255, 255]); // color
        out.push(0); // 이름 스킨
        out.push(0); // events
        out.push(1); // animations
        string(&mut out, "idle");
        // 슬롯 타임라인 없음.
        out.push(0);
        // 뼈 타임라인: 1개(회전 2키).
        out.push(1);
        out.push(0); // bone 0
        out.push(1); // kinds
        out.push(0); // rotate
        out.push(2); // frames
        f32be(&mut out, 0.0);
        f32be(&mut out, 0.0);
        f32be(&mut out, 1.0);
        f32be(&mut out, 90.0);
        out.push(0); // 커브(선형)
        // IK·Transform·Path·Deform·DrawOrder·Event.
        out.extend(std::iter::repeat_n(0, 6));
        out
    }

    #[test]
    fn reads_version_two_binary() {
        let data = read(&sample()).expect("2.x binary");
        assert_eq!(data.version, "2.1.27");
        assert_eq!(data.bones.len(), 1);
        assert_eq!(data.slots.len(), 1);
        assert_eq!(data.width, 100.0);
        assert_eq!(data.height, 50.0);
        let attachment = data.attachment(None, 0, "img").expect("첨부");
        match attachment {
            Attachment::Region(region) => {
                assert_eq!(region.width, 32.0);
                assert_eq!(region.height, 16.0);
            }
            other => panic!("리전이 아니다: {other:?}"),
        }
        let animation = data.animations.get("idle").expect("애니메이션");
        assert_eq!(animation.duration, 1.0);
        assert!(data.warnings.is_empty(), "{:?}", data.warnings);
    }

    #[test]
    fn rejects_four_one_binary() {
        // 4.x 파일은 이 판독기로 읽지 않는다(레이아웃이 다르다).
        let mut bytes = Vec::new();
        let push_string = |bytes: &mut Vec<u8>, text: &str| {
            bytes.push(text.len() as u8 + 1);
            bytes.extend_from_slice(text.as_bytes());
        };
        push_string(&mut bytes, "hash");
        push_string(&mut bytes, "4.1.24");
        bytes.extend_from_slice(&0_f32.to_bits().to_be_bytes());
        bytes.extend_from_slice(&0_f32.to_bits().to_be_bytes());
        bytes.push(0);
        let error = read(&bytes).expect_err("4.x");
        assert!(matches!(error, super::SpineError::UnsupportedVersion(_)));
    }

    #[test]
    fn truncated_stream_is_an_error_not_a_panic() {
        let bytes = sample();
        for cut in [0, 3, 10, bytes.len() / 2] {
            assert!(read(&bytes[..cut]).is_err(), "cut {cut}");
        }
    }
}
