//! WZ 트리 비교 엔진 (CMP-01) — 원본 `Comparer/WzFileComparer.cs` 이식.
//!
//! # 원본과 같은 것
//!
//! * **정렬 후 병합 비교**: 자식 목록을 `StrCmpLogicalW`(자연 정렬)로 정렬한 뒤 두 목록을
//!   따라가며 `Append`(추가)/`Remove`(제거)/`Changed`(변경)를 낸다. 추가·제거된 디렉터리는
//!   자식도 전부 같은 종류로 낸다.
//! * **값 비교 규칙**(`CompareData`): 디렉터리는 같음, 이미지는 `Size`+`Checksum`,
//!   PNG는 [`PngComparison`] 3단계, 벡터·UOL·소리는 원본 필드, 볼록은 점 목록.
//! * **PNG 링크 해석**(`ResolvePngLink`): 1×1 자리표시자 캔버스가 `_inlink`/`_outlink`를 가지면
//!   링크를 따라간 **실제 그림**을 비교한다. 링크 유무가 바뀌었어도 그림이 같으면 차이를 내지 않는다.
//! * **`IgnoreWzFile`**: 폴더 레이아웃의 하위 `.wz` 파일 노드 안으로 들어가지 않는다.
//! * **스킵 노드**(`SelectedNodes`): 지정한 이름/경로의 노드는 비교도 출력도 하지 않는다.
//!
//! # 원본과 다른 점 (의도)
//!
//! * **중복 이름**: 원본은 정렬 결과의 순서에 기대고 `TODO: Group duplicate node names`를 남겼다.
//!   여기서는 같은 이름의 노드를 **나타난 순서대로** 짝지어(안정 정렬) 남는 쪽을 추가/제거로 낸다.
//!   같은 입력에 같은 결과를 내는 쪽이 리포트·골든에 필요하다.
//! * **바이트 배열(`WzValue::Raw`)**: 원본 `CompareData`는 `object.Equals`(참조 비교)로 항상
//!   다르다고 본다. 여기서는 내용을 비교한다(같은 바이트를 "변경"으로 내지 않는다).
//! * 경로 구분자는 `/`다(원본 `FullPath`는 `\`).
//! * 루트 노드 자체의 값은 비교하지 않는다(원본도 자식부터 비교한다).

use std::cmp::Ordering;

use wcr_wz::{WzCanvas, WzNode, WzValue};

use super::{Difference, DifferenceKind};

/// PNG 비교 단계 (원본 `WzPngComparison`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum PngComparison {
    /// 크기(폭·높이)만.
    SizeOnly,
    /// 크기 + 압축 데이터 길이(원본 기본값).
    #[default]
    SizeAndDataLength,
    /// 크기 + 포맷·배율 + **픽셀 바이트**. 페이지 수는 원본처럼 보지 않는다.
    Pixel,
}

impl PngComparison {
    /// 설정 표시 이름.
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::SizeOnly => "크기만",
            Self::SizeAndDataLength => "크기+데이터 길이",
            Self::Pixel => "픽셀",
        }
    }
}

/// 비교 옵션.
#[derive(Debug, Clone, Default)]
pub struct CompareOptions {
    /// PNG 비교 단계.
    pub png: PngComparison,
    /// 폴더 레이아웃의 하위 `.wz` 파일 안으로 들어가지 않는다(원본 `IgnoreWzFile`).
    pub ignore_wz_file: bool,
    /// 1×1 자리표시자 캔버스의 `_inlink`/`_outlink`를 따라가 실제 그림을 비교한다.
    pub resolve_png_link: bool,
    /// 비교하지 않을 노드 이름(최상위 이름) 또는 루트 기준 경로.
    pub skip: Vec<String>,
}

impl CompareOptions {
    /// 원본 기본값(`SizeAndDataLength`, 링크 해석 켜짐).
    #[must_use]
    pub fn new() -> Self {
        Self {
            png: PngComparison::SizeAndDataLength,
            ignore_wz_file: false,
            resolve_png_link: true,
            skip: Vec::new(),
        }
    }

    fn is_skipped(&self, path: &str) -> bool {
        if self.skip.is_empty() {
            return false;
        }
        let top = path.split('/').next().unwrap_or(path);
        self.skip.iter().any(|entry| {
            let entry = entry.trim_matches('/');
            !entry.is_empty() && (entry == path || entry == top)
        })
    }
}

/// 비교의 어느 쪽인가.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Side {
    /// 신버전.
    New,
    /// 구버전.
    Old,
}

/// 캔버스 한 장의 메타데이터(원본 `Wz_Png`의 비교 필드).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CanvasValue {
    /// 폭.
    pub width: i32,
    /// 높이.
    pub height: i32,
    /// `Wz_TextureFormat` 값.
    pub format: i32,
    /// 배율 지수.
    pub scale: i32,
    /// 페이지 수(0이면 1).
    pub pages: i32,
    /// 압축 픽셀 블록 길이.
    pub data_length: i32,
}

impl CanvasValue {
    /// [`WzCanvas`]에서 비교 필드를 뽑는다.
    #[must_use]
    pub fn from_canvas(canvas: &WzCanvas) -> Self {
        Self {
            width: canvas.width,
            height: canvas.height,
            format: canvas.format,
            scale: canvas.scale,
            pages: canvas.pages,
            data_length: canvas.data_length,
        }
    }

    /// 표시용 요약(원본 `PNG W*H (B)`).
    #[must_use]
    pub fn summary(&self) -> String {
        format!("PNG {}*{} ({}B)", self.width, self.height, self.data_length)
    }
}

