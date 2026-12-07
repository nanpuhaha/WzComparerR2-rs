//! 텍스트 `.img` 파서(WZ-06): V1(`#Property`)·V2(`Root`)·`.txt` 원문.
//!
//! # 원본 대조
//!
//! * `Wz_Image.cs`의 `TextImageReaderV1`, `TextImageReaderV2`, `RawTextReader`와 판별 순서
//!   (`TryExtract`: `.txt` → V1 → V2 → 바이너리).
//! * `WzStreamReader.cs`의 줄·들여쓰기 읽기(`ReadLine`, `SkipLine`, `ReadRepeatChars`,
//!   `ReadUntilWhitespace`). 원본은 `StreamReader`(UTF-8, BOM 감지)를 쓰므로 여기서도 UTF-8로
//!   읽고 잘못된 바이트는 치환 문자로 바꾼다.
//!
//! # 형식 요약
//!
//! * **V1**: 첫 줄이 `#Property`, 그 뒤는 `키 = 값` 줄과 `키 = {` … `}` 블록.
//!   주석은 `#`, `'`, `/`로 시작하는 줄. 값 앞에 `!l`(정수)·`!s`(문자열)·`[UOL]`(링크) 표시가 붙는다.
//! * **V2**: `Root <Property>` 노드가 루트. 노드는 `\t` 들여쓰기 + `이름 <타입> [값]`.
//!   `Canvas`/`Sound`/`UOL`/`Convex`/`RawData`/`Unknown` 타입은 원본도 지원하지 않아
//!   [`WzError::Unsupported`]로 알린다(조용히 빈 노드를 만들지 않는다).
//!
//! # 값 매핑
//!
//! C#은 값이 없는 노드의 `Value`를 `null`로 둔다. Rust 쪽 [`WzValue`]에서는 값을 가질 수 있는
//! 노드가 `Null`을, 디렉터리(자식을 갖는) 노드가 `None`을 쓴다.

use crate::error::{Result, WzError};
use crate::node::{WzNode, WzValue};

/// 텍스트 V1 서명.
pub(crate) const SIGNATURE_V1: &[u8] = b"#Property";
/// 텍스트 V2 서명.
pub(crate) const SIGNATURE_V2: &[u8] = b"Root";

const UTF8_BOM: &[u8] = b"\xEF\xBB\xBF";

fn strip_bom(data: &[u8]) -> &[u8] {
    data.strip_prefix(UTF8_BOM).unwrap_or(data)
}

/// V1(`#Property`) 텍스트 이미지인가.
#[must_use]
pub(crate) fn is_v1(data: &[u8]) -> bool {
    strip_bom(data).starts_with(SIGNATURE_V1)
}

/// V2(`Root`) 텍스트 이미지인가.
#[must_use]
pub(crate) fn is_v2(data: &[u8]) -> bool {
    strip_bom(data).starts_with(SIGNATURE_V2)
}

/// 문자열을 문자 단위 커서로 읽는 리더(원본 `WzStreamReader`).
struct TextReader {
    chars: Vec<char>,
    position: usize,
    name: String,
}

impl TextReader {
    fn new(name: &str, data: &[u8]) -> Self {
        Self {
            chars: String::from_utf8_lossy(strip_bom(data)).chars().collect(),
            position: 0,
            name: name.to_owned(),
        }
    }

    fn eof(&self) -> bool {
        self.position >= self.chars.len()
    }

    fn peek(&self) -> Option<char> {
        self.chars.get(self.position).copied()
    }

    fn next_char(&mut self) -> Option<char> {
        let ch = self.peek()?;
        self.position += 1;
        Some(ch)
    }

    /// 줄 하나(개행 제외, `\r` 제거). 스트림 끝이면 `None`.
    fn read_line(&mut self) -> Option<String> {
        if self.eof() {
            return None;
        }
        let mut line = String::new();
        while let Some(ch) = self.next_char() {
            if ch == '\n' {
                if line.ends_with('\r') {
                    line.pop();
                }
                return Some(line);
            }
            line.push(ch);
        }
        if line.ends_with('\r') {
            line.pop();
        }
        Some(line)
    }

    fn skip_line(&mut self) {
        while let Some(ch) = self.next_char() {
            if ch == '\n' {
                break;
            }
        }
    }

