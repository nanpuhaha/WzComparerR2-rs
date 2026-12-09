//! XML 덤프 (EXP-01) — 원본 `Wz_Node.DumpAsXml(writer, filterTags)` 이식.
//!
//! # 원본과 같은 것
//!
//! * 태그는 **값의 .NET 형식 이름을 소문자로** 쓴 것과 같다: `dir`(값 없음·이미지),
//!   `png`, `uol`, `vector`, `sound`, `convex`, `rawdata`, `video`, `int16`, `int32`,
//!   `uint32`, `int64`, `boolean`, `single`, `double`, `string`.
//! * `png`는 `name`·`width`·`height`·`format`·`scale`·`pages`와 페이지별 `value`,
//!   `value2`, …(base64 PNG)를 쓴다.
//! * `vector`는 `value="x, y"`, `convex`는 점마다 `<vector value="x, y">`.
//! * `sound`/`rawdata`/`video`는 base64 `value`(rawdata·video는 `length`도).
//! * `filterTags`는 **태그 이름**으로 거르고, 걸린 노드는 자식과 함께 통째로 빠진다.
//! * 들여쓰기 2칸, 빈 요소는 `<tag ... />`, 문서 머리말
//!   `<?xml version="1.0" encoding="utf-8" standalone="yes"?>`.
//!
//! # 원본과 다른 점 (의도)
//!
//! * 줄바꿈은 `\n`으로 고정한다(원본은 `Environment.NewLine`).
//! * `byte[]` 값은 XML 이름으로 쓸 수 없어 `byte_array`로 낸다(원본은 깨진 XML을 냈다).
//! * 소수 표기는 .NET `ToString()`처럼 `Single` 7자리·`Double` 15자리 유효숫자다.

use wcr_wz::{WzNode, WzValue};

/// 덤프 옵션.
#[derive(Debug, Clone, Default)]
pub struct XmlDumpOptions {
    /// 출력하지 않을 태그 이름(소문자, 예: `"int32"`).
    pub filter_tags: Vec<String>,
}

impl XmlDumpOptions {
    fn filters(&self, tag: &str) -> bool {
        self.filter_tags
            .iter()
            .any(|filter| filter.trim().eq_ignore_ascii_case(tag))
    }
}

/// 캔버스·사운드의 원본 바이트를 주는 소스(디스크를 모르는 계층 유지).
///
/// `node_path`는 덤프 루트 기준 `/` 경로다(루트 자체는 `""`).
pub trait XmlBinarySource {
    /// 캔버스 `page`를 PNG로 인코드한 바이트.
    fn canvas_page_png(&self, node_path: &str, page: usize) -> Option<Vec<u8>>;
    /// 사운드 바이트(MP3 또는 합성 WAV).
    fn sound_bytes(&self, node_path: &str) -> Option<Vec<u8>>;
    /// `RawData` 바이트.
    fn raw_data_bytes(&self, node_path: &str) -> Option<Vec<u8>>;
    /// 동영상 바이트.
    fn video_bytes(&self, node_path: &str) -> Option<Vec<u8>>;
}

/// 바이트를 주지 않는 소스(픽스처·태그 검사용).
#[derive(Debug, Clone, Copy, Default)]
pub struct NoBinary;

impl XmlBinarySource for NoBinary {
    fn canvas_page_png(&self, _node_path: &str, _page: usize) -> Option<Vec<u8>> {
        None
    }

    fn sound_bytes(&self, _node_path: &str) -> Option<Vec<u8>> {
        None
    }

    fn raw_data_bytes(&self, _node_path: &str) -> Option<Vec<u8>> {
        None
    }

    fn video_bytes(&self, _node_path: &str) -> Option<Vec<u8>> {
        None
    }
}

/// XML 문서 하나를 만든다(`node`가 루트).
#[must_use]
pub fn dump_as_xml(
    node: &WzNode,
    options: &XmlDumpOptions,
    binaries: &dyn XmlBinarySource,
) -> String {
    let mut out = String::from("<?xml version=\"1.0\" encoding=\"utf-8\" standalone=\"yes\"?>\n");
    write_node(&mut out, node, "", 0, options, binaries);
    out
}

