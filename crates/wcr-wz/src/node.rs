//! `Wz_Node` 대응 노드 모델.
//!
//! C#의 `Wz_Node`는 `Value: object` + 자식 리스트를 가진 참조 트리다.
//! Rust에서는 소유권 문제를 피하려고 **소유 트리**([`WzNode`]가 `Vec<WzNode>`를 직접 소유)로 시작하고,
//! 노드 수가 커지면 arena(`Vec<Node>` + `u32` 인덱스)로 갈아탈 수 있게 API를 `&self` 위주로 유지한다.
//! (전환 지점은 WZ-11.)

/// 디렉터리 엔트리가 가리키는 이미지의 메타데이터.
///
/// 내용(zlib 해제·체크섬·텍스처)은 WZ-05부터 다룬다. 여기에는 트리를 열 때
/// 확인한 위치·크기·체크섬만 담는다.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WzImageRef {
    /// 실제 파일 안 이미지 오프셋.
    pub offset: u32,
    /// 이미지 데이터 크기(바이트, 압축 상태).
    pub size: i32,
    /// 머리말에 기록된 체크섬.
    pub checksum: i32,
    /// 디렉터리에 저장된 해시 오프셋 원값.
    pub hashed_offset: u32,
    /// 해시 오프셋 필드의 파일 위치(검증·디버깅용).
    pub hashed_offset_position: u32,
    /// 이 이미지가 들어 있는 패키지 파일의 색인([`crate::WzPackage::files`]).
    ///
    /// 분할 WZ(`X.wz` + `X_000.wz`)와 `base.wz` + `Map2.wz` 병합에서는 이미지마다
    /// 원본 파일이 다르므로, 오프셋만으로는 어느 파일에서 읽어야 하는지 알 수 없다.
    pub file_index: u16,
}

/// `.ms` 컨테이너 안 이미지 엔트리를 가리키는 참조(원본 `Ms_Image`).
///
/// `.ms`는 WZ와 달리 이미지마다 16바이트 키가 따로 있고 위치가 1024바이트 정렬 단위다.
/// 그래서 [`WzImageRef`]와 따로 둔다(위치가 `u64`이고, 파일 색인 대신 엔트리 색인을 쓴다).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MsImageRef {
    /// [`crate::ms::MsFile::entries`] 안의 색인.
    pub entry: u32,
    /// 복호 전 데이터의 파일 위치.
    pub offset: u64,
    /// 데이터 길이(바이트).
    pub size: u32,
    /// 엔트리에 기록된 체크섬.
    pub checksum: i32,
}

/// `Canvas`(그림) 노드의 메타데이터.
///
/// 픽셀 자체는 여기 넣지 않는다(원본도 `Wz_Png`가 오프셋만 들고 있다가 필요할 때 zlib을 푼다).
/// 픽셀 블록은 [`crate::image::WzImage::canvas_pixels`]로 꺼낸다.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WzCanvas {
    /// 폭.
    pub width: i32,
    /// 높이.
    pub height: i32,
    /// 원본 `Wz_TextureFormat` 값(`Wz_Png.Format`).
    pub format: i32,
    /// 크기 배율의 지수. 실제 배율은 `1 << scale`(0이면 1).
    pub scale: i32,
    /// 다중 페이지 수. 0이면 1페이지(KMST1186에서 도입).
    pub pages: i32,
    /// KMST1198에서 추가된 미해석 필드(원본 `Wz_Png.Unknown1`).
    pub unknown1: i32,
    /// 픽셀(zlib) 블록의 img 안 오프셋.
    pub data_offset: u32,
    /// 픽셀 블록 길이(압축 상태).
    pub data_length: i32,
}

impl WzCanvas {
    /// 실제 배율(원본 `Wz_Png.ActualScale`).
    ///
    /// `scale`은 파일의 1바이트에서 오므로 0~255 아무 값이나 들어올 수 있다. 원본 C#의
    /// `1 << scale`은 시프트 횟수를 5비트로 마스킹하므로, 여기서도 [`i32::wrapping_shl`]로
    /// 같은 값을 낸다(디버그 빌드에서 시프트 오버플로 패닉을 내지 않는다).
    #[must_use]
    pub const fn actual_scale(&self) -> i32 {
        if self.scale > 0 {
            1_i32.wrapping_shl(self.scale as u32)
        } else {
            1
        }
    }