    /// 공백이 아닌 문자까지 읽는다(원본 `ReadUntilWhitespace`).
    fn read_until_whitespace(&mut self) -> String {
        let mut text = String::new();
        while let Some(ch) = self.peek() {
            if ch.is_whitespace() {
                break;
            }
            text.push(ch);
            self.position += 1;
        }
        text
    }

    /// 같은 문자를 `max`개까지 읽고 읽은 수를 돌려준다(원본 `ReadRepeatChars`).
    fn read_repeat(&mut self, target: char, max: Option<usize>) -> usize {
        let mut count = 0;
        while self.peek() == Some(target) {
            self.position += 1;
            count += 1;
            if let Some(max) = max
                && count >= max
            {
                break;
            }
        }
        count
    }

    fn error(&self, message: impl std::fmt::Display) -> WzError {
        WzError::Format(format!(
            "{}: {message} (문자 위치 {})",
            self.name, self.position
        ))
    }
}

/// V1 텍스트 이미지를 파싱한다.
///
/// # Errors
///
/// `=`가 없는 줄, 중첩 상한 초과 등 형식이 어긋나면 [`WzError::Format`].
pub(crate) fn parse_v1(name: &str, data: &[u8]) -> Result<WzNode> {
    let mut reader = TextReader::new(name, data);
    reader.skip_line();
    let mut root = WzNode::directory(name);
    let mut nodes = 0_usize;
    read_property(&mut reader, &mut root, true, 0, &mut nodes)?;
    Ok(root)
}

fn read_property(
    reader: &mut TextReader,
    parent: &mut WzNode,
    is_top_level: bool,
    depth: usize,
    nodes: &mut usize,
) -> Result<()> {
    if depth > super::MAX_DEPTH {
        return Err(reader.error(format!("중첩이 상한({})을 넘는다", super::MAX_DEPTH)));
    }
    loop {
        let Some(line) = reader.read_line() else {
            return Ok(());
        };
        let trimmed = line.trim_matches([' ', '\t', '\r']);
        if trimmed.is_empty() {
            continue;
        }
        let first = trimmed.chars().next().unwrap_or(' ');
        if first == '#' || first == '\'' || first == '/' {
            continue;
        }
        if trimmed == "}" && !is_top_level {
            return Ok(());
        }
        let Some(equal) = find_unescaped(trimmed, '=') else {
            return Err(reader.error(format!(
                "속성 줄에 이스케이프되지 않은 '='가 없다: '{trimmed}'"
            )));
        };
        *nodes = nodes
            .checked_add(1)
            .ok_or_else(|| reader.error("노드 수가 넘친다"))?;
        if *nodes > super::MAX_NODES {
            return Err(reader.error(format!("노드 수가 상한({})을 넘는다", super::MAX_NODES)));
        }

        let key = unescape(trimmed[..equal].trim_matches([' ', '\t', '\r']));
        // 구조 토큰(`{`, `!l`, `!s`, `[UOL]`)은 `unescape` 전에 판별해 `\{`·`\!s`가 리터럴로 남게 한다.
        let raw_value = trimmed[equal + 1..].trim_matches([' ', '\t', '\r']);

        if raw_value.is_empty() {
            parent.children.push(WzNode::new(key, WzValue::Null));
        } else if raw_value == "{" {
            let mut child = WzNode::directory(key);
            read_property(reader, &mut child, false, depth + 1, nodes)?;
            parent.children.push(child);
        } else if let Some(rest) = raw_value.strip_prefix("!l") {
            let unescaped_rest = unescape(rest);
            let node = match unescaped_rest.trim().parse::<i64>() {
                Ok(number) => WzNode::new(key, WzValue::Long(number)),
                Err(_) => WzNode::string(key, unescape(raw_value)),
            };
            parent.children.push(node);
        } else if let Some(rest) = raw_value.strip_prefix("!s") {
            parent.children.push(WzNode::string(key, unescape(rest)));
        } else if let Some(rest) = raw_value.strip_prefix("[UOL]") {
            parent
                .children
                .push(WzNode::new(key, WzValue::Uol(unescape(rest))));
        } else {
            let value = unescape(raw_value);
            if value.is_empty() {
                parent.children.push(WzNode::new(key, WzValue::Null));
            } else if let Ok(number) = value.parse::<i32>() {
                parent.children.push(WzNode::int(key, number));
            } else if let Some(number) = parse_f32(&value) {
                parent
                    .children
                    .push(WzNode::new(key, WzValue::Float(number)));
            } else {
                parent.children.push(WzNode::string(key, value));
            }
        }
    }
}

