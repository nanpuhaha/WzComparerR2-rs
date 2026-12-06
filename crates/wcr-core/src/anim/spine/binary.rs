//! 스파인 바이너리(`*.skel`) 판독 — Spine 4.x 형식.
//!
//! 형식 근거는 공식 런타임(spine-ts 4.1 `SkeletonBinary.ts`)이다. 숫자는 **빅엔디언**이고,
//! 정수는 7비트 가변 길이, 문자열은 `길이+1` 접두사(0=null, 1=빈 문자열)다.
//!
//! 이 저장소의 실제 자산(`Map/Back/2024Winter.img/spine/0/BGF1.skel`)은 4.1.24다.
//! 4.0·4.2와 2.x·3.x 바이너리는 레이아웃이 달라(4.0은 슬롯·타임라인 배치,
//! 4.2는 시퀀스·물리, 3.x 이하는 뼈 변환 모드가 바이트가 아니라 열거형) 읽지 않고
//! [`SpineError::UnsupportedVersion`]으로 알린 뒤 JSON 경로를 쓰게 한다.
//!
//! 적용 범위는 [`super::SkeletonData`]와 같다: 뼈·슬롯·리전/메시 첨부·rotate/translate/scale/
//! shear/attachment/color/drawOrder 타임라인. IK·Transform·Path 제약 데이터는 **건너뛰기만**
//! 한다(제약 값은 포즈에 쓰지 않는다). deform·sequence 타임라인도 건너뛴다.

use super::{
    AnimationData, Attachment, AttachmentKey, BlendMode, BoneData, BoneKey, BoneTimelineKind,
    ColorKey, Curve, MeshAttachment, RegionAttachment, SkeletonData, Skin, SlotData, SpineError,
    Timeline, TransformMode,
};

/// 바이너리를 읽어 스켈레톤 데이터를 만든다.
///
/// # Errors
///
/// 형식 오류·미지원 버전이면 [`SpineError`]를 돌려준다.
pub fn read(bytes: &[u8]) -> Result<SkeletonData, SpineError> {
    let mut reader = Reader::new(bytes);
    reader.read_i32()?;
    reader.read_i32()?;
    let version = reader.read_string()?.unwrap_or_default();
    let mut parts = version.split('.');
    let major = parts.next().and_then(|part| part.parse::<i32>().ok());
    let minor = parts.next().and_then(|part| part.parse::<i32>().ok());
    // 아래 레이아웃은 4.1 형식이다. 4.0은 슬롯·타임라인 배치가, 4.2는 시퀀스·물리 배치가
    // 달라서 major만 보고 읽으면 엉뚱한 바이트를 해석한다(4.0/4.2는 JSON 경로로 간다).
    if major != Some(4) || minor != Some(1) {
        return Err(SpineError::UnsupportedVersion(format!(
            "{version} (바이너리는 4.1만 읽는다)"
        )));
    }
    let mut data = SkeletonData {
        version,
        ..SkeletonData::default()
    };
    data.x = reader.read_f32()?;
    data.y = reader.read_f32()?;
    data.width = reader.read_f32()?;
    data.height = reader.read_f32()?;
    let nonessential = reader.read_bool()?;
    if nonessential {
        data.fps = reader.read_f32()?;
        let _images = reader.read_string()?;
        let _audio = reader.read_string()?;
    } else {
        data.fps = 30.0;
    }

    // 문자열 표 — 첨부 이름 참조가 여기를 가리킨다.
    let mut strings: Vec<String> = Vec::new();
    let count = reader.read_int()?;
    for _ in 0..count.max(0) {
        strings.push(reader.read_string()?.unwrap_or_default());
    }
    reader.strings = strings;

    // 뼈.
    let bone_count = reader.read_int()?.max(0);
    for index in 0..bone_count {
        let name = reader
            .read_string()?
            .ok_or_else(|| SpineError::Binary("뼈 이름이 없다".to_owned()))?;
        let parent = if index == 0 {
            None
        } else {
            Some(reader.read_int()?.max(0) as usize)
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
            transform: TransformMode::from_code(reader.read_int()?),
        });
        let _skin_required = reader.read_bool()?;
        if nonessential {
            reader.read_i32()?;
        }
    }

    // 슬롯.
    let slot_count = reader.read_int()?.max(0);
    for _ in 0..slot_count {
        let name = reader
            .read_string()?
            .ok_or_else(|| SpineError::Binary("슬롯 이름이 없다".to_owned()))?;
        let bone = reader.read_int()?.max(0) as usize;
        let color = reader.read_i32()?;
        let dark = reader.read_i32()?;
        let attachment = reader.read_string_ref()?;
        let blend = BlendMode::from_code(reader.read_int()?);
        data.slots.push(SlotData {
            name,
            bone,
            attachment,
            color: rgba(color),
            dark: if dark == -1 { [0.0; 4] } else { rgb(dark) },
            blend,
        });
    }

    // IK 제약 — 건너뛴다.
    let ik_count = reader.read_int()?.max(0);
    for _ in 0..ik_count {
        reader.read_string()?;
        reader.read_int()?;
        let _skin_required = reader.read_bool()?;
        let bones = reader.read_int()?.max(0);
        for _ in 0..bones {
            reader.read_int()?;
        }
        reader.read_int()?;
        reader.read_f32()?;
        reader.read_f32()?;
        reader.read_i8()?;
        reader.read_bool()?;
        reader.read_bool()?;
        reader.read_bool()?;
    }
    // Transform 제약 — 건너뛴다.
    let transform_count = reader.read_int()?.max(0);
    for _ in 0..transform_count {
        reader.read_string()?;
        reader.read_int()?;
        let _skin_required = reader.read_bool()?;
        let bones = reader.read_int()?.max(0);
        for _ in 0..bones {
            reader.read_int()?;
        }
        reader.read_int()?;
        reader.read_bool()?;
        reader.read_bool()?;
        // offsetRotation·offsetX·offsetY·offsetScaleX·offsetScaleY·offsetShearY +
        // mixRotate·mixX·mixY·mixScaleX·mixScaleY·mixShearY = 12개(spine-ts 4.1
        // `readSkeletonData`). 예전에는 11개만 읽어 변환 제약이 있는 스켈레톤이
        // 4바이트씩 어긋나 끝까지 읽지 못했다(실데이터 29개).
        for _ in 0..12 {
            reader.read_f32()?;
        }
    }
    // Path 제약 — 건너뛴다.
    let path_count = reader.read_int()?.max(0);
    for _ in 0..path_count {
        reader.read_string()?;
        reader.read_int()?;
        let _skin_required = reader.read_bool()?;
        let bones = reader.read_int()?.max(0);
        for _ in 0..bones {
            reader.read_int()?;
        }
        reader.read_int()?;
        reader.read_int()?;
        reader.read_int()?;
        reader.read_int()?;
        for _ in 0..6 {
            reader.read_f32()?;
        }
    }

    // 기본 스킨.
    if let Some(skin) = reader.read_skin(&data, true, nonessential)? {
        data.default_skin = skin;
    }
    // 이름 스킨.
    let skin_count = reader.read_int()?.max(0);
    for _ in 0..skin_count {
        if let Some(skin) = reader.read_skin(&data, false, nonessential)? {
            if skin.name == "default" {
                data.default_skin = skin.clone();
            }
            data.skins.insert(skin.name.clone(), skin);
        }
    }

    // 연결 메시는 파일에 별도 목록이 없다(원본은 스킨을 읽으면서 모아 둔 목록을 쓴다).
    // 여기서는 연결 메시도 그림만 쓰므로 따로 해석하지 않는다.

    // 이벤트 정의 — 이벤트 타임라인이 오디오 값 두 개를 더 읽는지 알아야 해서 모아 둔다.
    let event_count = reader.read_int()?.max(0);
    let mut event_audio: Vec<bool> = Vec::with_capacity(event_count as usize);
    for _ in 0..event_count {
        reader.read_string_ref()?;
        // `intValue`는 가변이 아닌 고정 4바이트 정수다(spine-ts `readInt(false)`).
        reader.read_i32()?;
        reader.read_f32()?;
        reader.read_string()?;
        let audio = reader.read_string()?;
        let has_audio = audio.is_some_and(|audio| !audio.is_empty());
        event_audio.push(has_audio);
        if has_audio {
            reader.read_f32()?;
            reader.read_f32()?;
        }
    }

    // 애니메이션.
    let animation_count = reader.read_int()?.max(0);
    for _ in 0..animation_count {
        let name = reader
            .read_string()?
            .ok_or_else(|| SpineError::Binary("애니메이션 이름이 없다".to_owned()))?;
        let animation = reader.read_animation(&name, &event_audio)?;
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

/// 정수·실수 판독기(빅엔디언).
struct Reader<'a> {
    bytes: &'a [u8],
    position: usize,
    strings: Vec<String>,
}

