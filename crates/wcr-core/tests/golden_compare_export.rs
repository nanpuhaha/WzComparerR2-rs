//! 비교·리포트·XML 덤프 골든 (CMP-01~03 · EXP-01).
//!
//! 같은 합성 트리를 두 버전으로 만들어 **차이 목록의 순서·분류**, **HTML 리포트 문서**,
//! **XML 덤프 태그**를 바이트로 고정한다. 다시 만들려면:
//!
//! ```text
//! WCR_UPDATE_GOLDEN=1 cargo test -p wcr-core --test golden_compare_export
//! cargo xtask verify-golden --update
//! ```

// 테스트 코드다: 실패는 panic으로, 다시 만들기는 표준출력으로 알린다.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::print_stdout
)]

use std::collections::HashMap;
use std::path::PathBuf;

use wcr_core::Difference;
use wcr_core::DifferenceKind;
use wcr_core::compare::report::ReportFile;
use wcr_core::compare::report::{
    AssetPolicy, ColorTable, NodeAddress, ReportContent, ReportHeader, ReportOptions, build_report,
};
use wcr_core::compare::tree::NodeValue;
use wcr_core::compare::tree::{CompareOptions, DiffResult, Side, TreePair, diff};
use wcr_core::export::xml::{XmlBinarySource, XmlDumpOptions, dump_as_xml};
use wcr_wz::{WzCanvas, WzNode, WzValue};

fn golden_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../golden/compare")
}

fn export_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../golden/export")
}

fn check_in(dir: &std::path::Path, name: &str, actual: &[u8]) {
    let path = dir.join(name);
    if std::env::var("WCR_UPDATE_GOLDEN").is_ok() {
        std::fs::create_dir_all(dir).expect("golden dir");
        std::fs::write(&path, actual).expect("golden write");
        println!("골든 갱신: {}", path.display());
        return;
    }
    let expected = std::fs::read(&path)
        .unwrap_or_else(|error| panic!("{}를 읽지 못했다: {error}", path.display()));
    assert_eq!(
        actual,
        expected.as_slice(),
        "{name}이 골든과 다르다 (텍스트라면 아래 참고)\n{}",
        String::from_utf8_lossy(actual)
    );
}

fn canvas(width: i32, height: i32, data_length: i32) -> WzCanvas {
    WzCanvas {
        width,
        height,
        format: 2,
        scale: 0,
        pages: 0,
        unknown1: 0,
        data_offset: 0,
        data_length,
    }
}

/// 컨테이너 수준: `Mob.img`(변경) · `Icon.img`(추가) · `Old.img`(제거).
fn container_pair() -> (WzNode, WzNode) {
    let image = |size: i32, checksum: i32| {
        WzValue::Image(wcr_wz::WzImageRef {
            offset: 0,
            size,
            checksum,
            hashed_offset: 0,
            hashed_offset_position: 0,
            file_index: 0,
        })
    };
    let mut new_root = WzNode::directory("Data");
    new_root.push(WzNode::new("Mob.img", image(100, 11)));
    new_root.push(WzNode::new("Icon.img", image(50, 7)));
    let mut old_root = WzNode::directory("Data");
    old_root.push(WzNode::new("Mob.img", image(100, 10)));
    old_root.push(WzNode::new("Old.img", image(40, 3)));
    (new_root, old_root)
}

#[test]
fn tree_diff_matches_golden() {
    let (new_root, old_root) = container_pair();
    let mut options = CompareOptions::new();
    options.skip.push("String.wz".to_owned());
    let result = diff(&TreePair::new(&new_root, &old_root), &options);
    let mut text = String::new();
    for difference in &result.differences {
        text.push_str(&format!(
            "{}\t{}\t{}\t{}\n",
            difference.kind.label(),
            difference.path,
            difference.old.as_deref().unwrap_or("-"),
            difference.new.as_deref().unwrap_or("-")
        ));
    }
    check_in(&golden_dir(), "tree_diff.txt", text.as_bytes());
}

/// 이미지 안쪽: 중복 이름(`dup`) 값 변경·추가, `info/level`, 캔버스 픽셀.
fn inner_pair() -> (WzNode, WzNode) {
    let build = |level: i32, dup_extra: bool, data_length: i32| {
        let mut root = WzNode::directory("Mob.img");
        root.push(WzNode::int("dup", 1));
        if dup_extra {
            root.push(WzNode::int("dup", 2));
        }
        root.push(WzNode::string("name", if level > 3 { "신" } else { "구" }));
        let mut info = WzNode::directory("info");
        info.push(WzNode::int("level", level));
        root.push(info);
        root.push(WzNode::new(
            "icon",
            WzValue::Canvas(canvas(2, 2, data_length)),
        ));
        root
    };
    (build(4, true, 12), build(3, false, 12))
}