/// 이스케이프(`\`)되지 않은 첫 `target` 위치(문자 인덱스).
fn find_unescaped(value: &str, target: char) -> Option<usize> {
    let mut escaped = false;
    for (index, ch) in value.char_indices() {
        if escaped {
            escaped = false;
        } else if ch == '\\' {
            escaped = true;
        } else if ch == target {
            return Some(index);
        }
    }
    None
}

/// `\x`를 `x`로 바꾼다(원본 `Unescape`).
fn unescape(value: &str) -> String {
    let mut result = String::with_capacity(value.len());
    let mut chars = value.chars();
    while let Some(ch) = chars.next() {
        if ch == '\\' {
            if let Some(next) = chars.next() {
                result.push(next);
            }
        } else {
            result.push(ch);
        }
    }
    result
}

/// C# `float.TryParse(NumberStyles.Float, InvariantCulture)`에 가까운 파서.
fn parse_f32(value: &str) -> Option<f32> {
    let text = value.trim();
    if text.is_empty() {
        return None;
    }
    // C#은 "Infinity"/"-Infinity"/"NaN"만 허용하며 "inf"/오버플로("1e500")는 거부한다.
    match text {
        "Infinity" | "+Infinity" => return Some(f32::INFINITY),
        "-Infinity" => return Some(f32::NEG_INFINITY),
        "NaN" => return Some(f32::NAN),
        _ => {}
    }
    if text.eq_ignore_ascii_case("inf")
        || text.eq_ignore_ascii_case("+inf")
        || text.eq_ignore_ascii_case("-inf")
        || text.eq_ignore_ascii_case("infinity")
        || text.eq_ignore_ascii_case("+infinity")
        || text.eq_ignore_ascii_case("-infinity")
        || text.eq_ignore_ascii_case("nan")
    {
        return None;
    }
    text.parse::<f32>().ok().filter(|v| v.is_finite())
}

/// C# `double.TryParse(NumberStyles.Float, InvariantCulture)`에 가까운 파서.
fn parse_f64(value: &str) -> Option<f64> {
    let text = value.trim();
    if text.is_empty() {
        return None;
    }
    match text {
        "Infinity" | "+Infinity" => return Some(f64::INFINITY),
        "-Infinity" => return Some(f64::NEG_INFINITY),
        "NaN" => return Some(f64::NAN),
        _ => {}
    }
    if text.eq_ignore_ascii_case("inf")
        || text.eq_ignore_ascii_case("+inf")
        || text.eq_ignore_ascii_case("-inf")
        || text.eq_ignore_ascii_case("infinity")
        || text.eq_ignore_ascii_case("+infinity")
        || text.eq_ignore_ascii_case("-infinity")
        || text.eq_ignore_ascii_case("nan")
    {
        return None;
    }
    text.parse::<f64>().ok().filter(|v| v.is_finite())
}

/// V2(`Root`) 텍스트 이미지의 노드 타입(원본 `TextImageReaderV2.NodeType`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum NodeType {
    Property,
    Canvas,
    Sound,
    Uol,
    Vector,
    Convex,
    Str,
    Empty,
    I2,
    I4,
    R4,
    R8,
    I8,
    Ui4,
    Bool,
    Unknown,
    RawData,
}

impl NodeType {
    fn parse(text: &str) -> Option<Self> {
        Some(match text {
            "<Property>" => Self::Property,
            "<Canvas>" => Self::Canvas,
            "<Sound>" => Self::Sound,
            "<UOL>" => Self::Uol,
            "<Vector>" => Self::Vector,
            "<Convex>" => Self::Convex,
            "<String>" => Self::Str,
            "<Empty>" => Self::Empty,
            "<I2>" => Self::I2,
            "<I4>" => Self::I4,
            "<R4>" => Self::R4,
            "<R8>" => Self::R8,
            "<I8>" => Self::I8,
            "<UI4>" => Self::Ui4,
            "<BOOL>" => Self::Bool,
            "<Unknown>" => Self::Unknown,
            "<RawData>" => Self::RawData,
            _ => return None,
        })
    }
}