impl<'a> Reader<'a> {
    fn new(bytes: &'a [u8]) -> Self {
        Self {
            bytes,
            position: 0,
            strings: Vec::new(),
        }
    }

    fn need(&self, count: usize) -> Result<(), SpineError> {
        // `position + count`는 `usize`에서 넘칠 수 있다 — 남은 바이트로 비교한다.
        if self.bytes.len().saturating_sub(self.position) < count {
            return Err(SpineError::Binary(format!(
                "바이너리가 {}바이트에서 끝났다(위치 {}, 필요 {count}바이트)",
                self.bytes.len(),
                self.position
            )));
        }
        Ok(())
    }

    /// 남은 바이트로 가능한 최대 개수(사전 할당 상한).
    fn remaining_capacity(&self, bytes_each: usize) -> usize {
        let each = bytes_each.max(1);
        self.bytes
            .len()
            .saturating_sub(self.position)
            .checked_div(each)
            .unwrap_or(0)
    }

    fn read_i8(&mut self) -> Result<i8, SpineError> {
        self.need(1)?;
        let value = self.bytes[self.position] as i8;
        self.position += 1;
        Ok(value)
    }

    fn read_u8(&mut self) -> Result<u8, SpineError> {
        self.need(1)?;
        let value = self.bytes[self.position];
        self.position += 1;
        Ok(value)
    }