#[test]
fn inner_image_diff_matches_golden() {
    let (new_root, old_root) = inner_pair();
    let result = diff(&TreePair::new(&new_root, &old_root), &CompareOptions::new());
    let mut text = String::new();
    for difference in &result.differences {
        text.push_str(&format!(
            "{}\t{}\t{}\t{}\n",
            difference.kind.label(),
            difference.path,
            difference.old.as_deref().unwrap_or("-"),
            difference.new.as_deref().unwrap_or("-")
        ));
    }
    check_in(&golden_dir(), "inner_image_diff.txt", text.as_bytes());
}

/// 리포트용 가짜 문서 — 이미지 안쪽 트리와 캔버스 PNG를 준다.
struct FakeContent {
    inner_new: WzNode,
    inner_old: WzNode,
    cache: HashMap<(bool, String), Vec<u8>>,
}

/// 노드 주소(이름 경로 + 중복 이름 발생 순번)의 노드.
fn find_addressed<'a>(root: &'a WzNode, at: &NodeAddress) -> Option<&'a WzNode> {
    if at.path.is_empty() {
        return Some(root);
    }
    let mut node = root;
    for (position, name) in at.path.split('/').enumerate() {
        let wanted = at.indices.get(position).copied().unwrap_or(0);
        let mut seen = 0_usize;
        let mut next = None;
        for child in &node.children {
            if child.name == name {
                if seen == wanted {
                    next = Some(child);
                    break;
                }
                seen += 1;
            }
        }
        node = next?;
    }
    Some(node)
}

impl ReportContent for FakeContent {
    fn compare_image(&mut self, _image_path: &str) -> Result<DiffResult, String> {
        Ok(diff(
            &TreePair::new(&self.inner_new, &self.inner_old),
            &CompareOptions::new(),
        ))
    }

    fn node_value(&self, _image: Option<&str>, side: Side, at: &NodeAddress) -> Option<NodeValue> {
        let root = match side {
            Side::New => &self.inner_new,
            Side::Old => &self.inner_old,
        };
        find_addressed(root, at).map(|node| NodeValue::from_wz(&node.value))
    }

    fn node_children(&self, _image: Option<&str>, side: Side, at: &NodeAddress) -> Vec<String> {
        let root = match side {
            Side::New => &self.inner_new,
            Side::Old => &self.inner_old,
        };
        find_addressed(root, at).map_or_else(Vec::new, |node| {
            node.children
                .iter()
                .map(|child| child.name.clone())
                .collect()
        })
    }

    fn canvas_png(
        &mut self,
        _image: Option<&str>,
        side: Side,
        at: &NodeAddress,
    ) -> Option<Vec<u8>> {
        let key = (matches!(side, Side::New), at.path.clone());
        self.cache.get(&key).cloned()
    }

    fn sound_bytes(
        &mut self,
        _image: Option<&str>,
        _side: Side,
        _at: &NodeAddress,
    ) -> Option<Vec<u8>> {
        None
    }
}

fn header() -> ReportHeader {
    ReportHeader {
        title: "Mob".to_owned(),
        new_file_name: "Mob.wz".to_owned(),
        new_size: 1000,
        new_version: "95".to_owned(),
        old_file_name: "Mob_old.wz".to_owned(),
        old_size: 990,
        old_version: "95".to_owned(),
        timestamp: "2025-01-02 03:04:05".to_owned(),
    }
}

impl FakeContent {
    fn with(inner_new: WzNode, inner_old: WzNode) -> Self {
        Self {
            inner_new,
            inner_old,
            cache: HashMap::new(),
        }
    }
}

fn difference(path: &str, kind: DifferenceKind, image: bool) -> Difference {
    Difference {
        path: path.to_owned(),
        kind,
        old: None,
        new: None,
        image,
        indices: vec![0; path.split('/').count()],
    }
}

fn fake_content() -> FakeContent {
    let (inner_new, inner_old) = inner_pair();
    let png_new = wcr_core::encode_rgba8(
        2,
        2,
        &[255, 0, 0, 255, 0, 0, 255, 255, 0, 0, 0, 0, 1, 1, 1, 255],
    )
    .expect("png");
    let png_old = wcr_core::encode_rgba8(
        2,
        2,
        &[0, 255, 0, 255, 0, 0, 255, 255, 0, 0, 0, 0, 1, 1, 1, 255],
    )
    .expect("png");
    let mut cache = HashMap::new();
    cache.insert((true, "icon".to_owned()), png_new);
    cache.insert((false, "icon".to_owned()), png_old);
    FakeContent {
        inner_new,
        inner_old,
        cache,
    }
}