/// 읽은 노드 하나.
struct TextNode {
    indent: usize,
    name: String,
    kind: NodeType,
    value: Option<WzValue>,
}

/// V2 텍스트 이미지를 파싱한다.
///
/// # Errors
///
/// 최상위 노드가 `Root <Property>`가 아니거나, 들여쓰기가 어긋나거나, 지원하지 않는
/// 노드 타입(`<Canvas>` 등)이나 값 형식이 나오면 실패한다.
pub(crate) fn parse_v2(name: &str, data: &[u8]) -> Result<WzNode> {
    let mut reader = TextReader::new(name, data);
    let first = read_node(&mut reader)?;
    if first.indent != 0 || first.name != "Root" {
        return Err(reader.error(format!(
            "알 수 없는 최상위 노드 '{}'(indent {})",
            first.name, first.indent
        )));
    }
    if first.kind != NodeType::Property {
        return Err(reader.error(format!(
            "최상위 노드 타입이 Property가 아니다({:?})",
            first.kind
        )));
    }

    let mut root = WzNode::directory(name);
    // `path[i]`는 들여쓰기 i 단계의 부모 노드 자식 색인이다. 0단계(Root)는 자리표시자다.
    let mut path: Vec<usize> = vec![0];
    let mut count = 0_usize;
    while !reader.eof() {
        let node = read_node(&mut reader)?;
        if node.indent == 0 {
            return Err(reader.error(format!("최상위 노드가 두 개 이상이다('{}')", node.name)));
        }
        if node.indent > super::MAX_DEPTH {
            return Err(reader.error(format!("중첩이 상한({})을 넘는다", super::MAX_DEPTH)));
        }
        while node.indent < path.len() {
            path.pop();
        }
        if node.indent != path.len() {
            return Err(reader.error(format!(
                "노드 '{}'의 들여쓰기 {}가 맞지 않는다(기대 {})",
                node.name,
                node.indent,
                path.len()
            )));
        }
        count = count
            .checked_add(1)
            .ok_or_else(|| reader.error("노드 수가 넘친다"))?;
        if count > super::MAX_NODES {
            return Err(reader.error(format!("노드 수가 상한({})을 넘는다", super::MAX_NODES)));
        }

        let parent = node_at(&mut root, &path[1..])
            .ok_or_else(|| reader.error(format!("부모 경로를 찾지 못했다: {:?}", path)))?;
        let value = node.value.unwrap_or(WzValue::None);
        let child_index = parent.children.len();
        parent.children.push(WzNode::new(node.name, value));
        if node.kind == NodeType::Property {
            path.push(child_index);
        }
    }
    Ok(root)
}

/// 루트 아래 자식 색인 경로의 마지막 노드(가변).
fn node_at<'a>(root: &'a mut WzNode, indices: &[usize]) -> Option<&'a mut WzNode> {
    let mut current = root;
    for &index in indices {
        current = current.children.get_mut(index)?;
    }
    Some(current)
}