    fn read_bool(&mut self) -> Result<bool, SpineError> {
        Ok(self.read_i8()? != 0)
    }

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
        let bits = self.read_i32()? as u32;
        Ok(f32::from_bits(bits))
    }

    fn read_int(&mut self) -> Result<i32, SpineError> {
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

    fn read_string(&mut self) -> Result<Option<String>, SpineError> {
        let count = self.read_int()?;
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

    fn read_string_ref(&mut self) -> Result<Option<String>, SpineError> {
        let index = self.read_int()?;
        if index <= 0 {
            return Ok(None);
        }
        Ok(self.strings.get((index - 1) as usize).cloned())
    }

    /// 시퀀스(4.2 기능) — 있으면 값만 건너뛰고 `true`.
    fn read_sequence(&mut self) -> Result<bool, SpineError> {
        let present = self.read_bool()?;
        if present {
            self.read_int()?;
            self.read_int()?;
            self.read_int()?;
            self.read_int()?;
        }
        Ok(present)
    }

    fn read_skin(
        &mut self,
        _data: &SkeletonData,
        default_skin: bool,
        nonessential: bool,
    ) -> Result<Option<Skin>, SpineError> {
        let slot_count;
        let mut skin;
        if default_skin {
            slot_count = self.read_int()?.max(0);
            if slot_count == 0 {
                return Ok(None);
            }
            skin = Skin {
                name: "default".to_owned(),
                ..Skin::default()
            };
        } else {
            let name = self
                .read_string_ref()?
                .ok_or_else(|| SpineError::Binary("스킨 이름이 없다".to_owned()))?;
            skin = Skin {
                name,
                ..Skin::default()
            };
            let bones = self.read_int()?.max(0);
            for _ in 0..bones {
                self.read_int()?;
            }
            for _ in 0..3 {
                let constraints = self.read_int()?.max(0);
                for _ in 0..constraints {
                    self.read_int()?;
                }
            }
            slot_count = self.read_int()?.max(0);
            let _ = nonessential;
        }
        for _ in 0..slot_count {
            let slot_index = self.read_int()?.max(0) as usize;
            let attachment_count = self.read_int()?.max(0);
            for _ in 0..attachment_count {
                // 키는 이 이름(`readSkin`)이다. 다음 `readAttachment`의 이름은 첨부 자체 이름이며
                // `path` 기본값으로만 쓰인다(원본 `SkeletonBinary.readSkin`).
                let attachment_name = self
                    .read_string_ref()?
                    .ok_or_else(|| SpineError::Binary("첨부 이름이 없다".to_owned()))?;
                let attachment = self.read_attachment(_data, &attachment_name, nonessential)?;
                skin.attachments
                    .insert((slot_index, attachment_name), attachment);
            }
        }
        Ok(Some(skin))
    }

    fn read_attachment(
        &mut self,
        _data: &SkeletonData,
        attachment_name: &str,
        nonessential: bool,
    ) -> Result<Attachment, SpineError> {
        let name = self
            .read_string_ref()?
            .unwrap_or_else(|| attachment_name.to_owned());
        let kind = self.read_u8()?;
        match kind {
            0 => {
                let path = self.read_string_ref()?.unwrap_or_else(|| name.clone());
                let rotation = self.read_f32()?;
                let x = self.read_f32()?;
                let y = self.read_f32()?;
                let scale_x = self.read_f32()?;
                let scale_y = self.read_f32()?;
                let width = self.read_f32()?;
                let height = self.read_f32()?;
                let _color = self.read_i32()?;
                self.read_sequence()?;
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
                let vertex_count = self.read_int()?.max(0);
                self.read_vertices(vertex_count)?;
                if nonessential {
                    self.read_i32()?;
                }
                Ok(Attachment::BoundingBox)
            }
            2 => {
                let path = self.read_string_ref()?.unwrap_or_else(|| name.clone());
                let _color = self.read_i32()?;
                let vertex_count = self.read_int()?.max(0);
                let uv_count = vertex_count
                    .checked_mul(2)
                    .ok_or_else(|| SpineError::Binary("메시 UV 개수가 넘쳤다".to_owned()))?;
                let uvs = self.read_floats(uv_count)?;
                let _triangles = self.read_shorts()?;
                let vertices = self.read_vertices(vertex_count)?;
                let _hull = self.read_int()?;
                self.read_sequence()?;
                let mut bounds = [0.0; 4];
                if nonessential {
                    let _edges = self.read_shorts()?;
                    bounds[2] = self.read_f32()?;
                    bounds[3] = self.read_f32()?;
                }
                Ok(Attachment::Mesh(MeshAttachment {
                    path,
                    vertices,
                    uvs,
                    triangles: Vec::new(),
                    bounds,
                }))
            }
            3 => {
                let path = self.read_string_ref()?.unwrap_or_else(|| name.clone());
                let _color = self.read_i32()?;
                let _skin = self.read_string_ref()?;
                let _parent = self.read_string_ref()?;
                let _inherit = self.read_bool()?;
                self.read_sequence()?;
                let mut width = 0.0;
                let mut height = 0.0;
                if nonessential {
                    width = self.read_f32()?;
                    height = self.read_f32()?;
                }
                Ok(Attachment::LinkedMesh(RegionAttachment {
                    path,
                    width,
                    height,
                    ..RegionAttachment::default()
                }))
            }
            4 => {
                self.read_bool()?;
                self.read_bool()?;
                let vertex_count = self.read_int()?.max(0);
                self.read_vertices(vertex_count)?;
                let lengths = (vertex_count / 3).max(0);
                for _ in 0..lengths {
                    self.read_f32()?;
                }
                if nonessential {
                    self.read_i32()?;
                }
                Ok(Attachment::Path)
            }
            5 => {
                self.read_f32()?;
                self.read_f32()?;
                self.read_f32()?;
                if nonessential {
                    self.read_i32()?;
                }
                Ok(Attachment::Point)
            }
            6 => {
                self.read_int()?;
                let vertex_count = self.read_int()?.max(0);
                self.read_vertices(vertex_count)?;
                if nonessential {
                    self.read_i32()?;
                }
                Ok(Attachment::Clipping)
            }
            other => Err(SpineError::Binary(format!(
                "모르는 첨부 종류 {other}({name})"
            ))),
        }
    }

    fn read_floats(&mut self, count: i32) -> Result<Vec<f32>, SpineError> {
        let count = count.max(0) as usize;
        // 사전 할당은 남은 바이트로 가능한 만큼만 한다(손상 varint로 수십 GB 할당하지 않는다).
        let mut values = Vec::with_capacity(count.min(self.remaining_capacity(4)));
        for _ in 0..count {
            values.push(self.read_f32()?);
        }
        Ok(values)
    }

    fn read_shorts(&mut self) -> Result<Vec<i16>, SpineError> {
        let count = self.read_int()?.max(0);
        let mut values = Vec::with_capacity((count as usize).min(self.remaining_capacity(2)));
        for _ in 0..count {
            values.push(self.read_i16()?);
        }
        Ok(values)
    }

    /// 정점 — 가중치가 있으면 (뼈, x, y, w) 목록, 없으면 좌표 목록.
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
            let bones = self.read_int()?.max(0);
            for _ in 0..bones {
                self.read_int()?;
                values.push(self.read_f32()?);
                values.push(self.read_f32()?);
                values.push(self.read_f32()?);
            }
        }
        Ok(values)
    }

    /// 커브 하나(채널 여러 개면 각 채널의 베지어 값을 모두 읽고 첫 채널 것만 보관한다).
    ///
    /// 원본은 채널마다 베지어를 따로 두지만, 여기서는 한 키에 커브 하나만 남긴다(보간 모양이
    /// 채널마다 다른 경우는 드물다 — PR 본문의 한계에 적는다). 바이트 소비는 원본과 같다.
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
    fn read_animation(
        &mut self,
        name: &str,
        event_audio: &[bool],
    ) -> Result<AnimationData, SpineError> {
        let mut animation = AnimationData {
            name: name.to_owned(),
            duration: 0.0,
            timelines: Vec::new(),
        };
        // 타임라인 수(참고용 — 곧바로 종류별 목록이 온다).
        let _timeline_count = self.read_int()?;

        // 슬롯 타임라인.
        let slot_timelines = self.read_int()?.max(0);
        for _ in 0..slot_timelines {
            let slot = self.read_int()?.max(0) as usize;
            let kinds = self.read_int()?.max(0);
            for _ in 0..kinds {
                let kind = self.read_u8()?;
                let frame_count = self.read_int()?.max(0);
                if kind == 0 {
                    let mut keys =
                        Vec::with_capacity((frame_count as usize).min(self.remaining_capacity(5)));
                    for _ in 0..frame_count {
                        keys.push(AttachmentKey {
                            time: self.read_f32()?,
                            name: self.read_string_ref()?,
                        });
                    }
                    animation
                        .timelines
                        .push(Timeline::Attachment { slot, keys });
                    continue;
                }
                let _bezier_count = self.read_int()?;
                // 원본 `SkeletonBinary`의 슬롯 타임라인(색·베지어 채널 수):
                // RGBA 4, RGB 3, RGBA2 7(색 4 + 어두운 색 3), RGB2 6(색 3 + 3), ALPHA 1,
                // RGBA 항목은 알파를 그대로 쓰고, RGB·RGB2는 알파를 건드리지 않는다(NaN = 유지).
                let bytes = match kind {
                    1 => 4,
                    2 => 3,
                    3 => 7,
                    4 => 6,
                    5 => 1,
                    _ => 4,
                };
                let read_color = |reader: &mut Self| -> Result<[f32; 4], SpineError> {
                    let mut color = [1.0_f32; 4];
                    match kind {
                        5 => {
                            // ALPHA 타임라인은 알파만 애니메이션한다(예전에도 R채널에 썼다).
                            color[3] = f32::from(reader.read_u8()?) / 255.0;
                            color[0] = f32::NAN;
                            color[1] = f32::NAN;
                            color[2] = f32::NAN;
                        }
                        2..=4 => {
                            for slot in color.iter_mut().take(3) {
                                *slot = f32::from(reader.read_u8()?) / 255.0;
                            }
                            if kind == 3 {
                                color[3] = f32::from(reader.read_u8()?) / 255.0;
                            } else {
                                color[3] = f32::NAN;
                            }
                            // 어두운 색은 쓰지 않는다.
                            for _ in if kind == 3 { 4..bytes } else { 3..bytes } {
                                reader.read_u8()?;
                            }
                        }
                        _ => {
                            for slot in color.iter_mut().take(4) {
                                *slot = f32::from(reader.read_u8()?) / 255.0;
                            }
                        }
                    }
                    Ok(color)
                };
                if frame_count == 0 {
                    // 빈 타임라인은 첫 키 시각도 없다 — 읽으면 다음 타임라인 바이트를 먹는다.
                    continue;
                }
                let mut keys: Vec<ColorKey> =
                    Vec::with_capacity((frame_count as usize).min(self.remaining_capacity(1)));
                let mut time = self.read_f32()?;
                let mut color = read_color(self)?;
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
                    let next_color = read_color(self)?;
                    let curve = self.read_curve(bytes)?;
                    if let Some(key) = keys.last_mut() {
                        key.curve = curve;
                    }
                    time = next_time;
                    color = next_color;
                }
                animation.timelines.push(Timeline::Color { slot, keys });
            }
        }

        // 뼈 타임라인.
        let bone_timelines = self.read_int()?.max(0);
        for _ in 0..bone_timelines {
            let bone = self.read_int()?.max(0) as usize;
            let kinds = self.read_int()?.max(0);
            for _ in 0..kinds {
                let kind = self.read_u8()?;
                let frame_count = self.read_int()?.max(0);
                let _bezier_count = self.read_int()?;
                let (timeline_kind, channels) = match kind {
                    0 => (BoneTimelineKind::Rotate, 1),
                    1 => (BoneTimelineKind::Translate, 2),
                    2 => (BoneTimelineKind::TranslateX, 1),
                    3 => (BoneTimelineKind::TranslateY, 1),
                    4 => (BoneTimelineKind::Scale, 2),
                    5 => (BoneTimelineKind::ScaleX, 1),
                    6 => (BoneTimelineKind::ScaleY, 1),
                    7 => (BoneTimelineKind::Shear, 2),
                    8 => (BoneTimelineKind::ShearX, 1),
                    9 => (BoneTimelineKind::ShearY, 1),
                    other => {
                        return Err(SpineError::Binary(format!("모르는 뼈 타임라인 {other}")));
                    }
                };
                if frame_count == 0 {
                    // 빈 타임라인은 첫 키 시각이 없다.
                    continue;
                }
                let mut keys: Vec<BoneKey> =
                    Vec::with_capacity((frame_count as usize).min(self.remaining_capacity(4)));
                let default_values = match kind {
                    0 => [0.0, 0.0],
                    4 => [1.0, 1.0],
                    5 => [1.0, 0.0],
                    6 => [0.0, 1.0],
                    _ => [0.0, 0.0],
                };
                let mut values = default_values;
                let reads_x = matches!(kind, 0 | 1 | 2 | 4 | 5 | 7 | 8);
                let reads_y = matches!(kind, 1 | 3 | 4 | 6 | 7 | 9);
                let mut time = self.read_f32()?;
                if reads_x {
                    values[0] = self.read_f32()?;
                }
                if reads_y {
                    values[1] = self.read_f32()?;
                }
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
                    let mut next = values;
                    if reads_x {
                        next[0] = self.read_f32()?;
                    }
                    if reads_y {
                        next[1] = self.read_f32()?;
                    }
                    let curve = self.read_curve(if reads_x && reads_y { 2 } else { 1 })?;
                    if let Some(key) = keys.last_mut() {
                        key.curve = curve;
                    }
                    time = next_time;
                    values = next;
                }
                let _ = channels;
                animation.timelines.push(Timeline::Bone {
                    bone,
                    kind: timeline_kind,
                    keys,
                });
            }
        }

        // IK 제약 타임라인 — 건너뛴다.
        let ik = self.read_int()?.max(0);
        for _ in 0..ik {
            self.read_int()?;
            let frames = self.read_int()?.max(0);
            let _bezier = self.read_int()?;
            // 원본은 첫 키의 시각·값을 먼저 읽고, 프레임마다 (값 → 다음 키의 시각·값 → 커브) 순서다.
            // 커브를 다음 키 시각보다 먼저 읽으면 3바이트씩 어긋난다.
            if frames == 0 {
                continue;
            }
            let _time = self.read_f32()?;
            let _mix = self.read_f32()?;
            let _softness = self.read_f32()?;
            for frame in 0..frames {
                let _bend = self.read_i8()?;
                let _compress = self.read_bool()?;
                let _stretch = self.read_bool()?;
                if frame + 1 < frames {
                    let _next_time = self.read_f32()?;
                    let _next_mix = self.read_f32()?;
                    let _next_softness = self.read_f32()?;
                    self.read_curve(2)?;
                }
            }
        }
        // Transform 제약 타임라인 — 건너뛴다.
        let transforms = self.read_int()?.max(0);
        for _ in 0..transforms {
            self.read_int()?;
            let frames = self.read_int()?.max(0);
            let _bezier = self.read_int()?;
            if frames == 0 {
                continue;
            }
            // mixRotate·mixX·mixY·mixScaleX·mixScaleY·mixShearY = 6개.
            self.read_f32()?;
            for _ in 0..6 {
                self.read_f32()?;
            }
            for frame in 0..frames {
                if frame + 1 < frames {
                    self.read_f32()?;
                    for _ in 0..6 {
                        self.read_f32()?;
                    }
                    self.read_curve(6)?;
                }
            }
        }
        // Path 제약 타임라인 — 건너뛴다.
        let paths = self.read_int()?.max(0);
        for _ in 0..paths {
            self.read_int()?;
            let kinds = self.read_int()?.max(0);
            for _ in 0..kinds {
                let kind = self.read_u8()?;
                let frames = self.read_int()?.max(0);
                let _bezier = self.read_int()?;
                let channels = if kind == 2 { 3 } else { 1 };
                if frames == 0 {
                    continue;
                }
                self.read_f32()?;
                for _ in 0..channels {
                    self.read_f32()?;
                }
                for frame in 0..frames {
                    if frame + 1 < frames {
                        self.read_f32()?;
                        for _ in 0..channels {
                            self.read_f32()?;
                        }
                        self.read_curve(channels)?;
                    }
                }
            }
        }

        // Deform 타임라인 — 건너뛴다.
        let deform = self.read_int()?.max(0);
        for _ in 0..deform {
            self.read_int()?;
            let slots = self.read_int()?.max(0);
            for _ in 0..slots {
                self.read_int()?;
                let attachments = self.read_int()?.max(0);
                for _ in 0..attachments {
                    self.read_string_ref()?;
                    let kind = self.read_u8()?;
                    let frames = self.read_int()?.max(0);
                    if kind == 0 {
                        let _bezier = self.read_int()?;
                        if frames == 0 {
                            continue;
                        }
                        let _time = self.read_f32()?;
                        for frame in 0..frames {
                            let end = self.read_int()?.max(0);
                            if end > 0 {
                                // 파일에는 `start` 다음에 **end개**의 값이 온다(끝은 start+end).
                                let _start = self.read_int()?.max(0);
                                for _ in 0..end {
                                    self.read_f32()?;
                                }
                            }
                            if frame + 1 < frames {
                                let _next_time = self.read_f32()?;
                                self.read_curve(1)?;
                            }
                        }
                    } else {
                        for _ in 0..frames {
                            self.read_f32()?;
                            self.read_i32()?;
                            self.read_f32()?;
                        }
                    }
                }
            }
        }

        // Draw order 타임라인.
        let draw_order_count = self.read_int()?.max(0);
        if draw_order_count > 0 {
            // 키 하나에 (시각 4바이트 + 개수 1바이트) 이상이 필요하다.
            let mut keys =
                Vec::with_capacity((draw_order_count as usize).min(self.remaining_capacity(5)));
            for _ in 0..draw_order_count {
                let time = self.read_f32()?;
                let offset_count = self.read_int()?.max(0);
                let mut offsets =
                    Vec::with_capacity((offset_count as usize).min(self.remaining_capacity(2)));
                for _ in 0..offset_count {
                    let slot = self.read_int()?.max(0) as usize;
                    // 오프셋은 음수일 수 있다(위로 옮기기) — 원본도 int다.
                    let offset = self.read_int()?;
                    offsets.push((slot, offset));
                }
                keys.push((time, offsets));
            }
            animation.timelines.push(Timeline::DrawOrder { keys });
        }

        // 이벤트 타임라인 — 건너뛴다.
        let event_count = self.read_int()?.max(0);
        for _ in 0..event_count {
            self.read_f32()?;
            let event_index = self.read_int()?;
            self.read_i32()?;
            self.read_f32()?;
            if self.read_bool()? {
                self.read_string()?;
            }
            if usize::try_from(event_index)
                .ok()
                .and_then(|index| event_audio.get(index))
                .copied()
                .unwrap_or(false)
            {
                self.read_f32()?;
                self.read_f32()?;
            }
        }

        animation.duration = animation
            .timelines
            .iter()
            .filter_map(|timeline| match timeline {
                Timeline::Bone { keys, .. } => keys.last().map(|key| key.time),
                Timeline::Color { keys, .. } => keys.last().map(|key| key.time),
                Timeline::Attachment { keys, .. } => keys.last().map(|key| key.time),
                Timeline::DrawOrder { keys } => keys.last().map(|key| key.0),
            })
            .fold(0.0_f32, f32::max);
        Ok(animation)
    }
}