#[test]
fn html_report_matches_golden() {
    let (new_root, old_root) = container_pair();
    let result = diff(&TreePair::new(&new_root, &old_root), &CompareOptions::new());
    let mut content = fake_content();
    let options = ReportOptions {
        output_png: true,
        output_added_img: false,
        output_removed_img: false,
        asset_policy: AssetPolicy::Path,
        custom_css: None,
        colors: ColorTable::default(),
        png: wcr_core::compare::tree::PngComparison::SizeAndDataLength,
        resolve_png_link: true,
    };
    let outcome = build_report(&mut content, &header(), &options, &result.differences);
    for file in &outcome.files {
        let name = file
            .path
            .trim_start_matches("Mob_")
            .replace('/', "_")
            .replace("Mob.html", "report_page.html")
            .replace("index.html", "report_index.html")
            .replace("style.css", "report_style.css");
        check_in(&golden_dir(), &name, &file.bytes);
    }
}

/// M1 회귀 — 목차 앵커 번호는 본문에 표가 실제로 나오는 항목만 센다.
#[test]
fn toc_links_match_the_tables_that_exist() {
    let (inner_new, inner_old) = inner_pair();
    let mut content = FakeContent::with(inner_new, inner_old);
    let options = ReportOptions {
        output_added_img: true,
        ..ReportOptions::default()
    };
    let diffs = vec![
        difference("Sub", DifferenceKind::Added, false),
        difference("Sub/A.img", DifferenceKind::Added, true),
        difference("Sub/B.img", DifferenceKind::Added, true),
    ];
    let outcome = build_report(&mut content, &header(), &options, &diffs);
    let page = outcome
        .file("Mob.html")
        .and_then(ReportFile::text_ok)
        .expect("Mob.html");
    // 디렉터리 행은 링크가 없고 번호를 소모하지 않는다.
    assert!(page.contains("<tr><td>Sub</td></tr>"), "{page}");
    assert!(
        page.contains("<a name=\"m_1_0\" href=\"#a_1_0\">Sub/A.img</a>"),
        "{page}"
    );
    assert!(
        page.contains("<a name=\"m_1_1\" href=\"#a_1_1\">Sub/B.img</a>"),
        "{page}"
    );
    assert!(!page.contains("a_1_2"), "끊어진 링크: {page}");
    assert!(page.contains("<a name=\"a_1_0\">Sub/A.img</a>"), "{page}");
    assert!(page.contains("<a name=\"a_1_1\">Sub/B.img</a>"), "{page}");
}

/// M2 회귀 — 같은 부모 아래 중복 이름 노드는 **그 형제의 값**을 쓴다.
#[test]
fn added_image_dump_table_uses_each_duplicate_sibling_value() {
    let (inner_new, inner_old) = inner_pair();
    let mut content = FakeContent::with(inner_new, inner_old);
    let options = ReportOptions {
        output_added_img: true,
        ..ReportOptions::default()
    };
    let outcome = build_report(
        &mut content,
        &header(),
        &options,
        &[difference("New.img", DifferenceKind::Added, true)],
    );
    let page = outcome
        .file("Mob.html")
        .and_then(ReportFile::text_ok)
        .expect("Mob.html");
    assert!(
        page.contains("<td>dup</td><td><span title=\"Int32\">1</span></td>"),
        "{page}"
    );
    assert!(
        page.contains("<td>dup</td><td><span title=\"Int32\">2</span></td>"),
        "dup=2 행이 없거나 값이 틀리다: {page}"
    );
}

/// M4 회귀 — `<dir>`·`<null>`은 HTML 태그가 아니라 글자로 보여야 한다.
#[test]
fn report_escapes_dir_and_null_placeholders() {
    let mut new_root = WzNode::directory("X.img");
    new_root.push(WzNode::directory("folder"));
    new_root.push(WzNode::new("nothing", WzValue::Null));
    let mut content = FakeContent::with(new_root, WzNode::directory("X.img"));
    let options = ReportOptions {
        output_added_img: true,
        ..ReportOptions::default()
    };
    let outcome = build_report(
        &mut content,
        &header(),
        &options,
        &[difference("X.img", DifferenceKind::Added, true)],
    );
    let page = outcome
        .file("Mob.html")
        .and_then(ReportFile::text_ok)
        .expect("Mob.html");
    assert!(page.contains("&lt;dir&gt;"), "{page}");
    assert!(page.contains("&lt;null&gt;"), "{page}");
    assert!(!page.contains("<td><dir></td>"), "{page}");
    assert!(!page.contains("<td><null></td>"), "{page}");
}