    /// 실제 페이지 수(원본 `Wz_Png.ActualPages`).
    #[must_use]
    pub const fn actual_pages(&self) -> i32 {
        if self.pages > 0 { self.pages } else { 1 }
    }
}

/// WAVEFORMATEX(원본 `Interop.WAVEFORMATEX`, Pack=1, 18바이트).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct WzWaveFormat {
    /// 포맷 태그(`1`=PCM, `0x55`=MPEG Layer-3).
    pub format_tag: u16,
    /// 채널 수.
    pub channels: u16,
    /// 초당 샘플 수.
    pub samples_per_sec: u32,
    /// 초당 평균 바이트.
    pub avg_bytes_per_sec: u32,
    /// 블록 정렬.
    pub block_align: u16,
    /// 샘플당 비트.
    pub bits_per_sample: u16,
    /// 추가 바이트 수(`cbSize`).
    pub extra_size: u16,
}

impl WzWaveFormat {
    /// WAVE_FORMAT_PCM.
    pub const PCM: u16 = 0x0001;
    /// WAVE_FORMAT_MPEGLAYER3.
    pub const MPEGLAYER3: u16 = 0x0055;

    /// 18바이트 리틀엔디언 구조를 읽는다.
    #[must_use]
    pub fn parse(bytes: &[u8]) -> Option<Self> {
        let data = bytes.get(..18)?;
        Some(Self {
            format_tag: u16::from_le_bytes([data[0], data[1]]),
            channels: u16::from_le_bytes([data[2], data[3]]),
            samples_per_sec: u32::from_le_bytes([data[4], data[5], data[6], data[7]]),
            avg_bytes_per_sec: u32::from_le_bytes([data[8], data[9], data[10], data[11]]),
            block_align: u16::from_le_bytes([data[12], data[13]]),
            bits_per_sample: u16::from_le_bytes([data[14], data[15]]),
            extra_size: u16::from_le_bytes([data[16], data[17]]),
        })
    }
}

/// `Sound_DX8` 노드의 메타데이터(원본 `Wz_Sound`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WzSound {
    /// 오디오 데이터의 img 안 오프셋.
    pub data_offset: u32,
    /// 오디오 데이터 길이.
    pub data_length: i32,
    /// 재생 시간(ms).
    pub duration_ms: i32,
    /// 형식 선언 값(원본 `soundDecl`. 2면 WAVEFORMATEX가 뒤따른다).
    pub sound_decl: u8,
    /// `AM_MEDIA_TYPE.MajorType` 원시 16바이트.
    pub media_major: [u8; 16],
    /// `AM_MEDIA_TYPE.SubType` 원시 16바이트.
    pub media_sub: [u8; 16],
    /// `AM_MEDIA_TYPE.FormatType` 원시 16바이트.
    pub media_format: [u8; 16],
    /// 해독된 WAVEFORMATEX(없으면 `None`).
    pub wave_format: Option<WzWaveFormat>,
    /// `WAVEFORMATEX`가 `MPEGLAYER3WAVEFORMAT`로 해석됐는가.
    ///
    /// 원본은 `FormatTag == MPEGLAYER3`이면 18바이트 KMST1185 우회든 30바이트 전체든
    /// `MPEGLAYER3WAVEFORMAT`으로 취급한다(`Wz_Image.ExtractImg`).
    pub mpeg_layer3: bool,
}

/// `RawData` 노드의 메타데이터(원본 `Wz_RawData`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct WzRawData {
    /// 데이터의 img 안 오프셋.
    pub data_offset: u32,
    /// 데이터 길이.
    pub data_length: i32,
}

/// `Wz_SoundType`(원본 `Wz_Sound.SoundType`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WzSoundType {
    /// MP3 스트림.
    Mp3,
    /// PCM 웨이브.
    Pcm,
    /// 소리가 아니라 바이너리(원본의 `ms == 1000 && frequency == length` 예외).
    Binary,
    /// 미디어 타입을 해석하지 못했다.
    Unknown,
}