fn rgba(value: i32) -> [f32; 4] {
    let packed = value as u32;
    [
        ((packed >> 24) & 0xff) as f32 / 255.0,
        ((packed >> 16) & 0xff) as f32 / 255.0,
        ((packed >> 8) & 0xff) as f32 / 255.0,
        (packed & 0xff) as f32 / 255.0,
    ]
}

fn rgb(value: i32) -> [f32; 4] {
    let packed = value as u32;
    [
        ((packed >> 16) & 0xff) as f32 / 255.0,
        ((packed >> 8) & 0xff) as f32 / 255.0,
        (packed & 0xff) as f32 / 255.0,
        1.0,
    ]
}

#[cfg(test)]
mod tests {
    use super::read;

    /// 합성 4.1 바이너리: 뼈 1·슬롯 1·리전 첨부 1·회전 타임라인 1.
    fn sample() -> Vec<u8> {
        let mut out = Vec::new();
        out.extend_from_slice(&0_i32.to_be_bytes());
        out.extend_from_slice(&0_i32.to_be_bytes());
        out.extend_from_slice(&[7]);
        out.extend_from_slice(b"4.1.24");
        for value in [0.0_f32, 0.0, 100.0, 100.0] {
            out.extend_from_slice(&value.to_bits().to_be_bytes());
        }
        out.push(0); // nonessential false
        out.push(1); // strings count
        out.push(4); // string length+1 = 4 → 3 bytes
        out.extend_from_slice(b"img");
        out.push(1); // bones
        out.push(5); // "root"
        out.extend_from_slice(b"root");
        for value in [0.0_f32, 0.0, 0.0, 1.0, 1.0, 0.0, 0.0, 0.0] {
            out.extend_from_slice(&value.to_bits().to_be_bytes());
        }
        out.push(0); // transform mode
        out.push(0); // skinRequired
        out.push(1); // slots
        out.push(5);
        out.extend_from_slice(b"slot");
        out.push(0); // bone
        out.extend_from_slice(&0xffff_ffff_u32.to_be_bytes());
        out.extend_from_slice(&0xffff_ffff_u32.to_be_bytes());
        out.push(2); // attachment stringRef 1 → "img"
        out.push(0); // blend
        // ik, transform, path counts.
        out.extend(std::iter::repeat_n(0, 3));
        out.push(1); // default skin slot count
        out.push(0); // slot 0
        out.push(1); // attachments
        out.push(1); // attachment name ref → "img"
        out.push(0); // attachment의 자체 이름 없음 → attachment 이름을 쓴다
        out.push(0); // region
        out.push(0); // path ref null
        for value in [0.0_f32, 0.0, 0.0, 1.0, 1.0, 32.0, 16.0] {
            out.extend_from_slice(&value.to_bits().to_be_bytes());
        }
        out.extend_from_slice(&0xffff_ffff_u32.to_be_bytes());
        out.push(0); // sequence false
        out.push(0); // named skins
        out.push(0); // events
        out.push(1); // animations
        out.push(5);
        out.extend_from_slice(b"idle");
        out.push(0); // timeline count
        out.push(0); // slot timelines
        out.push(1); // bone timelines
        out.push(0); // bone 0
        out.push(1); // kinds
        out.push(0); // rotate
        out.push(2); // frames
        out.push(0); // bezier count
        out.extend_from_slice(&0.0_f32.to_bits().to_be_bytes());
        out.extend_from_slice(&0.0_f32.to_bits().to_be_bytes());
        out.extend_from_slice(&1.0_f32.to_bits().to_be_bytes());
        out.extend_from_slice(&90.0_f32.to_bits().to_be_bytes());
        out.push(0); // 첫 키의 커브(선형)
        // ik, transform, path, deform, drawOrder, events.
        out.extend(std::iter::repeat_n(0, 6));
        out
    }

