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
    /// 64비트 정수.
    Long(i64),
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
    /// UOL(다른 노드를 가리키는 경로).
    Uol(String),
    /// 원시 바이트(미디어·사운드 등).
    Raw(Vec<u8>),
    /// 아직 해제하지 않은 이미지 엔트리(내용은 WZ-05).
    Image(WzImageRef),
    /// 디코드된 픽셀(비압축, RGBA8). 포맷 해석은 WZ-07에서 채운다.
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
            Self::Long(_) => "long",
            Self::Float(_) => "float",
            Self::Double(_) => "double",
            Self::String(_) => "string",
            Self::Vector { .. } => "vector",
            Self::Uol(_) => "uol",
            Self::Raw(_) => "raw",
            Self::Image(_) => "image",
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

    /// 자신을 포함한 모든 노드를 전위 순회한다.
    pub fn walk<'a>(&'a self, visit: &mut impl FnMut(&'a Self, usize)) {
        self.walk_inner(visit, 0);
    }

    fn walk_inner<'a>(&'a self, visit: &mut impl FnMut(&'a Self, usize), depth: usize) {
        visit(self, depth);
        for child in &self.children {
            child.walk_inner(visit, depth + 1);
        }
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

#[cfg(test)]
mod tests {
    use super::{WzImageRef, WzNode, WzValue};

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
    fn image_nodes_carry_metadata() {
        let image = WzImageRef {
            offset: 0x120,
            size: 64,
            checksum: -7,
            hashed_offset: 0xdead_beef,
            hashed_offset_position: 0x80,
        };
        let node = WzNode::image("Mob.img", image.clone());
        assert_eq!(node.value.type_name(), "image");
        assert!(!node.value.is_directory());
        assert_eq!(node.value, WzValue::Image(image));
    }
}