/// `AM_MEDIA_TYPE.MajorType`의 `MEDIATYPE_Stream` 원시 바이트(LE GUID).
const MEDIATYPE_STREAM: [u8; 16] = [
    0x83, 0xeb, 0x36, 0xe4, 0x4f, 0x52, 0xce, 0x11, 0x9f, 0x53, 0x00, 0x20, 0xaf, 0x0b, 0xa7, 0x70,
];
/// `MEDIASUBTYPE_MPEG1Audio`.
const MEDIASUBTYPE_MPEG1AUDIO: [u8; 16] = [
    0x87, 0xeb, 0x36, 0xe4, 0x4f, 0x52, 0xce, 0x11, 0x9f, 0x53, 0x00, 0x20, 0xaf, 0x0b, 0xa7, 0x70,
];
/// `MEDIASUBTYPE_WAVE`.
const MEDIASUBTYPE_WAVE: [u8; 16] = [
    0x8b, 0xeb, 0x36, 0xe4, 0x4f, 0x52, 0xce, 0x11, 0x9f, 0x53, 0x00, 0x20, 0xaf, 0x0b, 0xa7, 0x70,
];

impl WzSound {
    /// 원본 `Wz_Sound.SoundType` 판정.
    #[must_use]
    pub fn sound_type(&self) -> WzSoundType {
        if self.media_major != MEDIATYPE_STREAM {
            return WzSoundType::Unknown;
        }
        if self.media_sub == MEDIASUBTYPE_MPEG1AUDIO {
            return WzSoundType::Mp3;
        }
        if self.media_sub != MEDIASUBTYPE_WAVE {
            return WzSoundType::Unknown;
        }
        let Some(format) = self.wave_format else {
            return WzSoundType::Unknown;
        };
        if self.mpeg_layer3 {
            return WzSoundType::Mp3;
        }
        if format.format_tag != WzWaveFormat::PCM {
            return WzSoundType::Unknown;
        }
        // 원본의 바이너리 예외: ms==1000 이고 주파수==데이터 길이.
        if self.duration_ms == 1000
            && i64::from(format.samples_per_sec) == i64::from(self.data_length)
        {
            WzSoundType::Binary
        } else {
            WzSoundType::Pcm
        }
    }

    /// 채널 수(없으면 0).
    #[must_use]
    pub fn channels(&self) -> u16 {
        self.wave_format.map_or(0, |format| format.channels)
    }

    /// 초당 샘플 수(없으면 0).
    #[must_use]
    pub fn frequency(&self) -> u32 {
        self.wave_format.map_or(0, |format| format.samples_per_sec)
    }
}

/// `Canvas#Video` 노드의 메타데이터(원본 `Wz_Video`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct WzVideo {
    /// 원본이 해석하지 않는 1바이트(그대로 보존).
    pub unknown: u8,
    /// MCV 데이터의 img 안 오프셋.
    pub data_offset: u32,
    /// 데이터 길이.
    pub data_length: i32,
}