/// 노드 하나를 쓴다. 거른 자식만 있어 아무것도 안 썼으면 `false`.
fn write_node(
    out: &mut String,
    node: &WzNode,
    path: &str,
    depth: usize,
    options: &XmlDumpOptions,
    binaries: &dyn XmlBinarySource,
) -> bool {
    let tag = tag_of(&node.value);
    if options.filters(tag) {
        return false;
    }
    let indent = "  ".repeat(depth);
    out.push_str(&indent);
    out.push('<');
    out.push_str(tag);
    out.push_str(" name=\"");
    escape_attr(out, &node.name);
    out.push('"');

    match &node.value {
        WzValue::Canvas(canvas) => {
            out.push_str(&format!(
                " width=\"{}\" height=\"{}\" format=\"{}\" scale=\"{}\" pages=\"{}\"",
                canvas.width, canvas.height, canvas.format, canvas.scale, canvas.pages
            ));
            let pages = canvas.actual_pages().max(1) as usize;
            for page in 0..pages {
                let attribute = if page == 0 {
                    "value".to_owned()
                } else {
                    format!("value{}", page + 1)
                };
                out.push(' ');
                out.push_str(&attribute);
                out.push_str("=\"");
                if let Some(bytes) = binaries.canvas_page_png(path, page) {
                    out.push_str(&base64_encode(&bytes));
                }
                out.push('"');
            }
        }
        WzValue::Uol(url) => {
            out.push_str(" value=\"");
            escape_attr(out, url);
            out.push('"');
        }
        WzValue::Vector { x, y } => {
            out.push_str(" value=\"");
            escape_attr(out, &format!("{x}, {y}"));
            out.push('"');
        }
        WzValue::Sound(_sound) => {
            out.push_str(" value=\"");
            if let Some(bytes) = binaries.sound_bytes(path) {
                out.push_str(&base64_encode(&bytes));
            }
            out.push('"');
        }
        WzValue::Convex { .. } => {}
        WzValue::RawData(data) => {
            out.push_str(&format!(" length=\"{}\" value=\"", data.data_length));
            if let Some(bytes) = binaries.raw_data_bytes(path) {
                out.push_str(&base64_encode(&bytes));
            }
            out.push('"');
        }
        WzValue::Video(video) => {
            out.push_str(&format!(" length=\"{}\" value=\"", video.data_length));
            if let Some(bytes) = binaries.video_bytes(path) {
                out.push_str(&base64_encode(&bytes));
            }
            out.push('"');
        }
        WzValue::None | WzValue::Null | WzValue::Image(_) | WzValue::MsImage(_) => {}
        other => {
            out.push_str(" value=\"");
            escape_attr(out, &scalar_text(other));
            out.push('"');
        }
    }

    let convex_points = match &node.value {
        WzValue::Convex { points } => points.len(),
        _ => 0,
    };
    if node.children.is_empty() && convex_points == 0 {
        out.push_str(" />\n");
        return true;
    }
    let open_len = out.len();
    out.push_str(">\n");
    let mut wrote_child = false;
    if let WzValue::Convex { points } = &node.value {
        for (x, y) in points {
            out.push_str(&"  ".repeat(depth + 1));
            out.push_str(&format!("<vector value=\"{x}, {y}\" />\n"));
            wrote_child = true;
        }
    }
    for child in &node.children {
        let child_path = if path.is_empty() {
            child.name.clone()
        } else {
            format!("{path}/{}", child.name)
        };
        wrote_child |= write_node(out, child, &child_path, depth + 1, options, binaries);
    }
    if !wrote_child {
        // 거른 자식만 있었다 — 원본 XmlWriter처럼 빈 요소로 닫는다.
        out.truncate(open_len);
        out.push_str(" />\n");
        return true;
    }
    out.push_str(&indent);
    out.push_str("</");
    out.push_str(tag);
    out.push_str(">\n");
    true
}

/// 값의 .NET 형식 이름(소문자) — XML 태그.
#[must_use]
pub fn tag_of(value: &WzValue) -> &'static str {
    match value {
        WzValue::None | WzValue::Null | WzValue::Image(_) | WzValue::MsImage(_) => "dir",
        WzValue::Canvas(_) => "png",
        WzValue::Uol(_) => "uol",
        WzValue::Vector { .. } => "vector",
        WzValue::Sound(_) => "sound",
        WzValue::Convex { .. } => "convex",
        WzValue::RawData(_) => "rawdata",
        WzValue::Video(_) => "video",
        WzValue::Short(_) => "int16",
        WzValue::Int(_) => "int32",
        WzValue::UInt(_) => "uint32",
        WzValue::Long(_) => "int64",
        WzValue::Bool(_) => "boolean",
        WzValue::Float(_) => "single",
        WzValue::Double(_) => "double",
        WzValue::String(_) | WzValue::Lua(_) => "string",
        WzValue::Raw(_) => "byte_array",
        WzValue::Pixels { .. } => "pixels",
    }
}

