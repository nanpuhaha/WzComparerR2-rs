//! `.img` 단위(Wz_Image) 스켈레톤.
//!
//! WZ 안의 `*.img`는 zlib으로 압축된 노드 묶음이고, 일부는 암호화되어 있고,
//! 드물게 XML 유사 텍스트 이미지(`TextImageReaderV1/V2`)도 있다.
//!
//! # 이식 지점
//!
//! * WZ-05: zlib 해제, 체크섬, hashed offset, 손상 img 처리.
//! * WZ-06: `<imgdir>`, `<vector>`, `<canvas>`, `<R4>` 등 텍스트 이미지 태그 파서.

use crate::node::WzNode;

/// 파싱된 img.
#[derive(Debug, Clone)]
pub struct WzImage {
    /// img 이름(`Mob.img` 등).
    pub name: String,
    /// 원본 컨테이너 안에서의 오프셋.
    pub offset: u64,
    /// 압축된 상태의 크기(바이트).
    pub compressed_size: u32,
    /// 압축을 푼 노드 루트.
    pub root: WzNode,
}

impl WzImage {
    /// 메타데이터와 루트 노드로 img를 만든다.
    #[must_use]
    pub fn new(name: impl Into<String>, offset: u64, compressed_size: u32, root: WzNode) -> Self {
        Self {
            name: name.into(),
            offset,
            compressed_size,
            root,
        }
    }

    /// 루트의 노드 수.
    #[must_use]
    pub fn node_count(&self) -> usize {
        self.root.node_count()
    }
}

#[cfg(test)]
mod tests {
    use super::WzImage;
    use crate::node::WzNode;

    #[test]
    fn counts_nodes_under_root() {
        let mut root = WzNode::directory("Mob.img");
        root.push(WzNode::int("100100", 1));
        let image = WzImage::new("Mob.img", 16, 4, root);

        assert_eq!(image.name, "Mob.img");
        assert_eq!(image.node_count(), 2);
        assert_eq!(image.compressed_size, 4);
    }
}