/// 노드 한 줄을 읽는다(원본 `ReadNode`).
fn read_node(reader: &mut TextReader) -> Result<TextNode> {
    let indent = reader.read_repeat('\t', None);
    let name = reader.read_until_whitespace();
    if name.is_empty() {
        return Err(reader.error("노드 이름이 비었다"));
    }
    if reader.read_repeat(' ', None) == 0 {
        let next = reader.peek().unwrap_or('\0');
        return Err(reader.error(format!(
            "노드 이름 뒤에 공백이 필요하다(받은 문자 {next:?})"
        )));
    }
    let type_name = reader.read_until_whitespace();
    let Some(kind) = NodeType::parse(&type_name) else {
        return Err(reader.error(format!("알 수 없는 노드 타입 {type_name}")));
    };
    match kind {
        NodeType::Canvas
        | NodeType::Sound
        | NodeType::Uol
        | NodeType::Convex
        | NodeType::Unknown
        | NodeType::RawData => {
            return Err(WzError::Unsupported(format!(
                "{}: 텍스트 이미지 노드 타입 {type_name}은 원본도 지원하지 않는다",
                reader.name
            )));
        }
        _ => {}
    }

    if reader.peek() != Some('\t') {
        reader.skip_line();
        return Ok(TextNode {
            indent,
            name,
            kind,
            value: (kind == NodeType::Empty).then_some(WzValue::Null),
        });
    }
    let _ = reader.next_char();

    let value = match kind {
        NodeType::Empty => {
            reader.skip_line();
            Some(WzValue::Null)
        }
        NodeType::Property => {
            if reader.peek() == Some('[') {
                let flag = reader.read_line().unwrap_or_default();
                if flag != "[no_binary]" {
                    return Err(reader.error(format!("알 수 없는 Property 플래그 '{flag}'")));
                }
            } else {
                reader.skip_line();
            }
            None
        }
        NodeType::I2 => Some(WzValue::Short(parse_int_line::<i16>(reader, "I2")?)),
        NodeType::I4 => Some(WzValue::Int(parse_int_line::<i32>(reader, "I4")?)),
        NodeType::I8 => Some(WzValue::Long(parse_int_line::<i64>(reader, "I8")?)),
        NodeType::Ui4 => Some(WzValue::UInt(parse_int_line::<u32>(reader, "UI4")?)),
        NodeType::Bool => Some(WzValue::Bool(parse_int_line::<i16>(reader, "BOOL")? != 0)),
        NodeType::R4 => {
            let text = reader.read_line().unwrap_or_default();
            let number = parse_f32(&text)
                .ok_or_else(|| reader.error(format!("R4 값을 해석하지 못했다: '{text}'")))?;
            Some(WzValue::Float(number))
        }
        NodeType::R8 => {
            let text = reader.read_line().unwrap_or_default();
            let number = parse_f64(&text)
                .ok_or_else(|| reader.error(format!("R8 값을 해석하지 못했다: '{text}'")))?;
            Some(WzValue::Double(number))
        }
        NodeType::Str => Some(WzValue::String(read_string_value(reader, indent)?)),
        NodeType::Vector => {
            let text = reader.read_line().unwrap_or_default();
            let Some((x, y)) = text.split_once(',') else {
                return Err(reader.error(format!("Vector 값에 ','가 없다: '{text}'")));
            };
            let x = x
                .trim()
                .parse::<i32>()
                .map_err(|_| reader.error(format!("Vector x를 해석하지 못했다: '{x}'")))?;
            let y = y
                .trim()
                .parse::<i32>()
                .map_err(|_| reader.error(format!("Vector y를 해석하지 못했다: '{y}'")))?;
            Some(WzValue::Vector { x, y })
        }
        NodeType::Canvas
        | NodeType::Sound
        | NodeType::Uol
        | NodeType::Convex
        | NodeType::Unknown
        | NodeType::RawData => {
            return Err(WzError::Unsupported(format!(
                "{}: 텍스트 이미지 노드 타입 {kind:?}은 원본도 지원하지 않는다",
                reader.name
            )));
        }
    };

    Ok(TextNode {
        indent,
        name,
        kind,
        value,
    })
}

fn parse_int_line<T: std::str::FromStr>(reader: &mut TextReader, label: &str) -> Result<T> {
    let text = reader.read_line().unwrap_or_default();
    text.trim()
        .parse::<T>()
        .map_err(|_| reader.error(format!("{label} 값을 해석하지 못했다: '{text}'")))
}

/// `<String>` 값(여러 줄 `<Multi-Line/>` 지원).
fn read_string_value(reader: &mut TextReader, indent: usize) -> Result<String> {
    const MULTI_LINE_START: &str = "<Multi-Line/>";
    const MULTI_LINE_END: &str = "</Multi-Line>";

    let first = reader.read_line().unwrap_or_default();
    if first != MULTI_LINE_START {
        return Ok(first);
    }
    let mut text = String::new();
    let mut closed = false;
    while !reader.eof() {
        let indent_size = reader.read_repeat('\t', Some(indent + 1));
        if indent_size < indent + 1 {
            return Err(reader.error(format!(
                "여러 줄 문자열의 들여쓰기가 모자란다({indent_size} < {})",
                indent + 1
            )));
        }
        let line = reader.read_line().unwrap_or_default();
        if let Some(stripped) = line.strip_suffix(MULTI_LINE_END) {
            text.push_str(stripped);
            closed = true;
            break;
        }
        text.push_str(&line);
        text.push_str("\r\n");
    }
    if !closed {
        return Err(reader.error("<Multi-Line/> 문자열이 닫히지 않았다"));
    }
    Ok(text)
}