/// 노드 값의 비교용 스냅샷.
///
/// 원본 `CompareData`가 `object`의 런타임 형식으로 분기하는 것을 열거형으로 옮겼다.
/// 형식이 다르면(예: `Int`와 `String`) 원본과 같이 "다르다"로 본다.
#[derive(Debug, Clone, PartialEq)]
pub enum NodeValue {
    /// 디렉터리 또는 값 없는 노드(원본 `null`, `Wz_Directory`, `Wz_Image`).
    Dir,
    /// `null` 값(원본에서 `Wz_Null`은 값 `null`).
    Null,
    /// 16비트 정수.
    Short(i16),
    /// 32비트 정수.
    Int(i32),
    /// 부호 없는 32비트 정수.
    UInt(u32),
    /// 64비트 정수.
    Long(i64),
    /// 불리언.
    Bool(bool),
    /// 32비트 부동소수.
    Float(f32),
    /// 64비트 부동소수.
    Double(f64),
    /// 문자열.
    String(String),
    /// 벡터(원본 `Wz_Vector`).
    Vector {
        /// x.
        x: i32,
        /// y.
        y: i32,
    },
    /// 볼록 다각형(원본 `Wz_Convex`).
    Convex(Vec<(i32, i32)>),
    /// UOL(원본 `Wz_Uol`).
    Uol(String),
    /// 캔버스(원본 `Wz_Png`).
    Canvas(CanvasValue),
    /// WZ 이미지(원본 `Wz_Image` — 크기·체크섬으로 비교).
    Image {
        /// 압축 데이터 크기.
        size: i32,
        /// 머리말 체크섬.
        checksum: i32,
    },
    /// `.ms` 컨테이너 안 이미지(원본도 `Wz_Image`와 같은 필드로 비교한다).
    MsImage {
        /// 데이터 크기.
        size: u32,
        /// 엔트리 체크섬.
        checksum: i32,
    },
    /// 소리(원본 `Wz_Sound` — 재생 시간·데이터 길이).
    Sound {
        /// 재생 시간(ms).
        ms: i32,
        /// 데이터 길이.
        length: i32,
    },
    /// RawData(원본 `Wz_RawData` — 길이).
    RawData(usize),
    /// 동영상(원본 `Wz_Video` — 길이).
    Video(usize),
    /// 이진 배열(원본 `byte[]`).
    Raw(Vec<u8>),
    /// 루아 본문.
    Lua(String),
    /// 픽셀 버퍼(테스트 픽스처가 만드는 `WzValue::Pixels`).
    Pixels {
        /// 폭.
        width: i32,
        /// 높이.
        height: i32,
    },
    /// 파일 노드(폴더 레이아웃의 `.wz`).
    File {
        /// 하위 디렉터리 대역인가(원본 `Wz_File.IsSubDir`).
        sub_dir: bool,
    },
}

impl NodeValue {
    /// [`WzValue`]를 비교용으로 요약한다.
    #[must_use]
    pub fn from_wz(value: &WzValue) -> Self {
        match value {
            WzValue::None => Self::Dir,
            WzValue::Null => Self::Null,
            WzValue::Short(v) => Self::Short(*v),
            WzValue::Int(v) => Self::Int(*v),
            WzValue::UInt(v) => Self::UInt(*v),
            WzValue::Long(v) => Self::Long(*v),
            WzValue::Bool(v) => Self::Bool(*v),
            WzValue::Float(v) => Self::Float(*v),
            WzValue::Double(v) => Self::Double(*v),
            WzValue::String(v) => Self::String(v.clone()),
            WzValue::Vector { x, y } => Self::Vector { x: *x, y: *y },
            WzValue::Convex { points } => Self::Convex(points.clone()),
            WzValue::Uol(v) => Self::Uol(v.clone()),
            WzValue::Canvas(canvas) => Self::Canvas(CanvasValue::from_canvas(canvas)),
            WzValue::Image(image) => Self::Image {
                size: image.size,
                checksum: image.checksum,
            },
            WzValue::MsImage(image) => Self::MsImage {
                size: image.size,
                checksum: image.checksum,
            },
            WzValue::Sound(sound) => Self::Sound {
                ms: sound.duration_ms,
                length: sound.data_length,
            },
            WzValue::RawData(data) => Self::RawData(data.data_length.max(0) as usize),
            WzValue::Video(video) => Self::Video(video.data_length.max(0) as usize),
            WzValue::Raw(bytes) => Self::Raw(bytes.clone()),
            WzValue::Lua(code) => Self::Lua(code.clone()),
            WzValue::Pixels { width, height, .. } => Self::Pixels {
                width: i32::try_from(*width).unwrap_or(i32::MAX),
                height: i32::try_from(*height).unwrap_or(i32::MAX),
            },
        }
    }

    /// 디렉터리(또는 이미지)인가 — 자식이 있을 수 있는 노드.
    #[must_use]
    pub const fn is_directory(&self) -> bool {
        matches!(self, Self::Dir | Self::Image { .. } | Self::MsImage { .. })
    }

    /// 폴더 레이아웃의 하위 `.wz` 파일(하위 디렉터리 대역이 아닌 것)인가.
    #[must_use]
    pub const fn is_file(&self) -> bool {
        matches!(self, Self::File { sub_dir: false })
    }

    /// 표시용 요약.
    #[must_use]
    pub fn summary(&self) -> String {
        match self {
            Self::Dir => "<dir>".to_owned(),
            Self::Null => "<null>".to_owned(),
            Self::Short(v) => v.to_string(),
            Self::Int(v) => v.to_string(),
            Self::UInt(v) => v.to_string(),
            Self::Long(v) => v.to_string(),
            Self::Bool(v) => v.to_string(),
            Self::Float(v) => v.to_string(),
            Self::Double(v) => v.to_string(),
            Self::String(v) => format!("\"{v}\""),
            Self::Vector { x, y } => format!("({x}, {y})"),
            Self::Convex(points) => format!("<convex {} points>", points.len()),
            Self::Uol(v) => format!("uol:{v}"),
            Self::Canvas(canvas) => canvas.summary(),
            Self::Image { size, .. } => format!("<image {size} bytes>"),
            Self::MsImage { size, .. } => format!("<image {size} bytes>"),
            Self::Sound { ms, .. } => format!("<sound {ms}ms>"),
            Self::RawData(length) => format!("<rawdata {length} bytes>"),
            Self::Video(length) => format!("<video {length} bytes>"),
            Self::Raw(bytes) => format!("<raw {} bytes>", bytes.len()),
            Self::Lua(code) => format!("<lua {} bytes>", code.len()),
            Self::Pixels { width, height } => format!("<pixels {width}x{height}>"),
            Self::File { .. } => "<wz file>".to_owned(),
        }
    }
}

/// 캔버스 노드의 링크 종류.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LinkKind {
    /// 같은 이미지 안 경로.
    Inlink,
    /// WZ 루트 기준 경로.
    Outlink,
}