fn scalar_text(value: &WzValue) -> String {
    match value {
        WzValue::Short(v) => v.to_string(),
        WzValue::Int(v) => v.to_string(),
        WzValue::UInt(v) => v.to_string(),
        WzValue::Long(v) => v.to_string(),
        WzValue::Bool(v) => if *v { "True" } else { "False" }.to_owned(),
        WzValue::Float(v) => crate::compare::report::format_general(f64::from(*v), 7),
        WzValue::Double(v) => crate::compare::report::format_general(*v, 15),
        WzValue::String(v) | WzValue::Lua(v) => v.clone(),
        WzValue::Raw(bytes) => format!("System.Byte[{}]", bytes.len()),
        WzValue::Pixels { width, height, .. } => format!("{width}x{height}"),
        _ => String::new(),
    }
}

fn escape_attr(out: &mut String, text: &str) {
    for ch in text.chars() {
        match ch {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&apos;"),
            '\n' => out.push_str("&#xA;"),
            '\r' => out.push_str("&#xD;"),
            '\t' => out.push_str("&#x9;"),
            // XML 1.0은 #x9/#xA/#xD 밖의 C0 제어 문자를 **문자 자체로도 참조로도** 허용하지 않는다.
            // 그대로 쓰면(`&#x1;`) 표준 파서가 `reference to invalid character number`로 거절한다.
            other if !is_xml10_char(other) => out.push('\u{FFFD}'),
            other => out.push(other),
        }
    }
}

/// XML 1.0 `Char` 생산식에 드는 문자인가.
fn is_xml10_char(ch: char) -> bool {
    matches!(ch as u32, 0x9 | 0xA | 0xD | 0x20..=0xD7FF | 0xE000..=0xFFFD | 0x1_0000..=0x10_FFFF)
}

