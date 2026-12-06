//! 아주 작은 JSON 판독기 — 스파인 스켈레톤(`*.json`)용.
//!
//! 새 크레이트를 넣지 않기 위해 직접 둔다(이 저장소는 `inflate`·정규식·PNG 인코더도 직접
//! 구현해 왔다). 필요한 것은 스파인 파일이 쓰는 JSON의 전부이므로 다음만 지원한다.
//!
//! * 객체·배열·문자열(이스케이프 `\" \\ \/ \b \f \n \r \t \uXXXX`)·수·`true`/`false`/`null`
//! * 중첩 깊이 상한(손상 파일 방어)과 잔여 문자 검사
//!
//! 숫자는 `f64`로 읽고 호출자가 `f32`로 좁힌다(스파인 값은 모두 실수·정수 혼재).
//! 키 순서는 보존하지 않는다(스파인 로더도 이름으로 찾는다).

/// JSON 값.
#[derive(Debug, Clone, PartialEq)]
pub enum Json {
    /// `null`.
    Null,
    /// `true`/`false`.
    Bool(bool),
    /// 수.
    Number(f64),
    /// 문자열.
    String(String),
    /// 배열.
    Array(Vec<Json>),
    /// 객체(이름 → 값).
    Object(Vec<(String, Json)>),
}

impl Json {
    /// 객체에서 이름으로 찾는다.
    #[must_use]
    pub fn get(&self, key: &str) -> Option<&Self> {
        match self {
            Self::Object(entries) => entries
                .iter()
                .find(|(name, _)| name == key)
                .map(|(_, value)| value),
            _ => None,
        }
    }

    /// 객체 항목들.
    #[must_use]
    pub fn entries(&self) -> &[(String, Self)] {
        match self {
            Self::Object(entries) => entries,
            _ => &[],
        }
    }

    /// 배열 항목들(아니면 빈 슬라이스).
    #[must_use]
    pub fn items(&self) -> &[Self] {
        match self {
            Self::Array(items) => items,
            _ => &[],
        }
    }

    /// 수(정수도 `f64`로).
    #[must_use]
    pub fn as_f64(&self) -> Option<f64> {
        match self {
            Self::Number(value) => Some(*value),
            _ => None,
        }
    }

    /// 단정도 실수.
    #[must_use]
    pub fn as_f32(&self) -> Option<f32> {
        self.as_f64().map(|value| value as f32)
    }

    /// 문자열.
    #[must_use]
    pub fn as_str(&self) -> Option<&str> {
        match self {
            Self::String(value) => Some(value),
            _ => None,
        }
    }

    /// 참/거짓.
    #[must_use]
    pub fn as_bool(&self) -> Option<bool> {
        match self {
            Self::Bool(value) => Some(*value),
            _ => None,
        }
    }

    /// 숫자 배열을 `f32` 목록으로.
    #[must_use]
    pub fn floats(&self) -> Vec<f32> {
        self.items().iter().filter_map(Self::as_f32).collect()
    }
}

/// JSON을 읽는다.
///
/// # Errors
///
/// 문법이 틀렸거나 중첩이 너무 깊으면 사람이 읽을 수 있는 오류 문구를 돌려준다.
pub fn parse(text: &str) -> Result<Json, String> {
    let mut parser = Parser {
        bytes: text.as_bytes(),
        position: 0,
        depth: 0,
    };
    parser.skip_whitespace();
    let value = parser.value()?;
    parser.skip_whitespace();
    if parser.position != parser.bytes.len() {
        return Err(format!(
            "JSON 뒤에 남는 문자가 있다(위치 {})",
            parser.position
        ));
    }
    Ok(value)
}

/// 중첩 깊이 상한(스파인 파일은 8단계 안쪽이면 충분하다).
const MAX_DEPTH: usize = 64;

struct Parser<'a> {
    bytes: &'a [u8],
    position: usize,
    depth: usize,
}