/// 링크를 따라간 실제 캔버스.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CanvasLink {
    /// 링크 종류.
    pub kind: LinkKind,
    /// 링크 원문.
    pub url: String,
    /// 대상 캔버스의 비교 필드.
    pub canvas: CanvasValue,
    /// 픽셀 단위 비교용 원시 픽셀(없으면 픽셀 비교가 실패로 처리된다).
    pub pixels: Option<Vec<u8>>,
}

/// 비교가 읽는 트리.
///
/// 노드는 소스가 정하는 불투명 핸들([`Self::Node`])이다. `&WzNode` 참조를 그대로 쓰면
/// 디렉터리 트리와 이미지 내부 트리를 같은 엔진으로 비교할 수 있다.
pub trait CompareSource {
    /// 노드 핸들(소스가 빌려준다).
    type Node<'a>: Copy
    where
        Self: 'a;

    /// 비교를 시작할 루트(그 자식부터 비교한다).
    fn root<'a>(&'a self, side: Side) -> Option<Self::Node<'a>>;

    /// 자식 목록. 읽을 수 없으면 오류 문구를 돌려준다(엔진은 빈 목록으로 본다).
    ///
    /// # Errors
    ///
    /// 이미지 열기·압축 해제 등 소스 고유의 실패.
    fn children<'a>(
        &'a self,
        side: Side,
        node: Self::Node<'a>,
    ) -> Result<Vec<Self::Node<'a>>, String>;

    /// 노드 이름(같은 부모 아래에서 유일하지 않을 수 있다).
    fn name<'a>(&'a self, side: Side, node: Self::Node<'a>) -> &'a str;

    /// 비교용 값.
    fn value<'a>(&'a self, side: Side, node: Self::Node<'a>) -> NodeValue;

    /// 캔버스의 원시 픽셀(원본 `Wz_Png.GetRawData`). 픽셀 비교에서만 부른다.
    ///
    /// # Errors
    ///
    /// 픽셀 블록 해제 실패.
    fn canvas_pixels<'a>(
        &'a self,
        side: Side,
        node: Self::Node<'a>,
    ) -> Result<Option<Vec<u8>>, String>;

    /// 1×1 캔버스의 `_inlink`/`_outlink`를 따라간 실제 캔버스.
    ///
    /// # Errors
    ///
    /// 링크 대상 이미지를 열지 못한 경우.
    fn canvas_link<'a>(
        &'a self,
        side: Side,
        node: Self::Node<'a>,
    ) -> Result<Option<CanvasLink>, String>;

    /// 값 요약(차이 레코드의 `old`/`new`).
    fn value_summary<'a>(&'a self, side: Side, node: Self::Node<'a>) -> String {
        self.value(side, node).summary()
    }
}

/// 비교 결과.
#[derive(Debug, Clone, Default)]
pub struct DiffResult {
    /// 차이 목록(원본 `CompareDifference` 순서).
    pub differences: Vec<Difference>,
    /// 읽지 못한 이미지 등 소스 오류(비교는 계속한다).
    pub errors: Vec<String>,
}

/// 두 트리를 비교한다.
pub fn diff<S: CompareSource>(source: &S, options: &CompareOptions) -> DiffResult {
    let mut result = DiffResult::default();
    let (Some(new_root), Some(old_root)) = (source.root(Side::New), source.root(Side::Old)) else {
        if let Some(new_root) = source.root(Side::New) {
            walk_one_sided(
                source,
                options,
                Side::New,
                new_root,
                "",
                &[],
                DifferenceKind::Added,
                &mut result,
            );
        }
        if let Some(old_root) = source.root(Side::Old) {
            walk_one_sided(
                source,
                options,
                Side::Old,
                old_root,
                "",
                &[],
                DifferenceKind::Removed,
                &mut result,
            );
        }
        return result;
    };

    let new_children = read_children(source, Side::New, new_root, &mut result);
    let old_children = read_children(source, Side::Old, old_root, &mut result);
    compare_level(
        source,
        options,
        &new_children,
        &old_children,
        "",
        &[],
        &mut result,
    );
    result
}

/// 정렬된 자식 목록에서 이름별 발생 순번(0부터)을 만든다.
fn occurrences<T>(sorted: &[&(String, T)]) -> Vec<usize> {
    let mut seen: std::collections::HashMap<&str, usize> = std::collections::HashMap::new();
    sorted
        .iter()
        .map(|(name, _)| {
            let count = seen.entry(name.as_str()).or_insert(0);
            let index = *count;
            *count += 1;
            index
        })
        .collect()
}

fn read_children<'s, S: CompareSource>(
    source: &'s S,
    side: Side,
    node: S::Node<'s>,
    result: &mut DiffResult,
) -> Vec<(String, S::Node<'s>)> {
    match source.children(side, node) {
        Ok(children) => children
            .into_iter()
            .map(|child| (source.name(side, child).to_owned(), child))
            .collect(),
        Err(error) => {
            result.errors.push(error);
            Vec::new()
        }
    }
}

fn join(parent: &str, name: &str) -> String {
    if parent.is_empty() {
        name.to_owned()
    } else {
        format!("{parent}/{name}")
    }
}