/// 노드가 들고 있는 값.
///
/// WZ의 값 타입은 `Wz_Node.Value`의 실제 타입 집합을 따른다.
/// 텍스처는 여기서 픽셀 버퍼로만 표현하며, GPU 포맷은 `wcr-render`가 안다.
#[derive(Debug, Clone, Default, PartialEq)]
pub enum WzValue {
    /// 디렉터리(자식만 있음).
    #[default]
    None,
    /// 널 값.
    Null,
    /// 16비트 정수.
    Short(i16),
    /// 32비트 정수.
    Int(i32),
    /// 부호 없는 32비트 정수(압축 uint32, 노드 값 `0x13`).
    UInt(u32),
    /// 64비트 정수.
    Long(i64),
    /// 참/거짓(노드 값 `0x0B`).
    Bool(bool),
    /// 단정밀도 실수.
    Float(f32),
    /// 배정밀도 실수.
    Double(f64),
    /// 문자열(UOL 해석 전 원문).
    String(String),
    /// 2차원 벡터(`<vector>`).
    Vector {
        /// x 성분.
        x: i32,
        /// y 성분.
        y: i32,
    },
    /// 다각형(`Shape2D#Convex2D`)의 꼭짓점들.
    Convex {
        /// 꼭짓점 목록(원본 `Wz_Convex.Points`).
        points: Vec<(i32, i32)>,
    },
    /// UOL(다른 노드를 가리키는 경로).
    Uol(String),
    /// 원시 바이트(미디어·사운드 등).
    Raw(Vec<u8>),
    /// 아직 해제하지 않은 이미지 엔트리(내용은 WZ-05).
    Image(WzImageRef),
    /// 그림(`Canvas`). 픽셀은 지연 해제.
    Canvas(WzCanvas),
    /// `.ms` 이미지 엔트리(내용은 [`crate::ms::MsFile::open_image`]로 연다).
    MsImage(MsImageRef),
    /// 소리(`Sound_DX8`). 데이터는 지연 추출.
    Sound(WzSound),
    /// 원시 데이터(`RawData`).
    RawData(WzRawData),
    /// 동영상(`Canvas#Video`).
    Video(WzVideo),
    /// `.lua` 이미지의 본문.
    Lua(String),
    /// 디코드된 픽셀(비압축, RGBA8).
    ///
    /// 지금은 `texture::decode`가 만든 RGBA8을 담는 자리다([`crate::WzImage::decode_canvas`], WZ-07).
    /// 노드 값에 픽셀을 미리 넣어 두지는 않는다 — 원본도 필요할 때 푼다.
    Pixels {
        /// 폭.
        width: u32,
        /// 높이.
        height: u32,
        /// RGBA8 픽셀 데이터.
        data: Vec<u8>,
    },
}

impl WzValue {
    /// 값 종류 이름(로그·비교 리포트용).
    #[must_use]
    pub const fn type_name(&self) -> &'static str {
        match self {
            Self::None => "none",
            Self::Null => "null",
            Self::Short(_) => "short",
            Self::Int(_) => "int",
            Self::UInt(_) => "uint",
            Self::Long(_) => "long",
            Self::Bool(_) => "bool",
            Self::Float(_) => "float",
            Self::Double(_) => "double",
            Self::String(_) => "string",
            Self::Vector { .. } => "vector",
            Self::Convex { .. } => "convex",
            Self::Uol(_) => "uol",
            Self::Raw(_) => "raw",
            Self::Image(_) => "image",
            Self::MsImage(_) => "ms_image",
            Self::Canvas(_) => "canvas",
            Self::Sound(_) => "sound",
            Self::RawData(_) => "rawdata",
            Self::Video(_) => "video",
            Self::Lua(_) => "lua",
            Self::Pixels { .. } => "pixels",
        }
    }

    /// 디렉터리(자식을 가질 수 있는 값)인가.
    #[must_use]
    pub const fn is_directory(&self) -> bool {
        matches!(self, Self::None)
    }
}

/// WZ 노드 하나.
///
/// 동일한 이름의 자식이 여러 개 존재할 수 있다(WZ 파일에서 실제로 발생한다).
/// 그래서 [`Self::find`]는 첫 번째 일치만 돌려준다.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct WzNode {
    /// 노드 이름.
    pub name: String,
    /// 노드 값.
    pub value: WzValue,
    /// 자식 노드(삽입 순서 유지 — 원본 파일 순서가 비교 결과에 영향을 준다).
    pub children: Vec<WzNode>,
}

impl Drop for WzNode {
    fn drop(&mut self) {
        if self.children.is_empty() {
            return;
        }
        let mut stack = std::mem::take(&mut self.children);
        while let Some(mut node) = stack.pop() {
            if !node.children.is_empty() {
                stack.append(&mut node.children);
            }
        }
    }
}

impl WzNode {
    /// 이름과 값을 가진 노드를 만든다.
    pub fn new(name: impl Into<String>, value: WzValue) -> Self {
        Self {
            name: name.into(),
            value,
            children: Vec::new(),
        }
    }