impl Parser<'_> {
    fn peek(&self) -> Option<u8> {
        self.bytes.get(self.position).copied()
    }

    fn next(&mut self) -> Option<u8> {
        let byte = self.peek()?;
        self.position += 1;
        Some(byte)
    }

    fn skip_whitespace(&mut self) {
        while matches!(self.peek(), Some(b' ' | b'\t' | b'\r' | b'\n')) {
            self.position += 1;
        }
    }

    fn expect(&mut self, byte: u8) -> Result<(), String> {
        if self.next() == Some(byte) {
            Ok(())
        } else {
            Err(format!(
                "JSON에서 `{}`를 기대했다(위치 {})",
                byte as char,
                self.position.saturating_sub(1)
            ))
        }
    }

    fn value(&mut self) -> Result<Json, String> {
        self.skip_whitespace();
        let Some(byte) = self.peek() else {
            return Err("JSON이 값 없이 끝났다".to_owned());
        };
        match byte {
            b'{' => self.object(),
            b'[' => self.array(),
            b'"' => Ok(Json::String(self.string()?)),
            b't' => {
                self.literal("true")?;
                Ok(Json::Bool(true))
            }
            b'f' => {
                self.literal("false")?;
                Ok(Json::Bool(false))
            }
            b'n' => {
                self.literal("null")?;
                Ok(Json::Null)
            }
            b'-' | b'0'..=b'9' => self.number(),
            other => Err(format!(
                "JSON 값이 아닌 문자 `{}`(위치 {})",
                other as char, self.position
            )),
        }
    }

    fn literal(&mut self, text: &str) -> Result<(), String> {
        if self.bytes[self.position..].starts_with(text.as_bytes()) {
            self.position += text.len();
            Ok(())
        } else {
            Err(format!("JSON 리터럴이 아니다(위치 {})", self.position))
        }
    }

    fn object(&mut self) -> Result<Json, String> {
        self.depth += 1;
        if self.depth > MAX_DEPTH {
            return Err("JSON 중첩이 너무 깊다".to_owned());
        }
        self.expect(b'{')?;
        let mut entries = Vec::new();
        self.skip_whitespace();
        if self.peek() == Some(b'}') {
            self.position += 1;
            self.depth -= 1;
            return Ok(Json::Object(entries));
        }
        loop {
            self.skip_whitespace();
            let key = self.string()?;
            self.skip_whitespace();
            self.expect(b':')?;
            let value = self.value()?;
            entries.push((key, value));
            self.skip_whitespace();
            match self.next() {
                Some(b',') => continue,
                Some(b'}') => break,
                _ => return Err(format!("JSON 객체가 닫히지 않았다(위치 {})", self.position)),
            }
        }
        self.depth -= 1;
        Ok(Json::Object(entries))
    }

    fn array(&mut self) -> Result<Json, String> {
        self.depth += 1;
        if self.depth > MAX_DEPTH {
            return Err("JSON 중첩이 너무 깊다".to_owned());
        }
        self.expect(b'[')?;
        let mut items = Vec::new();
        self.skip_whitespace();
        if self.peek() == Some(b']') {
            self.position += 1;
            self.depth -= 1;
            return Ok(Json::Array(items));
        }
        loop {
            items.push(self.value()?);
            self.skip_whitespace();
            match self.next() {
                Some(b',') => continue,
                Some(b']') => break,
                _ => return Err(format!("JSON 배열이 닫히지 않았다(위치 {})", self.position)),
            }
        }
        self.depth -= 1;
        Ok(Json::Array(items))
    }

    fn string(&mut self) -> Result<String, String> {
        self.expect(b'"')?;
        let mut out = String::new();
        loop {
            let Some(byte) = self.next() else {
                return Err("JSON 문자열이 끝나지 않았다".to_owned());
            };
            match byte {
                b'"' => return Ok(out),
                b'\\' => {
                    let Some(escape) = self.next() else {
                        return Err("JSON 문자열 이스케이프가 끝나지 않았다".to_owned());
                    };
                    match escape {
                        b'"' => out.push('"'),
                        b'\\' => out.push('\\'),
                        b'/' => out.push('/'),
                        b'b' => out.push('\u{8}'),
                        b'f' => out.push('\u{c}'),
                        b'n' => out.push('\n'),
                        b'r' => out.push('\r'),
                        b't' => out.push('\t'),
                        b'u' => {
                            let mut code = 0_u32;
                            for _ in 0..4 {
                                let Some(digit) = self.next().and_then(hex_digit) else {
                                    return Err("JSON \\u 이스케이프가 틀렸다".to_owned());
                                };
                                code = (code << 4) | digit;
                            }
                            // 서로게이트 쌍은 스파인 파일에 쓰이지 않는다. 짝이 없는 값은
                            // 대체 문자로 둔다(파싱을 멈추지 않는다).
                            out.push(char::from_u32(code).unwrap_or('\u{fffd}'));
                        }
                        other => {
                            return Err(format!("JSON 이스케이프 `\\{}`를 모른다", other as char));
                        }
                    }
                }
                _ => {
                    // UTF-8 다중 바이트는 첫 바이트부터 그대로 이어 붙인다.
                    let start = self.position - 1;
                    let width = utf8_width(byte);
                    let end = (start + width).min(self.bytes.len());
                    if let Ok(text) = std::str::from_utf8(&self.bytes[start..end]) {
                        out.push_str(text);
                        self.position = end;
                    } else {
                        out.push(char::REPLACEMENT_CHARACTER);
                    }
                }
            }
        }
    }

    fn number(&mut self) -> Result<Json, String> {
        let start = self.position;
        if self.peek() == Some(b'-') {
            self.position += 1;
        }
        while matches!(self.peek(), Some(b'0'..=b'9')) {
            self.position += 1;
        }
        if self.peek() == Some(b'.') {
            self.position += 1;
            while matches!(self.peek(), Some(b'0'..=b'9')) {
                self.position += 1;
            }
        }
        if matches!(self.peek(), Some(b'e' | b'E')) {
            self.position += 1;
            if matches!(self.peek(), Some(b'+' | b'-')) {
                self.position += 1;
            }
            while matches!(self.peek(), Some(b'0'..=b'9')) {
                self.position += 1;
            }
        }
        let text = std::str::from_utf8(&self.bytes[start..self.position])
            .map_err(|_| "JSON 수가 UTF-8이 아니다".to_owned())?;
        text.parse::<f64>()
            .map(Json::Number)
            .map_err(|_| format!("JSON 수를 읽지 못했다: {text}"))
    }
}