/// 표준 base64(패딩 포함).
#[must_use]
pub fn base64_encode(data: &[u8]) -> String {
    const ALPHABET: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(data.len().div_ceil(3) * 4);
    for chunk in data.chunks(3) {
        let b0 = u32::from(chunk[0]);
        let b1 = u32::from(*chunk.get(1).unwrap_or(&0));
        let b2 = u32::from(*chunk.get(2).unwrap_or(&0));
        let triple = (b0 << 16) | (b1 << 8) | b2;
        out.push(ALPHABET[(triple >> 18) as usize & 0x3F] as char);
        out.push(ALPHABET[(triple >> 12) as usize & 0x3F] as char);
        if chunk.len() > 1 {
            out.push(ALPHABET[(triple >> 6) as usize & 0x3F] as char);
        } else {
            out.push('=');
        }
        if chunk.len() > 2 {
            out.push(ALPHABET[triple as usize & 0x3F] as char);
        } else {
            out.push('=');
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use wcr_wz::{WzCanvas, WzNode, WzValue};

    use super::{NoBinary, XmlDumpOptions, base64_encode, dump_as_xml, tag_of};

    #[test]
    fn base64_matches_rfc4648_vectors() {
        assert_eq!(base64_encode(b""), "");
        assert_eq!(base64_encode(b"f"), "Zg==");
        assert_eq!(base64_encode(b"fo"), "Zm8=");
        assert_eq!(base64_encode(b"foo"), "Zm9v");
        assert_eq!(base64_encode(b"foobar"), "Zm9vYmFy");
    }

    #[test]
    fn tags_follow_clr_type_names() {
        assert_eq!(tag_of(&WzValue::Int(1)), "int32");
        assert_eq!(tag_of(&WzValue::Short(1)), "int16");
        assert_eq!(tag_of(&WzValue::UInt(1)), "uint32");
        assert_eq!(tag_of(&WzValue::Long(1)), "int64");
        assert_eq!(tag_of(&WzValue::Bool(true)), "boolean");
        assert_eq!(tag_of(&WzValue::Float(1.0)), "single");
        assert_eq!(tag_of(&WzValue::Double(1.0)), "double");
        assert_eq!(tag_of(&WzValue::String("x".into())), "string");
        assert_eq!(tag_of(&WzValue::None), "dir");
    }

    #[test]
    fn dumps_nested_tree_with_attributes_and_escaping() {
        let mut root = WzNode::directory("000.img");
        root.push(WzNode::int("x", 5));
        root.push(WzNode::string("label", "a<b&\"c\""));
        let mut child = WzNode::directory("info");
        child.push(WzNode::new("origin", WzValue::Vector { x: 1, y: 2 }));
        root.push(child);

        let xml = dump_as_xml(&root, &XmlDumpOptions::default(), &NoBinary);
        let expected = concat!(
            "<?xml version=\"1.0\" encoding=\"utf-8\" standalone=\"yes\"?>\n",
            "<dir name=\"000.img\">\n",
            "  <int32 name=\"x\" value=\"5\" />\n",
            "  <string name=\"label\" value=\"a&lt;b&amp;&quot;c&quot;\" />\n",
            "  <dir name=\"info\">\n",
            "    <vector name=\"origin\" value=\"1, 2\" />\n",
            "  </dir>\n",
            "</dir>\n"
        );
        assert_eq!(xml, expected);
    }

    #[test]
    fn png_writes_pages_and_base64() {
        let canvas = WzCanvas {
            width: 1,
            height: 1,
            format: 2,
            scale: 0,
            pages: 2,
            unknown1: 0,
            data_offset: 0,
            data_length: 9,
        };
        let root = WzNode::new("icon", WzValue::Canvas(canvas));
        struct Source;
        impl super::XmlBinarySource for Source {
            fn canvas_page_png(&self, _path: &str, page: usize) -> Option<Vec<u8>> {
                Some(vec![b'P', b'N', b'G', page as u8])
            }
            fn sound_bytes(&self, _path: &str) -> Option<Vec<u8>> {
                None
            }
            fn raw_data_bytes(&self, _path: &str) -> Option<Vec<u8>> {
                None
            }
            fn video_bytes(&self, _path: &str) -> Option<Vec<u8>> {
                None
            }
        }
        let xml = dump_as_xml(&root, &XmlDumpOptions::default(), &Source);
        assert!(xml.contains(
            "<png name=\"icon\" width=\"1\" height=\"1\" format=\"2\" scale=\"0\" pages=\"2\""
        ));
        assert!(xml.contains("value=\"UE5HAA==\""));
        assert!(xml.contains("value2=\"UE5HAQ==\""));
        assert!(xml.ends_with(" />\n"), "{xml}");
    }

    #[test]
    fn filter_tags_drop_node_and_children() {
        let mut root = WzNode::directory("root");
        let mut child = WzNode::directory("dir");
        child.push(WzNode::int("x", 1));
        root.push(child);
        root.push(WzNode::int("y", 2));

        let xml = dump_as_xml(
            &root,
            &XmlDumpOptions {
                filter_tags: vec!["int32".to_owned()],
            },
            &NoBinary,
        );
        assert!(!xml.contains("name=\"x\""));
        assert!(!xml.contains("name=\"y\""));
        assert!(xml.contains("<dir name=\"dir\" />"));
    }

    #[test]
    fn control_characters_do_not_break_xml10() {
        // M7 회귀 — `&#x1;` 같은 참조는 XML 1.0에서 금지라 표준 파서가 거절한다.
        let mut root = WzNode::directory("root");
        root.push(WzNode::string("bad", "a\u{1}b\u{0}c\u{000B}"));
        let xml = dump_as_xml(&root, &XmlDumpOptions::default(), &NoBinary);
        assert!(!xml.contains("&#x1;"), "{xml}");
        assert!(!xml.contains("&#x0;"), "{xml}");
        assert!(!xml.contains('\u{1}'), "{xml}");
        assert!(xml.contains('\u{FFFD}'), "{xml}");
        // 탭·줄바꿈·캐리지 리턴은 문자 참조로 살아 있다(XML 1.0 허용).
        let xml = dump_as_xml(
            &WzNode::string("sp", "a\tb\nc\rd"),
            &XmlDumpOptions::default(),
            &NoBinary,
        );
        assert!(
            xml.contains("&#x9;") && xml.contains("&#xA;") && xml.contains("&#xD;"),
            "{xml}"
        );
    }

    #[test]
    fn convex_points_become_vector_children() {
        let node = WzNode::new(
            "area",
            WzValue::Convex {
                points: vec![(1, 2), (3, 4)],
            },
        );
        let xml = dump_as_xml(&node, &XmlDumpOptions::default(), &NoBinary);
        let expected = concat!(
            "<convex name=\"area\">\n",
            "  <vector value=\"1, 2\" />\n",
            "  <vector value=\"3, 4\" />\n",
            "</convex>\n"
        );
        assert!(xml.ends_with(expected), "{xml}");
    }

    #[test]
    fn float_formatting_follows_dotnet_g() {
        let mut root = WzNode::directory("root");
        root.push(WzNode::new("f", WzValue::Float(1.5)));
        root.push(WzNode::new("d", WzValue::Double(0.1)));
        root.push(WzNode::new("b", WzValue::Bool(false)));
        let xml = dump_as_xml(&root, &XmlDumpOptions::default(), &NoBinary);
        assert!(xml.contains("<single name=\"f\" value=\"1.5\" />"), "{xml}");
        assert!(xml.contains("<double name=\"d\" value=\"0.1\" />"), "{xml}");
        assert!(
            xml.contains("<boolean name=\"b\" value=\"False\" />"),
            "{xml}"
        );
    }
}