    /// 디렉터리 노드를 만든다.
    pub fn directory(name: impl Into<String>) -> Self {
        Self::new(name, WzValue::None)
    }

    /// 문자열 노드를 만든다.
    pub fn string(name: impl Into<String>, value: impl Into<String>) -> Self {
        Self::new(name, WzValue::String(value.into()))
    }

    /// 정수 노드를 만든다.
    pub fn int(name: impl Into<String>, value: i32) -> Self {
        Self::new(name, WzValue::Int(value))
    }

    /// 이미지 참조 노드를 만든다.
    pub fn image(name: impl Into<String>, image: WzImageRef) -> Self {
        Self::new(name, WzValue::Image(image))
    }

    /// 자식을 추가하고 그 자식에 대한 가변 참조를 돌려준다.
    pub fn push(&mut self, child: WzNode) -> &mut Self {
        self.children.push(child);
        self
    }

    /// 이름이 일치하는 첫 자식.
    #[must_use]
    pub fn find(&self, name: &str) -> Option<&Self> {
        self.children.iter().find(|child| child.name == name)
    }

    /// 이름이 일치하는 첫 자식(가변).
    pub fn find_mut(&mut self, name: &str) -> Option<&mut Self> {
        self.children.iter_mut().find(|child| child.name == name)
    }

    /// `a/b/c` 형태의 경로로 자손을 찾는다. 빈 조각(`//`)은 무시한다.
    #[must_use]
    pub fn find_path(&self, path: &str) -> Option<&Self> {
        let mut current = self;
        for segment in path.split('/').filter(|s| !s.is_empty()) {
            current = current.find(segment)?;
        }
        Some(current)
    }

    /// 자신을 포함한 모든 노드를 전위 순회한다(반복 스택 사용으로 깊은 트리 스택 오버플로 방지).
    pub fn walk<'a>(&'a self, visit: &mut impl FnMut(&'a Self, usize)) {
        let mut stack = vec![(self, 0_usize)];
        while let Some((node, depth)) = stack.pop() {
            visit(node, depth);
            for child in node.children.iter().rev() {
                stack.push((child, depth + 1));
            }
        }
    }

    /// 이름이 일치하는 **모든** 자식(삽입 순서).
    ///
    /// WZ에는 같은 이름의 자식이 실제로 여럿 있을 수 있다(중복 노드). 원본 C#의
    /// `Nodes[name]`은 마지막 것을 돌려주지만, 비교·덤프에는 전부 필요하다.
    pub fn find_all<'a>(&'a self, name: &'a str) -> impl Iterator<Item = &'a Self> + 'a {
        self.children.iter().filter(move |child| child.name == name)
    }

    /// 이름이 일치하는 마지막 자식(원본 `WzNodeCollection` 인덱서와 같은 규칙).
    ///
    /// 원본은 이름 사전이 있으면 마지막 삽입값을, 없으면 목록을 뒤에서부터 훑어 돌려준다.
    /// 그래서 [`Self::find`](첫 번째)와 결과가 다를 수 있다.
    #[must_use]
    pub fn find_last(&self, name: &str) -> Option<&Self> {
        self.children.iter().rev().find(|child| child.name == name)
    }

    /// 자식 인덱스로 접근한다(원본 `Nodes[int]`).
    #[must_use]
    pub fn child_at(&self, index: usize) -> Option<&Self> {
        self.children.get(index)
    }

    /// 이름이 같은 자식들의 인덱스 목록.
    #[must_use]
    pub fn indices_of(&self, name: &str) -> Vec<usize> {
        self.children
            .iter()
            .enumerate()
            .filter_map(|(index, child)| (child.name == name).then_some(index))
            .collect()
    }

    /// 부모 기준 상대경로를 정규화한다(`.`/`..` 및 `/`/`\` 구분자 처리).
    ///
    /// `base_dir`는 기준 디렉터리(예: `Mob/0100000`), `relative`는 UOL 문자열(예: `../0100001`).
    /// 루트 위로 올라가면 `None`(트리를 벗어남)이다. 선행 `/` 또는 `\`는 루트 기준 절대경로로 본다.
    #[must_use]
    pub fn normalize_path(base_dir: &str, relative: &str) -> Option<String> {
        let mut parts: Vec<&str> = if relative.starts_with(['/', '\\']) {
            Vec::new()
        } else {
            base_dir
                .split(['/', '\\'])
                .filter(|part| !part.is_empty())
                .collect()
        };
        for segment in relative.split(['/', '\\']) {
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

    /// 이 트리 안에서 UOL을 따라간다.
    ///
    /// `from`은 UOL 노드 자신의 경로(예: `info/link`)다. 원본 `Wz_Uol.HandleUol`처럼
    /// **부모 노드**를 기준으로 상대경로를 푼다.
    #[must_use]
    pub fn resolve_uol(&self, from: &str, max_hops: usize) -> UolResolution {
        resolve_uol_in(self, from, max_hops)
    }

    /// 자식 수.
    #[must_use]
    pub fn len(&self) -> usize {
        self.children.len()
    }

    /// 자식이 없는가.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.children.is_empty()
    }

    /// 트리 전체 노드 수(자신 포함).
    #[must_use]
    pub fn node_count(&self) -> usize {
        let mut count = 0;
        self.walk(&mut |_node, _depth| count += 1);
        count
    }

    /// `root/a/b` 형태로 자신의 경로를 만든다.
    #[must_use]
    pub fn path(&self, parent_path: &str) -> String {
        if parent_path.is_empty() {
            self.name.clone()
        } else {
            format!("{parent_path}/{}", self.name)
        }
    }
}