fn compare_level<'s, S: CompareSource>(
    source: &'s S,
    options: &CompareOptions,
    new_children: &[(String, S::Node<'s>)],
    old_children: &[(String, S::Node<'s>)],
    parent_path: &str,
    parent_indices: &[usize],
    result: &mut DiffResult,
) {
    // 안정 정렬 — 같은 이름의 노드는 나타난 순서를 지킨다(중복 이름 짝짓기).
    let mut new_sorted: Vec<&(String, S::Node<'s>)> = new_children.iter().collect();
    let mut old_sorted: Vec<&(String, S::Node<'s>)> = old_children.iter().collect();
    new_sorted.sort_by(|a, b| natural_cmp(&a.0, &b.0));
    old_sorted.sort_by(|a, b| natural_cmp(&a.0, &b.0));
    // 같은 이름의 N번째 형제를 구분하는 순번(정렬 후에도 안정 정렬이라 나타난 순서 그대로다).
    let new_occurrences = occurrences(&new_sorted);
    let old_occurrences = occurrences(&old_sorted);
    let addressed = |occurrence: usize| {
        let mut indices = parent_indices.to_vec();
        indices.push(occurrence);
        indices
    };

    let (mut l, mut r) = (0_usize, 0_usize);
    while l < new_sorted.len() || r < old_sorted.len() {
        let ordering = match (new_sorted.get(l), old_sorted.get(r)) {
            (Some((a, _)), Some((b, _))) => natural_cmp(a, b),
            (Some(_), None) => Ordering::Less,
            (None, Some(_)) => Ordering::Greater,
            (None, None) => break,
        };
        match ordering {
            Ordering::Less => {
                let (name, node) = new_sorted[l];
                let path = join(parent_path, name);
                let indices = addressed(new_occurrences[l]);
                walk_one_sided(
                    source,
                    options,
                    Side::New,
                    *node,
                    &path,
                    &indices,
                    DifferenceKind::Added,
                    result,
                );
                l += 1;
            }
            Ordering::Greater => {
                let (name, node) = old_sorted[r];
                let path = join(parent_path, name);
                let indices = addressed(old_occurrences[r]);
                walk_one_sided(
                    source,
                    options,
                    Side::Old,
                    *node,
                    &path,
                    &indices,
                    DifferenceKind::Removed,
                    result,
                );
                r += 1;
            }
            Ordering::Equal => {
                let (name, new_node) = new_sorted[l];
                let (_, old_node) = old_sorted[r];
                let path = join(parent_path, name);
                if !options.is_skipped(&path) {
                    let indices = addressed(new_occurrences[l]);
                    compare_pair(
                        source, options, *new_node, *old_node, &path, &indices, result,
                    );
                }
                l += 1;
                r += 1;
            }
        }
    }
}

/// 한쪽에만 있는 노드(와 그 자식들)를 차이로 낸다.
///
/// 인자: 소스·옵션·쪽·노드·경로·중복 순번·종류·결과.
#[allow(clippy::too_many_arguments)]
fn walk_one_sided<'s, S: CompareSource>(
    source: &'s S,
    options: &CompareOptions,
    side: Side,
    node: S::Node<'s>,
    path: &str,
    indices: &[usize],
    kind: DifferenceKind,
    result: &mut DiffResult,
) {
    if options.is_skipped(path) {
        return;
    }
    let value = source.value(side, node);
    let summary = value.summary();
    if options.ignore_wz_file && value.is_file() {
        // 원본 `CompareChild`: `.wz` 파일 노드 안으로 들어가지 않는다. 노드 자체는 낸다.
        result
            .differences
            .push(one_sided_difference(path, indices, kind, &summary, &value));
        return;
    }
    result
        .differences
        .push(one_sided_difference(path, indices, kind, &summary, &value));
    if !value.is_directory() {
        return;
    }
    let children = read_children(source, side, node, result);
    let mut seen: std::collections::HashMap<String, usize> = std::collections::HashMap::new();
    for (name, child) in children {
        let child_path = join(path, &name);
        let occurrence = {
            let count = seen.entry(name.clone()).or_insert(0);
            let index = *count;
            *count += 1;
            index
        };
        let mut child_indices = indices.to_vec();
        child_indices.push(occurrence);
        walk_one_sided(
            source,
            options,
            side,
            child,
            &child_path,
            &child_indices,
            kind,
            result,
        );
    }
}

fn one_sided_difference(
    path: &str,
    indices: &[usize],
    kind: DifferenceKind,
    summary: &str,
    value: &NodeValue,
) -> Difference {
    let image = matches!(value, NodeValue::Image { .. } | NodeValue::MsImage { .. });
    match kind {
        DifferenceKind::Added => Difference {
            path: path.to_owned(),
            kind,
            old: None,
            new: Some(summary.to_owned()),
            image,
            indices: indices.to_vec(),
        },
        _ => Difference {
            path: path.to_owned(),
            kind,
            old: Some(summary.to_owned()),
            new: None,
            image,
            indices: indices.to_vec(),
        },
    }
}

/// 둘 다 있는 노드 하나를 비교하고, 필요하면 자식으로 내려간다.
fn compare_pair<'s, S: CompareSource>(
    source: &'s S,
    options: &CompareOptions,
    new_node: S::Node<'s>,
    old_node: S::Node<'s>,
    path: &str,
    indices: &[usize],
    result: &mut DiffResult,
) {
    let new_value = source.value(Side::New, new_node);
    let old_value = source.value(Side::Old, old_node);

    match (
        values_equal(source, options, new_node, old_node, &new_value, &old_value),
        &new_value,
    ) {
        (Ok(true), _) => {}
        (Ok(false), _) => {
            result.differences.push(Difference {
                path: path.to_owned(),
                kind: DifferenceKind::Changed,
                old: Some(old_value.summary()),
                new: Some(new_value.summary()),
                image: matches!(
                    new_value,
                    NodeValue::Image { .. } | NodeValue::MsImage { .. }
                ),
                indices: indices.to_vec(),
            });
        }
        (Err(error), _) => {
            result
                .errors
                .push(format!("{path}: PNG 비교 실패: {error}"));
            result.differences.push(Difference {
                path: path.to_owned(),
                kind: DifferenceKind::Changed,
                old: Some(old_value.summary()),
                new: Some(new_value.summary()),
                image: matches!(
                    new_value,
                    NodeValue::Image { .. } | NodeValue::MsImage { .. }
                ),
                indices: indices.to_vec(),
            });
        }
    }

    if options.ignore_wz_file && (new_value.is_file() || old_value.is_file()) {
        return;
    }
    let new_children = read_children(source, Side::New, new_node, result);
    let old_children = read_children(source, Side::Old, old_node, result);
    compare_level(
        source,
        options,
        &new_children,
        &old_children,
        path,
        indices,
        result,
    );
}

#[allow(clippy::too_many_arguments)]
fn values_equal<'s, S: CompareSource>(
    source: &'s S,
    options: &CompareOptions,
    new_node: S::Node<'s>,
    old_node: S::Node<'s>,
    new_value: &NodeValue,
    old_value: &NodeValue,
) -> Result<bool, String> {
    // PNG 링크 해석 — 1×1 자리표시자 대신 링크된 그림을 비교한다(원본 `TryGetLink`).
    if options.resolve_png_link && (is_link_candidate(new_value) || is_link_candidate(old_value)) {
        let link_new = source.canvas_link(Side::New, new_node)?;
        let link_old = source.canvas_link(Side::Old, old_node)?;
        match (&link_new, &link_old) {
            (Some(a), Some(b)) => {
                if a.kind == b.kind && a.url == b.url {
                    return Ok(true);
                }
                // 오류는 `compare_pair`가 한 번만 `errors`에 넣는다(`inspect_err`로 또 넣지 않는다).
                return canvas_link_equal(a, b, options.png);
            }
            (Some(link), None) => {
                if let NodeValue::Canvas(canvas) = old_value {
                    // 픽셀 모드에서만 픽셀을 읽는다 — 크기·길이 비교에 압축 해제를 강제하지 않는다.
                    let old_pixels = if matches!(options.png, PngComparison::Pixel) {
                        source.canvas_pixels(Side::Old, old_node)?
                    } else {
                        None
                    };
                    return canvas_equal(
                        &link.canvas,
                        link.pixels.as_deref(),
                        canvas,
                        old_pixels.as_deref(),
                        options.png,
                    );
                }
            }
            (None, Some(link)) => {
                if let NodeValue::Canvas(canvas) = new_value {
                    let new_pixels = if matches!(options.png, PngComparison::Pixel) {
                        source.canvas_pixels(Side::New, new_node)?
                    } else {
                        None
                    };
                    return canvas_equal(
                        canvas,
                        new_pixels.as_deref(),
                        &link.canvas,
                        link.pixels.as_deref(),
                        options.png,
                    );
                }
            }
            (None, None) => {}
        }
    }

    match (new_value, old_value) {
        (NodeValue::Canvas(new_canvas), NodeValue::Canvas(old_canvas)) => {
            let new_pixels = if matches!(options.png, PngComparison::Pixel) {
                source.canvas_pixels(Side::New, new_node)?
            } else {
                None
            };
            let old_pixels = if matches!(options.png, PngComparison::Pixel) {
                source.canvas_pixels(Side::Old, old_node)?
            } else {
                None
            };
            canvas_equal(
                new_canvas,
                new_pixels.as_deref(),
                old_canvas,
                old_pixels.as_deref(),
                options.png,
            )
        }
        _ => Ok(scalar_equal(new_value, old_value)),
    }
}

fn is_link_candidate(value: &NodeValue) -> bool {
    matches!(value, NodeValue::Canvas(canvas) if canvas.width == 1 && canvas.height == 1)
}

fn canvas_link_equal(a: &CanvasLink, b: &CanvasLink, mode: PngComparison) -> Result<bool, String> {
    canvas_equal(
        &a.canvas,
        a.pixels.as_deref(),
        &b.canvas,
        b.pixels.as_deref(),
        mode,
    )
}

fn canvas_equal(
    new_canvas: &CanvasValue,
    new_pixels: Option<&[u8]>,
    old_canvas: &CanvasValue,
    old_pixels: Option<&[u8]>,
    mode: PngComparison,
) -> Result<bool, String> {
    match mode {
        PngComparison::SizeOnly => {
            Ok(new_canvas.width == old_canvas.width && new_canvas.height == old_canvas.height)
        }
        PngComparison::SizeAndDataLength => Ok(new_canvas.width == old_canvas.width
            && new_canvas.height == old_canvas.height
            && new_canvas.data_length == old_canvas.data_length),
        PngComparison::Pixel => {
            if new_canvas.width != old_canvas.width
                || new_canvas.height != old_canvas.height
                || new_canvas.format != old_canvas.format
                || new_canvas.scale != old_canvas.scale
            {
                return Ok(false);
            }
            let (Some(new_pixels), Some(old_pixels)) = (new_pixels, old_pixels) else {
                return Err("픽셀을 읽지 못했다".to_owned());
            };
            Ok(new_pixels == old_pixels)
        }
    }
}

/// 원본 `CompareData`의 형식별 비교(캔버스·PNG 링크를 뺀 나머지).
fn scalar_equal(new_value: &NodeValue, old_value: &NodeValue) -> bool {
    match (new_value, old_value) {
        (NodeValue::Float(a), NodeValue::Float(b)) => {
            (a.is_nan() && b.is_nan()) || a.to_bits() == b.to_bits()
        }
        (NodeValue::Double(a), NodeValue::Double(b)) => {
            (a.is_nan() && b.is_nan()) || a.to_bits() == b.to_bits()
        }
        (NodeValue::Dir, NodeValue::Dir) => true,
        _ => new_value == old_value,
    }
}

/// `StrCmpLogicalW`에 해당하는 자연 정렬(숫자 구간을 수로 비교).
///
/// 윈도 셸 정렬은 로캘을 따르지만, 리포트 순서를 결정적으로 만들기 위해
/// **문자 단위 비교 + 숫자 구간 수 비교**로 고정한다.
#[must_use]
pub fn natural_cmp(a: &str, b: &str) -> Ordering {
    let a_bytes = a.as_bytes();
    let b_bytes = b.as_bytes();
    let (mut i, mut j) = (0_usize, 0_usize);
    while i < a_bytes.len() && j < b_bytes.len() {
        let (a_digit, b_digit) = (a_bytes[i].is_ascii_digit(), b_bytes[j].is_ascii_digit());
        if a_digit && b_digit {
            let a_start = i;
            let b_start = j;
            while i < a_bytes.len() && a_bytes[i].is_ascii_digit() {
                i += 1;
            }
            while j < b_bytes.len() && b_bytes[j].is_ascii_digit() {
                j += 1;
            }
            let a_run = &a[a_start..i];
            let b_run = &b[b_start..j];
            let a_trimmed = a_run.trim_start_matches('0');
            let b_trimmed = b_run.trim_start_matches('0');
            let by_value = a_trimmed
                .len()
                .cmp(&b_trimmed.len())
                .then_with(|| a_trimmed.cmp(b_trimmed));
            if by_value != Ordering::Equal {
                return by_value;
            }
            // 같은 수면 앞의 0이 적은 쪽을 먼저(안정적 순서).
            let by_zero = a_run.len().cmp(&b_run.len());
            if by_zero != Ordering::Equal {
                return by_zero;
            }
            continue;
        }
        let a_char = a[i..].chars().next().unwrap_or('\0');
        let b_char = b[j..].chars().next().unwrap_or('\0');
        let ord = a_char.cmp(&b_char);
        if ord != Ordering::Equal {
            return ord;
        }
        i += a_char.len_utf8();
        j += b_char.len_utf8();
    }
    (a_bytes.len() - i).cmp(&(b_bytes.len() - j))
}

/// `&WzNode` 두 트리를 그대로 비교하는 소스(이미지 내부·테스트용).
#[derive(Debug, Clone, Copy)]
pub struct TreePair<'a> {
    /// 신버전 루트.
    pub new_root: &'a WzNode,
    /// 구버전 루트.
    pub old_root: &'a WzNode,
}

impl<'a> TreePair<'a> {
    /// 두 루트로 만든다.
    #[must_use]
    pub const fn new(new_root: &'a WzNode, old_root: &'a WzNode) -> Self {
        Self { new_root, old_root }
    }
}

impl<'r> CompareSource for TreePair<'r> {
    type Node<'a>
        = &'a WzNode
    where
        Self: 'a;

    fn root(&self, side: Side) -> Option<&WzNode> {
        Some(match side {
            Side::New => self.new_root,
            Side::Old => self.old_root,
        })
    }

    fn children<'a>(&'a self, _side: Side, node: &'a WzNode) -> Result<Vec<&'a WzNode>, String> {
        Ok(node.children.iter().collect())
    }

    fn name<'a>(&'a self, _side: Side, node: &'a WzNode) -> &'a str {
        &node.name
    }

    fn value<'a>(&'a self, _side: Side, node: &'a WzNode) -> NodeValue {
        NodeValue::from_wz(&node.value)
    }

    fn canvas_pixels<'a>(
        &'a self,
        _side: Side,
        _node: &'a WzNode,
    ) -> Result<Option<Vec<u8>>, String> {
        Err("이 트리에는 캔버스 픽셀이 없다".to_owned())
    }

    fn canvas_link<'a>(
        &'a self,
        _side: Side,
        _node: &'a WzNode,
    ) -> Result<Option<CanvasLink>, String> {
        // 평범한 트리는 링크 대상을 따라갈 이미지 문맥이 없다 — 링크 해석 없이 자리표시자를 비교한다.
        Ok(None)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tree(name: &str, children: Vec<WzNode>) -> WzNode {
        let mut root = WzNode::directory(name);
        for child in children {
            root.push(child);
        }
        root
    }

    fn diff_of(new: &WzNode, old: &WzNode) -> Vec<Difference> {
        super::diff(&TreePair::new(new, old), &CompareOptions::new()).differences
    }

    #[test]
    fn natural_order_matches_shell_number_sorting() {
        assert_eq!(natural_cmp("a2", "a10"), Ordering::Less);
        assert_eq!(natural_cmp("a10", "a2"), Ordering::Greater);
        assert_eq!(natural_cmp("0", "00"), Ordering::Less);
        assert_eq!(natural_cmp("Cap", "cap"), Ordering::Less);
        assert_eq!(natural_cmp("a", "ab"), Ordering::Less);
        assert_eq!(natural_cmp("a1b2", "a1b10"), Ordering::Less);
    }

    #[test]
    fn duplicate_names_pair_by_occurrence() {
        let old = tree("root", vec![WzNode::int("dup", 1), WzNode::int("dup", 2)]);
        let new = tree(
            "root",
            vec![
                WzNode::int("dup", 1),
                WzNode::int("dup", 9),
                WzNode::int("dup", 3),
            ],
        );
        let diffs = diff_of(&new, &old);
        assert_eq!(diffs.len(), 2, "{diffs:?}");
        assert_eq!(diffs[0].kind, DifferenceKind::Changed);
        assert_eq!(diffs[0].path, "dup");
        assert_eq!(diffs[0].old.as_deref(), Some("2"));
        assert_eq!(diffs[0].new.as_deref(), Some("9"));
        assert_eq!(diffs[1].kind, DifferenceKind::Added);
        assert_eq!(diffs[1].new.as_deref(), Some("3"));
    }

    #[test]
    fn appended_directory_lists_all_descendants() {
        let old = tree("root", vec![WzNode::int("same", 1)]);
        let mut added = WzNode::directory("added");
        added.push(WzNode::int("x", 5));
        added.push(WzNode::string("y", "hi"));
        let new = tree("root", vec![WzNode::int("same", 1), added]);
        let diffs = diff_of(&new, &old);
        assert_eq!(diffs.len(), 3, "{diffs:?}");
        assert_eq!(diffs[0].path, "added");
        assert_eq!(diffs[0].kind, DifferenceKind::Added);
        assert_eq!(diffs[1].path, "added/x");
        assert_eq!(diffs[2].path, "added/y");
    }

    #[test]
    fn skip_drops_matching_top_level_and_subtree() {
        let old = tree(
            "root",
            vec![WzNode::int("String", 1), WzNode::int("Item", 2)],
        );
        let new = tree(
            "root",
            vec![WzNode::int("String", 9), WzNode::int("Item", 2)],
        );
        let mut options = CompareOptions::new();
        options.skip.push("String".to_owned());
        let result = super::diff(&TreePair::new(&new, &old), &options);
        assert!(result.differences.is_empty(), "{:?}", result.differences);
    }

    #[test]
    fn png_modes_differ_by_data_length_and_pixels() {
        let canvas_old = WzCanvas {
            width: 4,
            height: 4,
            format: 2,
            scale: 0,
            pages: 0,
            unknown1: 0,
            data_offset: 0,
            data_length: 10,
        };
        let mut canvas_new = canvas_old.clone();
        canvas_new.data_length = 12;
        let old = tree(
            "root",
            vec![WzNode::new("icon", WzValue::Canvas(canvas_old))],
        );
        let new = tree(
            "root",
            vec![WzNode::new("icon", WzValue::Canvas(canvas_new))],
        );

        let by_size = super::diff(
            &TreePair::new(&new, &old),
            &CompareOptions {
                png: PngComparison::SizeOnly,
                ..CompareOptions::new()
            },
        );
        assert!(by_size.differences.is_empty());

        let by_length = super::diff(&TreePair::new(&new, &old), &CompareOptions::new());
        assert_eq!(by_length.differences.len(), 1);
        assert_eq!(by_length.differences[0].kind, DifferenceKind::Changed);

        let by_pixel = super::diff(
            &TreePair::new(&new, &old),
            &CompareOptions {
                png: PngComparison::Pixel,
                ..CompareOptions::new()
            },
        );
        // 이 트리는 픽셀을 줄 수 없으므로 비교 실패(Changed)로 낸다.
        assert_eq!(by_pixel.differences.len(), 1);
        assert!(!by_pixel.errors.is_empty());
    }

    #[test]
    fn image_values_compare_size_and_checksum() {
        use wcr_wz::WzImageRef;

        let image = |size: i32, checksum: i32| WzImageRef {
            offset: 0,
            size,
            checksum,
            hashed_offset: 0,
            hashed_offset_position: 0,
            file_index: 0,
        };
        let old = tree("root", vec![WzNode::image("000.img", image(100, 7))]);
        let new = tree("root", vec![WzNode::image("000.img", image(100, 8))]);
        let diffs = diff_of(&new, &old);
        assert_eq!(diffs.len(), 1);
        assert!(diffs[0].image);
        assert_eq!(diffs[0].kind, DifferenceKind::Changed);

        let same = tree("root", vec![WzNode::image("000.img", image(100, 7))]);
        assert!(diff_of(&same, &old).is_empty());
    }

    #[test]
    fn ignore_wz_file_stops_at_file_nodes() {
        let make = |version: i32| {
            let mut file = WzNode::new("Character.wz", WzValue::None);
            file.push(WzNode::int("ver", version));
            tree("root", vec![file])
        };
        let old = make(1);
        let new = make(2);

        let normal = super::diff(&TreePair::new(&new, &old), &CompareOptions::new());
        assert_eq!(normal.differences.len(), 1);
        assert_eq!(normal.differences[0].path, "Character.wz/ver");
    }

    #[test]
    fn missing_root_side_reports_everything_one_sided() {
        let new = tree("root", vec![WzNode::int("a", 1)]);
        let old = tree("root", vec![]);
        let diffs = diff_of(&new, &old);
        assert_eq!(diffs.len(), 1);
        assert_eq!(diffs[0].kind, DifferenceKind::Added);
    }

    /// `_inlink`가 붙은 1×1 자리표시자를 실제 그림으로 풀어 주는 가짜 소스.
    struct LinkSource {
        new_root: WzNode,
        old_root: WzNode,
        linked: CanvasValue,
        placeholder: CanvasValue,
    }

    impl CompareSource for LinkSource {
        type Node<'a>
            = &'a WzNode
        where
            Self: 'a;

        fn root(&self, side: Side) -> Option<&WzNode> {
            Some(match side {
                Side::New => &self.new_root,
                Side::Old => &self.old_root,
            })
        }

        fn children<'a>(
            &'a self,
            _side: Side,
            node: &'a WzNode,
        ) -> Result<Vec<&'a WzNode>, String> {
            Ok(node.children.iter().collect())
        }

        fn name<'a>(&'a self, _side: Side, node: &'a WzNode) -> &'a str {
            &node.name
        }

        fn value<'a>(&'a self, _side: Side, node: &'a WzNode) -> NodeValue {
            NodeValue::from_wz(&node.value)
        }

        fn canvas_pixels<'a>(
            &'a self,
            _side: Side,
            _node: &'a WzNode,
        ) -> Result<Option<Vec<u8>>, String> {
            Ok(None)
        }

        fn canvas_link<'a>(
            &'a self,
            _side: Side,
            node: &'a WzNode,
        ) -> Result<Option<CanvasLink>, String> {
            let NodeValue::Canvas(canvas) = NodeValue::from_wz(&node.value) else {
                return Ok(None);
            };
            if canvas != self.placeholder || node.find("_inlink").is_none() {
                return Ok(None);
            }
            Ok(Some(CanvasLink {
                kind: LinkKind::Inlink,
                url: "icon/real".to_owned(),
                canvas: self.linked,
                pixels: None,
            }))
        }
    }

    fn placeholder() -> WzCanvas {
        WzCanvas {
            width: 1,
            height: 1,
            format: 2,
            scale: 0,
            pages: 0,
            unknown1: 0,
            data_offset: 0,
            data_length: 4,
        }
    }

    #[test]
    fn png_links_compare_the_linked_canvas_not_the_placeholder() {
        let real = CanvasValue {
            width: 8,
            height: 8,
            format: 2,
            scale: 0,
            pages: 1,
            data_length: 64,
        };
        let mut link_node = WzNode::new("icon", WzValue::Canvas(placeholder()));
        link_node.push(WzNode::string("_inlink", "real"));
        let mut new_root = WzNode::directory("root");
        new_root.push(link_node);
        let mut old_root = WzNode::directory("root");
        old_root.push(WzNode::new("icon", WzValue::Canvas(placeholder())));

        // 링크된 그림이 이전 그림과 같으면 차이가 없다(자리표시자 크기 차이는 무시).
        let same = LinkSource {
            new_root: new_root.clone(),
            old_root: old_root.clone(),
            linked: real,
            placeholder: CanvasValue::from_canvas(&placeholder()),
        };
        // 이전 그림도 링크와 같은 8×8이 되도록 바꾼다.
        let mut old_same = WzNode::directory("root");
        let mut canvas = placeholder();
        canvas.width = 8;
        canvas.height = 8;
        canvas.pages = 1;
        canvas.data_length = 64;
        old_same.push(WzNode::new("icon", WzValue::Canvas(canvas)));
        let same = LinkSource {
            new_root: new_root.clone(),
            old_root: old_same,
            ..same
        };
        let result = super::diff(&same, &CompareOptions::new());
        // 링크 그림이 같으면 캔버스 자체는 차이가 아니다. `_inlink` 자식은 원본도 필터하지 않고
        // (필터 코드가 주석 처리돼 있다) 추가로 낸다.
        assert!(
            result
                .differences
                .iter()
                .all(|difference| difference.path == "icon/_inlink"),
            "링크 그림이 같으면 캔버스가 차이가 아니어야 한다: {:?}",
            result.differences
        );
        assert_eq!(result.differences.len(), 1, "{:?}", result.differences);

        // 링크된 그림이 다르면 차이 하나.
        let different = LinkSource {
            new_root,
            old_root,
            linked: real,
            placeholder: CanvasValue::from_canvas(&placeholder()),
        };
        let result = super::diff(&different, &CompareOptions::new());
        assert!(
            result
                .differences
                .iter()
                .any(|difference| difference.path == "icon"
                    && difference.kind == DifferenceKind::Changed),
            "링크 그림이 다르면 캔버스가 변경이어야 한다: {:?}",
            result.differences
        );
    }

    /// M5 회귀용 — 링크가 걸린 쪽과 캔버스만 있는 쪽을 흔내는 소스.
    struct CountingSource {
        new_root: WzNode,
        old_root: WzNode,
        /// 픽셀 요청 획수.
        calls: std::cell::Cell<usize>,
        /// 각 링크의 URL(바뀌면 링크끼리 비교하게 된다).
        url: (&'static str, &'static str),
        /// 픽셀을 돌려줄지(`None`이면 픽셀 없음).
        pixels: Option<Vec<u8>>,
    }

    impl CompareSource for CountingSource {
        type Node<'a>
            = &'a WzNode
        where
            Self: 'a;

        fn root(&self, side: Side) -> Option<&WzNode> {
            Some(match side {
                Side::New => &self.new_root,
                Side::Old => &self.old_root,
            })
        }

        fn children<'a>(
            &'a self,
            _side: Side,
            node: &'a WzNode,
        ) -> Result<Vec<&'a WzNode>, String> {
            Ok(node.children.iter().collect())
        }

        fn name<'a>(&'a self, _side: Side, node: &'a WzNode) -> &'a str {
            &node.name
        }

        fn value<'a>(&'a self, _side: Side, node: &'a WzNode) -> NodeValue {
            NodeValue::from_wz(&node.value)
        }

        fn canvas_pixels<'a>(
            &'a self,
            _side: Side,
            _node: &'a WzNode,
        ) -> Result<Option<Vec<u8>>, String> {
            self.calls.set(self.calls.get() + 1);
            Ok(self.pixels.clone())
        }

        fn canvas_link<'a>(
            &'a self,
            side: Side,
            node: &'a WzNode,
        ) -> Result<Option<CanvasLink>, String> {
            if node.find("_inlink").is_none() {
                return Ok(None);
            }
            Ok(Some(CanvasLink {
                kind: LinkKind::Inlink,
                url: match side {
                    Side::New => self.url.0.to_owned(),
                    Side::Old => self.url.1.to_owned(),
                },
                canvas: CanvasValue {
                    width: 8,
                    height: 8,
                    format: 2,
                    scale: 0,
                    pages: 1,
                    data_length: 64,
                },
                pixels: None,
            }))
        }
    }

    fn link_node() -> WzNode {
        let mut node = WzNode::new("icon", WzValue::Canvas(placeholder()));
        node.push(WzNode::string("_inlink", "real"));
        node
    }

    fn canvas_node_8x8() -> WzNode {
        let mut canvas = placeholder();
        canvas.width = 8;
        canvas.height = 8;
        canvas.pages = 1;
        canvas.data_length = 64;
        WzNode::new("icon", WzValue::Canvas(canvas))
    }

    #[test]
    fn size_modes_do_not_read_pixels_for_links_and_do_not_double_report_errors() {
        let source = CountingSource {
            new_root: tree("root", vec![link_node()]),
            old_root: tree("root", vec![canvas_node_8x8()]),
            calls: std::cell::Cell::new(0),
            url: ("real", "real"),
            pixels: None,
        };
        // 크기·길이 모드에서는 링크된 그림의 픽셀을 읽지 않는다(같은 크기·길이면 차이 없음).
        for mode in [PngComparison::SizeOnly, PngComparison::SizeAndDataLength] {
            let result = super::diff(
                &source,
                &CompareOptions {
                    png: mode,
                    ..CompareOptions::new()
                },
            );
            assert_eq!(source.calls.get(), 0, "{mode:?}에서 canvas_pixels를 불렀다");
            // 링크 여부가 다른 것은 원본처럼 차이로 내지 않는다(`icon/_inlink` 자식만 추가로 난다).
            assert!(
                result
                    .differences
                    .iter()
                    .all(|difference| difference.path == "icon/_inlink"),
                "{mode:?}: {:?}",
                result.differences
            );
            assert!(result.errors.is_empty(), "{mode:?}: {:?}", result.errors);
        }

        // 두 링크의 대상이 다르고 픽셀을 읽지 못하면 오류는 **한 번만** 기록한다.
        let source = CountingSource {
            url: ("a", "b"),
            new_root: tree("root", vec![link_node()]),
            old_root: tree("root", vec![link_node()]),
            ..source
        };
        let result = super::diff(
            &source,
            &CompareOptions {
                png: PngComparison::Pixel,
                ..CompareOptions::new()
            },
        );
        assert_eq!(result.errors.len(), 1, "오류 중복: {:?}", result.errors);
        assert!(
            result
                .differences
                .iter()
                .any(|difference| difference.path == "icon"
                    && difference.kind == DifferenceKind::Changed),
            "{:?}",
            result.differences
        );
    }

    #[test]
    fn unicode_names_sort_without_panicking() {
        let mut old = WzNode::directory("root");
        old.push(WzNode::string("가방", "옛"));
        old.push(WzNode::string("나무", "그대로"));
        let mut new = WzNode::directory("root");
        new.push(WzNode::string("가방", "새"));
        new.push(WzNode::string("나무", "그대로"));
        let diffs = diff_of(&new, &old);
        assert_eq!(diffs.len(), 1);
        assert_eq!(diffs[0].path, "가방");
    }

    #[test]
    fn identical_nan_floats_produce_no_diff() {
        let mut old = WzNode::directory("root");
        old.push(WzNode::new("f", WzValue::Float(f32::NAN)));
        old.push(WzNode::new("d", WzValue::Double(f64::NAN)));
        let mut new = WzNode::directory("root");
        new.push(WzNode::new("f", WzValue::Float(f32::NAN)));
        new.push(WzNode::new("d", WzValue::Double(f64::NAN)));
        assert!(diff_of(&new, &old).is_empty());
    }
}