    #[test]
    fn reads_minimal_four_one_binary() {
        let data = read(&sample()).expect("binary");
        assert_eq!(data.version, "4.1.24");
        assert_eq!(data.bones.len(), 1);
        assert_eq!(data.slots.len(), 1);
        assert_eq!(data.default_skin.attachments.len(), 1);
        let animation = &data.animations["idle"];
        assert_eq!(animation.duration, 1.0);
        assert!(matches!(
            animation.timelines.first(),
            Some(super::Timeline::Bone { .. })
        ));
    }

    fn push_string(out: &mut Vec<u8>, text: &str) {
        out.push((text.len() + 1) as u8);
        out.extend_from_slice(text.as_bytes());
    }

    fn push_f32(out: &mut Vec<u8>, value: f32) {
        out.extend_from_slice(&value.to_bits().to_be_bytes());
    }

    /// 합성 4.1 바이너리: 변환 제약 1개(정의 12 float), 오디오 이벤트 1개, deform 타임라인 1개.
    ///
    /// 예전 판독기는 세 곳이 원본(spine-ts 4.1 `SkeletonBinary.ts`)과 달랐다.
    /// * 변환 제약 정의에서 float를 11개만 읽어 4바이트씩 밀렸다.
    /// * 이벤트 정의의 `intValue`를 가변 int로 읽었다(원본은 고정 4바이트).
    /// * deform 타임라인이 (시각, 개수, 값, 커브) 순으로 읽어 프레임마다 3바이트씩 밀렸다.
    fn advanced() -> Vec<u8> {
        let mut out = Vec::new();
        out.extend_from_slice(&0_i32.to_be_bytes());
        out.extend_from_slice(&0_i32.to_be_bytes());
        out.push(7);
        out.extend_from_slice(b"4.1.24");
        for value in [0.0_f32, 0.0, 100.0, 100.0] {
            push_f32(&mut out, value);
        }
        out.push(0); // nonessential
        out.push(1); // strings
        push_string(&mut out, "img");
        out.push(1); // bones
        push_string(&mut out, "root");
        for value in [0.0_f32, 0.0, 0.0, 1.0, 1.0, 0.0, 0.0, 0.0] {
            push_f32(&mut out, value);
        }
        out.push(0); // transform mode
        out.push(0); // skinRequired
        out.push(1); // slots
        push_string(&mut out, "slot");
        out.push(0); // bone
        out.extend_from_slice(&0xffff_ffff_u32.to_be_bytes());
        out.extend_from_slice(&0xffff_ffff_u32.to_be_bytes());
        out.push(2); // attachment name ref
        out.push(0); // blend
        out.push(0); // ik count
        // 변환 제약 1개 — 정의는 float 12개다.
        out.push(1);
        push_string(&mut out, "tf");
        out.push(0); // order
        out.push(0); // skinRequired
        out.push(1); // bones
        out.push(0);
        out.push(0); // target
        out.push(1); // local
        out.push(1); // relative
        for _ in 0..12 {
            push_f32(&mut out, 1.0);
        }
        out.push(0); // path count
        out.push(1); // default skin slot count
        out.push(0); // slot 0
        out.push(1); // attachments
        out.push(1); // attachment name ref → "img"
        out.push(0); // attachment 자체 이름 없음
        out.push(0); // region
        out.push(0); // path ref
        for value in [0.0_f32, 0.0, 0.0, 1.0, 1.0, 32.0, 16.0] {
            push_f32(&mut out, value);
        }
        out.extend_from_slice(&0xffff_ffff_u32.to_be_bytes());
        out.push(0); // sequence
        out.push(0); // named skins
        // 오디오가 있는 이벤트 1개.
        out.push(1);
        out.push(1); // 이벤트 이름 stringRef → "img"
        out.extend_from_slice(&7_i32.to_be_bytes()); // intValue(고정 4바이트)
        push_f32(&mut out, 0.5);
        out.push(0); // stringValue null
        push_string(&mut out, "hit.wav");
        push_f32(&mut out, 0.8); // volume
        push_f32(&mut out, 0.1); // balance
        // 애니메이션 1개.
        out.push(1);
        push_string(&mut out, "idle");
        out.push(0); // timeline count
        out.push(0); // slot timelines
        out.push(0); // bone timelines
        out.push(0); // ik timelines
        out.push(0); // transform timelines
        out.push(0); // path timelines
        // deform 타임라인 1개.
        out.push(1);
        out.push(0); // skin index
        out.push(1); // slots
        out.push(0); // slot index
        out.push(1); // attachments
        out.push(1); // attachment name ref → "img"
        out.push(0); // kind = ATTACHMENT_DEFORM
        out.push(2); // frame count
        out.push(1); // bezier count
        push_f32(&mut out, 0.0); // 첫 키 시각
        out.push(1); // end
        out.push(0); // start
        push_f32(&mut out, 768.0); // 값(첫 바이트 0x44 — 예전 판독기는 이걸 end로 읽는다)
        push_f32(&mut out, 1.0); // 둘째 키 시각
        out.push(2); // 첫 키의 커브(베지어)
        for value in [0.25_f32, 0.25, 0.75, 0.75] {
            push_f32(&mut out, value);
        }
        out.push(0); // 둘째 키: end 0 (변형 없음)
        out.push(0); // draw order
        // 이벤트 타임라인 1개 — 정의에 오디오가 있으므로 volume·balance를 더 읽는다.
        out.push(1);
        push_f32(&mut out, 0.5); // 시각
        out.push(0); // event index
        out.extend_from_slice(&3_i32.to_be_bytes()); // intValue
        push_f32(&mut out, 0.25);
        out.push(0); // stringValue 없음
        push_f32(&mut out, 0.8);
        push_f32(&mut out, 0.1);
        out
    }