/// UOL 해석 결과.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum UolResolution {
    /// 해석된 노드의 경로(루트 기준).
    Found(String),
    /// 경로는 계산됐지만 그 노드가 없다.
    Missing(String),
    /// 상대경로가 트리 루트 위로 올라간다(이미지 밖으로 나가는 UOL — 패키지 수준에서 이어 푼다).
    Escaped,
    /// UOL이 서로를 가리키는 순환이다.
    Cycle(String),
    /// UOL이 아닌 노드를 따라가려 했다(경로가 값 노드를 가리킴).
    NotAUol(String),
}

impl UolResolution {
    /// 해석된 경로(실패해도 계산된 경로가 있으면 돌려준다).
    #[must_use]
    pub fn path(&self) -> Option<&str> {
        match self {
            Self::Found(path) | Self::Missing(path) | Self::Cycle(path) | Self::NotAUol(path) => {
                Some(path)
            }
            Self::Escaped => None,
        }
    }
}

/// 한 트리 안에서 UOL 사슬을 따라간다(순환·상한 방어 포함).
fn resolve_uol_in(root: &WzNode, from: &str, max_hops: usize) -> UolResolution {
    let mut current = from
        .trim_matches(['/', '\\'])
        .split(['/', '\\'])
        .filter(|segment| !segment.is_empty())
        .collect::<Vec<_>>()
        .join("/");
    let mut visited: Vec<String> = Vec::new();
    for hop in 0..=max_hops {
        if visited.iter().any(|seen| seen == &current) {
            return UolResolution::Cycle(current);
        }
        let Some(node) = root.find_path(&current) else {
            return UolResolution::Missing(current);
        };
        let WzValue::Uol(target) = &node.value else {
            return UolResolution::Found(current);
        };
        if hop == max_hops {
            return UolResolution::Cycle(current);
        }
        visited.push(current.clone());
        let parent = match current.rfind('/') {
            Some(index) => &current[..index],
            None => "",
        };
        let Some(next) = WzNode::normalize_path(parent, target) else {
            return UolResolution::Escaped;
        };
        if next.is_empty() {
            return UolResolution::Found(String::new());
        }
        current = next;
    }
    UolResolution::Cycle(current)
}

#[cfg(test)]
mod tests {
    use super::{UolResolution, WzCanvas, WzImageRef, WzNode, WzValue};

    fn fixture() -> WzNode {
        let mut root = WzNode::directory("String.wz");
        let mut mob = WzNode::directory("Mob.img");
        mob.push(WzNode::string("100100", "달팽이"));
        mob.push(WzNode::int("100101", 7));
        root.push(mob);
        root.push(WzNode::directory("Item.img"));
        root
    }