fn hex_digit(byte: u8) -> Option<u32> {
    match byte {
        b'0'..=b'9' => Some(u32::from(byte - b'0')),
        b'a'..=b'f' => Some(u32::from(byte - b'a') + 10),
        b'A'..=b'F' => Some(u32::from(byte - b'A') + 10),
        _ => None,
    }
}

fn utf8_width(first: u8) -> usize {
    match first {
        0x00..=0x7f => 1,
        0xc0..=0xdf => 2,
        0xe0..=0xef => 3,
        _ => 4,
    }
}

#[cfg(test)]
mod tests {
    use super::{Json, parse};

    #[test]
    fn reads_spine_like_document() {
        let text = r#"{"skeleton":{"spine":"4.1.24","width":100,"height":50},
            "bones":[{"name":"root"},{"name":"bone","parent":"root","rotation":-90,"x":1.5e2}],
            "slots":[{"name":"slot","bone":"bone","color":"ffffff80"}],
            "animations":{"idle":{"bones":{"bone":{"rotate":[{"time":0,"angle":0},{"time":1,"angle":90}]}}}}}"#;
        let json = parse(text).expect("json");
        assert_eq!(
            json.get("skeleton")
                .and_then(|skeleton| skeleton.get("spine"))
                .and_then(Json::as_str),
            Some("4.1.24")
        );
        let bones = json.get("bones").expect("bones").items();
        assert_eq!(bones.len(), 2);
        assert_eq!(bones[1].get("rotation").and_then(Json::as_f32), Some(-90.0));
        assert_eq!(bones[1].get("x").and_then(Json::as_f32), Some(150.0));
        let rotate = json
            .get("animations")
            .and_then(|animations| animations.get("idle"))
            .and_then(|idle| idle.get("bones"))
            .and_then(|bones| bones.get("bone"))
            .and_then(|bone| bone.get("rotate"))
            .expect("rotate");
        assert_eq!(rotate.items().len(), 2);
        assert_eq!(
            rotate.items()[1].get("angle").and_then(Json::as_f32),
            Some(90.0)
        );
    }

    #[test]
    fn rejects_trailing_and_deep_input() {
        assert!(parse("{} x").is_err());
        let deep = format!("{}{}", "[".repeat(80), "]".repeat(80));
        assert!(parse(&deep).is_err());
    }

    #[test]
    fn unicode_escape_and_surrogates() {
        let json = parse(r#""\uD55C\uAE00 \n \"x\"""#).expect("json");
        assert_eq!(json.as_str(), Some("한글 \n \"x\""));
    }
}