/// `.txt` 이미지: 본문 전체를 줄 단위로 이어 붙인다(원본 `RawTextReader`).
pub(crate) fn parse_txt(name: &str, data: &[u8]) -> WzNode {
    let mut reader = TextReader::new(name, data);
    let mut text = String::new();
    while let Some(line) = reader.read_line() {
        text.push_str(&line);
        text.push_str("\r\n");
    }
    WzNode::new(name, WzValue::Lua(text))
}

#[cfg(test)]
mod tests {
    use super::{is_v1, is_v2, parse_txt, parse_v1, parse_v2};
    use crate::crypto::KeyKind;
    use crate::image::WzImage;
    use crate::node::WzValue;

    #[test]
    fn signatures_are_detected_with_or_without_bom() {
        assert!(is_v1(b"#Property\r\n..."));
        assert!(is_v1("\u{feff}#Property\r\n...".as_bytes()));
        assert!(!is_v1(b"Root <Property>\r\n"));
        assert!(is_v2(b"Root <Property>\r\n"));
        assert!(is_v2("\u{feff}Root <Property>\r\n".as_bytes()));
        assert!(!is_v2(b"#Property"));
    }

    #[test]
    fn v1_reads_nested_blocks_and_values() {
        let text = "\u{feff}#Property\r\n\
# comment\r\n\
intVal = 42\r\n\
longVal = !l9000000000\r\n\
strVal = !shello\\=world\r\n\
floatVal = 1.5\r\n\
link = [UOL]../other\r\n\
nested = {\r\n\
\tinner = -3\r\n\
\t// skip me\r\n\
}\r\n\
emptyNode =\r\n\
tail = plain text\r\n";
        let root = parse_v1("Test.img", text.as_bytes()).expect("v1");
        assert_eq!(root.children.len(), 8);
        assert_eq!(
            root.find("intVal").map(|n| n.value.clone()),
            Some(WzValue::Int(42))
        );
        assert_eq!(
            root.find("longVal").map(|n| n.value.clone()),
            Some(WzValue::Long(9_000_000_000))
        );
        assert_eq!(
            root.find("strVal").map(|n| n.value.clone()),
            Some(WzValue::String("hello=world".to_owned()))
        );
        assert_eq!(
            root.find("floatVal").map(|n| n.value.clone()),
            Some(WzValue::Float(1.5))
        );
        assert_eq!(
            root.find("link").map(|n| n.value.clone()),
            Some(WzValue::Uol("../other".to_owned()))
        );
        let nested = root.find("nested").expect("nested");
        assert_eq!(
            nested.find("inner").map(|n| n.value.clone()),
            Some(WzValue::Int(-3))
        );
        assert_eq!(nested.children.len(), 1);
        assert_eq!(
            root.find("emptyNode").map(|n| n.value.clone()),
            Some(WzValue::Null)
        );
        assert_eq!(
            root.find("tail").map(|n| n.value.clone()),
            Some(WzValue::String("plain text".to_owned()))
        );
    }

    #[test]
    fn v1_checks_structural_tokens_before_unescape_and_rejects_inf() {
        let text = "\u{feff}#Property\r\n\
brace = \\{\r\n\
escapedStr = \\!sraw\r\n\
escapedLong = \\!l10\r\n\
escapedUol = \\[UOL]path\r\n\
infWord = inf\r\n\
hugeFloat = 1e500\r\n";
        let image = WzImage::parse(
            "Escaped.img",
            0,
            None,
            text.as_bytes().to_vec(),
            KeyKind::Bms,
        )
        .expect("bom v1 via WzImage::parse");
        assert_eq!(
            image.root.find("brace").map(|n| &n.value),
            Some(&WzValue::String("{".to_owned()))
        );
        assert_eq!(
            image.root.find("escapedStr").map(|n| &n.value),
            Some(&WzValue::String("!sraw".to_owned()))
        );
        assert_eq!(
            image.root.find("escapedLong").map(|n| &n.value),
            Some(&WzValue::String("!l10".to_owned()))
        );
        assert_eq!(
            image.root.find("escapedUol").map(|n| &n.value),
            Some(&WzValue::String("[UOL]path".to_owned()))
        );
        assert_eq!(
            image.root.find("infWord").map(|n| &n.value),
            Some(&WzValue::String("inf".to_owned()))
        );
        assert_eq!(
            image.root.find("hugeFloat").map(|n| &n.value),
            Some(&WzValue::String("1e500".to_owned()))
        );
    }