/// Minor 6 회귀 — 스킵 분기가 실제로 밟히는지(픽스처에 `String.wz` 노드가 있다).
#[test]
fn skip_hides_the_named_container() {
    let image = |checksum: i32| {
        WzValue::Image(wcr_wz::WzImageRef {
            offset: 0,
            size: 10,
            checksum,
            hashed_offset: 0,
            hashed_offset_position: 0,
            file_index: 0,
        })
    };
    let mut new_root = WzNode::directory("Data");
    new_root.push(WzNode::new("String.wz", image(2)));
    let mut old_root = WzNode::directory("Data");
    old_root.push(WzNode::new("String.wz", image(1)));
    let without_skip = diff(&TreePair::new(&new_root, &old_root), &CompareOptions::new());
    assert!(
        without_skip
            .differences
            .iter()
            .any(|difference| difference.path.starts_with("String.wz")),
        "스킵 없이는 String.wz가 나와야 한다: {:?}",
        without_skip.differences
    );
    let mut options = CompareOptions::new();
    options.skip.push("String.wz".to_owned());
    let skipped = diff(&TreePair::new(&new_root, &old_root), &options);
    assert!(
        !skipped
            .differences
            .iter()
            .any(|difference| difference.path.starts_with("String.wz")),
        "스킵이 걸리지 않았다: {:?}",
        skipped.differences
    );
}

#[test]
fn hash_asset_policy_uses_md5_names() {
    let options = ReportOptions {
        asset_policy: AssetPolicy::Hash,
        ..ReportOptions::default()
    };
    let (new_root, old_root) = container_pair();
    let result = diff(&TreePair::new(&new_root, &old_root), &CompareOptions::new());
    let mut content = fake_content();
    // 캔버스 압축 길이를 다르게 해 PNG 행이 나오게 한다.
    if let Some(node) = content.inner_old.find_mut("icon") {
        node.value = WzValue::Canvas(canvas(2, 2, 14));
    }
    let outcome = build_report(&mut content, &header(), &options, &result.differences);
    let page = outcome
        .files
        .iter()
        .find(|file| file.path == "Mob.html")
        .and_then(ReportFile::text_ok)
        .unwrap_or_default();
    // MD5(경로) 32자 + `_new.png`.
    assert!(
        page.contains("_new.png") && page.contains("_old.png"),
        "{page}"
    );
    let name = page
        .split("src=\"Mob_files/")
        .nth(1)
        .and_then(|rest| rest.split('"').next())
        .expect("PNG 이름");
    assert_eq!(name.len(), "0123456789abcdef0123456789abcdef_new.png".len());
}

trait TextOk {
    fn text_ok(&self) -> Option<&str>;
}

impl TextOk for ReportFile {
    fn text_ok(&self) -> Option<&str> {
        std::str::from_utf8(&self.bytes).ok()
    }
}

/// XML 덤프 소스 — 페이지 PNG를 고정 바이트로 준다.
struct FakeBinaries;

impl XmlBinarySource for FakeBinaries {
    fn canvas_page_png(&self, _node_path: &str, page: usize) -> Option<Vec<u8>> {
        Some(vec![b'P', b'N', b'G', page as u8])
    }

    fn sound_bytes(&self, _node_path: &str) -> Option<Vec<u8>> {
        Some(vec![1, 2, 3])
    }

    fn raw_data_bytes(&self, _node_path: &str) -> Option<Vec<u8>> {
        Some(vec![4, 5, 6])
    }

    fn video_bytes(&self, _node_path: &str) -> Option<Vec<u8>> {
        Some(vec![7, 8])
    }
}

#[test]
fn xml_dump_matches_golden() {
    let mut root = WzNode::directory("01002000.img");
    let mut info = WzNode::directory("info");
    info.push(WzNode::int("reqLevel", 10));
    info.push(WzNode::new("origin", WzValue::Vector { x: 1, y: 2 }));
    info.push(WzNode::new("icon", WzValue::Canvas(canvas(2, 2, 12))));
    root.push(info);
    root.push(WzNode::string("name", "빨간 모자"));
    root.push(WzNode::new(
        "area",
        WzValue::Convex {
            points: vec![(0, 0), (2, 0), (1, 3)],
        },
    ));
    root.push(WzNode::new("uol", WzValue::Uol("../info/icon".to_owned())));

    let xml = dump_as_xml(&root, &XmlDumpOptions::default(), &FakeBinaries);
    check_in(&export_dir(), "xml_dump.xml", xml.as_bytes());
}