    #[test]
    fn find_path_walks_segments() {
        let root = fixture();
        let node = root.find_path("/Mob.img/100100");
        assert!(node.is_some());
        assert_eq!(node.map(|n| n.name.as_str()), Some("100100"));
        assert!(root.find_path("Nope/100100").is_none());
        assert_eq!(
            root.find_path("").map(|n| n.name.as_str()),
            Some("String.wz")
        );
    }

    #[test]
    fn walk_visits_every_node_with_depth() {
        let root = fixture();
        let mut depths = Vec::new();
        root.walk(&mut |node, depth| depths.push((node.name.clone(), depth)));

        assert_eq!(root.node_count(), 5);
        assert_eq!(depths[0], ("String.wz".to_owned(), 0));
        assert_eq!(depths[1], ("Mob.img".to_owned(), 1));
        assert_eq!(depths[2], ("100100".to_owned(), 2));
    }

    #[test]
    fn value_type_names_and_directory_flag() {
        assert_eq!(WzValue::Int(1).type_name(), "int");
        assert!(WzValue::None.is_directory());
        assert!(!WzValue::String("x".to_owned()).is_directory());
        assert_eq!(WzNode::directory("a").len(), 0);
        assert!(WzNode::directory("a").is_empty());
    }

    #[test]
    fn path_joins_without_leading_slash() {
        let node = WzNode::directory("b");
        assert_eq!(node.path(""), "b");
        assert_eq!(node.path("a"), "a/b");
    }

    #[test]
    fn actual_scale_never_panics_on_wire_values() {
        // `scale`은 1바이트에서 오므로 0~255가 모두 올 수 있다. 원본 C#처럼
        // 시프트 횟수를 5비트로 마스킹한 값이 나와야 한다.
        for scale in 0..=255_i32 {
            let canvas = WzCanvas {
                width: 1,
                height: 1,
                format: 2,
                scale,
                pages: 0,
                unknown1: 0,
                data_offset: 0,
                data_length: 0,
            };
            let expected = if scale > 0 {
                1_i32.wrapping_shl(scale as u32)
            } else {
                1
            };
            assert_eq!(canvas.actual_scale(), expected, "scale={scale}");
        }
    }

    #[test]
    fn duplicate_names_can_be_reached_several_ways() {
        let mut root = WzNode::directory("Root");
        root.push(WzNode::int("dup", 1));
        root.push(WzNode::string("other", "x"));
        root.push(WzNode::int("dup", 2));
        root.push(WzNode::int("dup", 3));

        assert_eq!(
            root.find("dup").map(|n| n.value.clone()),
            Some(WzValue::Int(1))
        );
        assert_eq!(
            root.find_last("dup").map(|n| n.value.clone()),
            Some(WzValue::Int(3))
        );
        assert_eq!(root.indices_of("dup"), vec![0, 2, 3]);
        let values: Vec<WzValue> = root.find_all("dup").map(|n| n.value.clone()).collect();
        assert_eq!(
            values,
            vec![WzValue::Int(1), WzValue::Int(2), WzValue::Int(3)]
        );
        assert_eq!(root.child_at(1).map(|n| n.name.as_str()), Some("other"));
        assert!(root.child_at(9).is_none());
    }

    #[test]
    fn normalize_path_handles_dots_and_escapes() {
        assert_eq!(
            WzNode::normalize_path("a/b", "../c"),
            Some("a/c".to_owned())
        );
        assert_eq!(
            WzNode::normalize_path("a/b", "./c"),
            Some("a/b/c".to_owned())
        );
        assert_eq!(WzNode::normalize_path("a/b", "c"), Some("a/b/c".to_owned()));
        assert_eq!(WzNode::normalize_path("a", ".."), Some(String::new()));
        assert_eq!(WzNode::normalize_path("", ".."), None);
        assert_eq!(
            WzNode::normalize_path("a/b", "/abs"),
            Some("abs".to_owned())
        );
        assert_eq!(WzNode::normalize_path("a/b", "../../../x"), None);
    }