    #[test]
    fn reads_transform_deform_and_event_binary() {
        let bytes = advanced();
        let data = read(&bytes).expect("binary");
        assert_eq!(data.version, "4.1.24");
        assert!(data.warnings.is_empty(), "남은 바이트: {:?}", data.warnings);
        assert_eq!(data.animations.len(), 1);
        assert!(data.animations.contains_key("idle"));
    }

    #[test]
    fn rejects_version_two_binary() {
        let mut bytes = vec![0; 8];
        bytes.push(7);
        bytes.extend_from_slice(b"2.1.27");
        let error = read(&bytes).expect_err("v2");
        assert!(matches!(error, super::SpineError::UnsupportedVersion(_)));
    }

    #[test]
    fn rejects_four_zero_and_four_two_binary() {
        for version in ["4.0.32", "4.2.11"] {
            let mut bytes = vec![0; 8];
            bytes.push((version.len() + 1) as u8);
            bytes.extend_from_slice(version.as_bytes());
            let error = read(&bytes).expect_err(version);
            assert!(
                matches!(error, super::SpineError::UnsupportedVersion(_)),
                "{version}: {error:?}"
            );
        }
    }

    #[test]
    fn hostile_frame_count_does_not_allocate() {
        // 프레임 수를 i32::MAX로 주어도 사전 할당이 남은 바이트로 제한되어 OOM 없이 오류다.
        let mut out = Vec::new();
        out.extend_from_slice(&0_i32.to_be_bytes());
        out.extend_from_slice(&0_i32.to_be_bytes());
        push_string(&mut out, "4.1.24");
        for value in [0.0_f32, 0.0, 100.0, 100.0] {
            push_f32(&mut out, value);
        }
        out.push(0); // nonessential
        out.push(0); // strings
        out.push(0); // bones
        out.push(0); // slots
        out.extend(std::iter::repeat_n(0, 3)); // ik, transform, path
        out.push(0); // default skin slot count 0 → 스킨 없음
        out.push(0); // named skins
        out.push(0); // events
        out.push(1); // animations
        push_string(&mut out, "idle");
        out.push(0); // timeline count
        out.push(0); // slot timelines
        out.push(1); // bone timelines
        out.push(0); // bone 0
        out.push(1); // kinds
        out.push(0); // rotate
        out.extend_from_slice(&[0xff, 0xff, 0xff, 0xff, 0x07]); // frame_count = i32::MAX
        out.push(0); // bezier count
        // 본문 없이 끝 — 첫 키 시각을 읽을 수 없어 Err이면 된다(예전에는 8GB 할당 시도).
        let error = read(&out).expect_err("거대 프레임 수");
        assert!(matches!(error, super::SpineError::Binary(_)));
    }