    #[test]
    fn v2_reads_indented_tree() {
        let text = "\u{feff}Root <Property>\r\n\
\tintVal <I4>\t7\r\n\
\tgroup <Property>\r\n\
\t\tshortVal <I2>\t-2\r\n\
\t\tname <String>\thello\r\n\
\t\tinner <Property>\r\n\
\t\t\tdeep <I8>\t9000000000\r\n\
\t\tvec <Vector>\t3,4\r\n\
\tflag <BOOL>\t1\r\n\
\tempty <Empty>\r\n";
        let image = WzImage::parse(
            "TestV2.img",
            0,
            None,
            text.as_bytes().to_vec(),
            KeyKind::Bms,
        )
        .expect("bom v2 via WzImage::parse");
        let root = &image.root;
        assert_eq!(root.children.len(), 4);
        assert_eq!(
            root.find("intVal").map(|n| n.value.clone()),
            Some(WzValue::Int(7))
        );
        let group = root.find("group").expect("group");
        assert_eq!(group.children.len(), 4);
        assert_eq!(
            group
                .find("inner")
                .and_then(|inner| inner.find("deep"))
                .map(|deep| deep.value.clone()),
            Some(WzValue::Long(9_000_000_000))
        );
        assert_eq!(
            group.find("shortVal").map(|n| n.value.clone()),
            Some(WzValue::Short(-2))
        );
        assert_eq!(
            group.find("name").map(|n| n.value.clone()),
            Some(WzValue::String("hello".to_owned()))
        );
        assert_eq!(
            group.find("vec").map(|n| n.value.clone()),
            Some(WzValue::Vector { x: 3, y: 4 })
        );
        assert_eq!(
            root.find("flag").map(|n| n.value.clone()),
            Some(WzValue::Bool(true))
        );
        assert_eq!(
            root.find("empty").map(|n| n.value.clone()),
            Some(WzValue::Null)
        );
    }

    #[test]
    fn v2_keeps_duplicate_sibling_properties_separate() {
        let text = "Root <Property>\r\n\
\tdup <Property>\r\n\
\t\ta <I4>\t1\r\n\
\tdup <Property>\r\n\
\t\tb <I4>\t2\r\n";
        let root = parse_v2("Dup.img", text.as_bytes()).expect("v2");
        let dups: Vec<_> = root.find_all("dup").collect();
        assert_eq!(dups.len(), 2);
        assert_eq!(dups[0].find("a").map(|n| &n.value), Some(&WzValue::Int(1)));
        assert!(dups[0].find("b").is_none());
        assert_eq!(dups[1].find("b").map(|n| &n.value), Some(&WzValue::Int(2)));
        assert!(dups[1].find("a").is_none());
    }

    #[test]
    fn v2_rejects_excessive_depth_and_unclosed_multiline() {
        let mut deep = String::from("Root <Property>\r\n");
        for depth in 1..=(crate::image::MAX_DEPTH + 1) {
            for _ in 0..depth {
                deep.push('\t');
            }
            deep.push_str("n <Property>\r\n");
        }
        assert!(parse_v2("Deep.img", deep.as_bytes()).is_err());

        let unclosed = "Root <Property>\r\n\tmsg <String>\t<Multi-Line/>\r\n\t\tfirst\r\n";
        assert!(parse_v2("Unclosed.img", unclosed.as_bytes()).is_err());
    }

    #[test]
    fn v2_rejects_unsupported_types() {
        let text = "Root <Property>\r\n\ticon <Canvas>\t\r\n";
        let err = parse_v2("Test.img", text.as_bytes()).unwrap_err();
        assert!(
            matches!(err, crate::error::WzError::Unsupported(_)),
            "{err}"
        );
    }

    #[test]
    fn v2_rejects_bad_indent() {
        let text = "Root <Property>\r\n\t\tdeep <I4>\t1\r\n";
        assert!(parse_v2("Test.img", text.as_bytes()).is_err());
    }

    #[test]
    fn txt_keeps_lines() {
        let node = parse_txt("Readme.txt", b"a\r\nb\nc");
        assert_eq!(node.value, WzValue::Lua("a\r\nb\r\nc\r\n".to_owned()));
    }
}