    #[test]
    fn resolve_uol_follows_chain_and_detects_cycle() {
        let mut root = WzNode::directory("Img");
        let mut info = WzNode::directory("info");
        info.push(WzNode::int("target", 7));
        info.push(WzNode::new("link", WzValue::Uol("target".to_owned())));
        info.push(WzNode::new("chain", WzValue::Uol("link".to_owned())));
        info.push(WzNode::new(
            "outside",
            WzValue::Uol("../../Nope".to_owned()),
        ));
        info.push(WzNode::new("broken", WzValue::Uol("nope".to_owned())));
        let mut loop_a = WzNode::directory("a");
        loop_a.push(WzNode::new("x", WzValue::Uol("y".to_owned())));
        loop_a.push(WzNode::new("y", WzValue::Uol("x".to_owned())));
        info.push(loop_a);
        root.push(info);

        assert_eq!(
            root.resolve_uol("info/link", 8),
            UolResolution::Found("info/target".to_owned())
        );
        assert_eq!(
            root.resolve_uol("info/chain", 8),
            UolResolution::Found("info/target".to_owned())
        );
        assert_eq!(root.resolve_uol("info/outside", 8), UolResolution::Escaped);
        assert_eq!(
            root.resolve_uol("info/broken", 8),
            UolResolution::Missing("info/nope".to_owned())
        );
        assert!(matches!(
            root.resolve_uol("info/a/x", 8),
            UolResolution::Cycle(_)
        ));
        // UOL이 아닌 노드는 자기 자신이다.
        assert_eq!(
            root.resolve_uol("info/target", 8),
            UolResolution::Found("info/target".to_owned())
        );
    }

    #[test]
    fn image_nodes_carry_metadata() {
        let image = WzImageRef {
            offset: 0x120,
            size: 64,
            checksum: -7,
            hashed_offset: 0xdead_beef,
            hashed_offset_position: 0x80,
            file_index: 0,
        };
        let node = WzNode::image("Mob.img", image.clone());
        assert_eq!(node.value.type_name(), "image");
        assert!(!node.value.is_directory());
        assert_eq!(node.value, WzValue::Image(image));
    }

    #[test]
    fn normalize_path_handles_backslashes() {
        assert_eq!(
            WzNode::normalize_path("a\\b", "..\\c"),
            Some("a/c".to_owned())
        );
        assert_eq!(
            WzNode::normalize_path("a/b", "\\abs\\x"),
            Some("abs/x".to_owned())
        );
    }

    #[test]
    fn resolve_uol_max_hops_allows_exact_hop_count() {
        let mut root = WzNode::directory("Img");
        let mut info = WzNode::directory("info");
        info.push(WzNode::int("target", 7));
        info.push(WzNode::new("hop1", WzValue::Uol("target".to_owned())));
        info.push(WzNode::new("hop2", WzValue::Uol("hop1".to_owned())));
        info.push(WzNode::new(
            "bs",
            WzValue::Uol("..\\info\\target".to_owned()),
        ));
        root.push(info);

        // max_hops == 1 이면 1-hop UOL은 Found, 2-hop UOL은 Cycle.
        assert_eq!(
            root.resolve_uol("info/hop1", 1),
            UolResolution::Found("info/target".to_owned())
        );
        assert_eq!(
            root.resolve_uol("info/hop2", 1),
            UolResolution::Cycle("info/hop1".to_owned())
        );
        assert_eq!(
            root.resolve_uol("info/hop2", 2),
            UolResolution::Found("info/target".to_owned())
        );
        assert_eq!(
            root.resolve_uol("info/bs", 1),
            UolResolution::Found("info/target".to_owned())
        );
    }

    #[test]
    fn deep_tree_walk_node_count_and_drop_do_not_overflow_stack() {
        let mut leaf = WzNode::int("leaf", 1);
        for depth in 0..12_000 {
            let mut parent = WzNode::directory(format!("n{depth}"));
            parent.push(leaf);
            leaf = parent;
        }
        assert_eq!(leaf.node_count(), 12_001);
        drop(leaf);
    }
}