    #[test]
    fn zero_frame_timeline_keeps_the_stream_in_sync() {
        // 프레임 수 0인 뼈 타임라인 뒤에 정상 타임라인이 와도 바이트가 어긋나지 않아야 한다.
        let mut out = Vec::new();
        out.extend_from_slice(&0_i32.to_be_bytes());
        out.extend_from_slice(&0_i32.to_be_bytes());
        push_string(&mut out, "4.1.24");
        for value in [0.0_f32, 0.0, 100.0, 100.0] {
            push_f32(&mut out, value);
        }
        out.push(0); // nonessential
        out.push(0); // strings
        out.push(1); // bones
        push_string(&mut out, "root");
        for value in [0.0_f32, 0.0, 0.0, 1.0, 1.0, 0.0, 0.0, 0.0] {
            push_f32(&mut out, value);
        }
        out.push(0); // transform mode
        out.push(0); // skinRequired
        out.push(0); // slots
        out.extend(std::iter::repeat_n(0, 3)); // ik, transform, path
        out.push(0); // default skin
        out.push(0); // named skins
        out.push(0); // events
        out.push(1); // animations
        push_string(&mut out, "idle");
        out.push(0); // timeline count
        out.push(0); // slot timelines
        out.push(1); // bone timelines
        out.push(0); // bone 0
        out.push(2); // kinds
        out.push(0); // rotate (빈 타임라인)
        out.push(0); // frame count 0
        out.push(0); // bezier count
        out.push(0); // rotate
        out.push(1); // frame count 1
        out.push(0); // bezier count
        push_f32(&mut out, 0.0); // time
        push_f32(&mut out, 5.0); // value
        out.push(0); // ik
        out.push(0); // transform
        out.push(0); // path
        out.push(0); // deform
        out.push(0); // draw order
        out.push(0); // events
        let data = read(&out).expect("binary");
        let animation = &data.animations["idle"];
        assert_eq!(animation.timelines.len(), 1);
        match &animation.timelines[0] {
            super::Timeline::Bone { keys, .. } => {
                assert_eq!(keys.len(), 1);
                assert_eq!(keys[0].values[0], 5.0);
            }
            other => panic!("뼈 타임라인이 아니다: {other:?}"),
        }
    }

    #[test]
    fn attachment_key_uses_skin_name_not_override() {
        let data = read(&sample()).expect("binary");
        assert!(
            data.default_skin
                .attachments
                .contains_key(&(0, "img".to_owned())),
            "{:?}",
            data.default_skin.attachments.keys().collect::<Vec<_>>()
        );
    }
}
