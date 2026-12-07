//! 노드 검색 (SRCH-01) · WzQuery 질의(SRCH-02)의 핵심 모델.
//!
//! 원본(`WzQueryControl.cs`, `MainForm` 검색)은 조건 트리(대상/제외/값) + 정규식 + 페이지네이션을
//! 갖춘 질의 UI다. 여기서는 그중 **검색을 성립시키는 부분**을 이 크레이트에 둔다:
//!
//! * [`TextPattern`] — 비교 방식(포함/시작/끝/같음/와일드카드/정규식)과 대소문자 옵션.
//! * [`QuerySpec`] — 조건 묶음(이름·값·값 종류·숫자 범위·깊이·이미지 내부 포함·결과 상한).
//!   텍스트로 저장·불러오기(`to_text`/`from_text`)가 되어 UI 없이도 왕복 검증한다.
//! * [`CompiledQuery`] — [`QuerySpec`]을 한 번 컴파일한 것. 수백만 노드에 반복 적용해도
//!   정규식을 매번 컴파일하지 않는다.
//! * [`SearchHit`] — 결과 한 줄. 앱은 `indices`로 [`crate::query`] 밖의 경로(`NodePath`)를 복원한다.
//!
//! # 왜 UI와 분리하는가
//!
//! 검색은 **열지 않은 이미지 내부까지** 훑으므로 백그라운드 스레드에서 돈다. 그 스레드는
//! `egui`를 모르는 이 크레이트의 타입만 쓰고, 결과는 [`SearchHit`]로 돌려준다(경계 유지).
//!
//! # 정규식
//!
//! 새 외부 크레이트를 늘리지 않기 위해 자주 쓰는 문법만 [`regex`]에 직접 구현했다
//! (Pike VM, 역참조/룩어라운드 미지원). 와일드카드(`*`/`?`)는 그 엔진으로 변환한다.

pub mod regex;

use std::fmt;

use wcr_wz::{WzNode, WzValue};

pub use regex::{Regex, RegexError, wildcard_to_regex};

/// 텍스트 비교 방식(원본 `cmbTextComparison`: 시작/포함/끝/같음/정규식).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum TextMatchMode {
    /// 어디에든 포함.
    #[default]
    Contains,
    /// 앞에서 시작.
    StartsWith,
    /// 뒤에서 끝.
    EndsWith,
    /// 완전히 같음.
    Equals,
    /// `*`(임의 길이)·`?`(한 글자).
    Wildcard,
    /// 정규식.
    Regex,
}

impl TextMatchMode {
    /// UI 순서(원본과 같다).
    pub const ALL: [Self; 6] = [
        Self::Contains,
        Self::StartsWith,
        Self::EndsWith,
        Self::Equals,
        Self::Wildcard,
        Self::Regex,
    ];

    /// 화면·저장 파일에 쓰는 이름.
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::Contains => "포함",
            Self::StartsWith => "시작",
            Self::EndsWith => "끝",
            Self::Equals => "같음",
            Self::Wildcard => "와일드카드",
            Self::Regex => "정규식",
        }
    }

    /// 저장 파일 키.
    #[must_use]
    pub const fn key(self) -> &'static str {
        match self {
            Self::Contains => "contains",
            Self::StartsWith => "starts",
            Self::EndsWith => "ends",
            Self::Equals => "equals",
            Self::Wildcard => "wildcard",
            Self::Regex => "regex",
        }
    }

    /// 저장 파일 키를 읽는다.
    #[must_use]
    pub fn from_key(key: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|mode| mode.key() == key)
    }
}

/// 비교할 문자열과 방식.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TextPattern {
    /// 비교할 문자열(정규식이면 패턴 원문).
    pub text: String,
    /// 비교 방식.
    pub mode: TextMatchMode,
    /// 대소문자 구분 여부.
    pub case_sensitive: bool,
}

impl TextPattern {
    /// 대소문자 무시 + 포함 비교(트리 이름 검색과 같은 기본값).
    #[must_use]
    pub fn contains(text: impl Into<String>) -> Self {
        Self {
            text: text.into(),
            mode: TextMatchMode::Contains,
            case_sensitive: false,
        }
    }

    /// 정규식 패턴.
    #[must_use]
    pub fn regex(text: impl Into<String>) -> Self {
        Self {
            text: text.into(),
            mode: TextMatchMode::Regex,
            case_sensitive: true,
        }
    }

    /// 빈 패턴인가(조건 없음으로 본다).
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.text.is_empty()
    }

    /// 일치 검사기로 컴파일한다.
    ///
    /// # Errors
    ///
    /// 정규식·와일드카드 문법이 틀리면 [`QueryError::Pattern`].
    pub fn compile(&self) -> Result<TextMatcher, QueryError> {
        let matcher = match self.mode {
            TextMatchMode::Regex => TextMatcher::Regex(
                Regex::with_options(&self.text, !self.case_sensitive).map_err(|error| {
                    QueryError::Pattern {
                        field: "정규식",
                        error,
                    }
                })?,
            ),
            TextMatchMode::Wildcard => TextMatcher::Regex(
                Regex::with_flags(
                    &regex::wildcard_pattern_for_dotall(&self.text),
                    !self.case_sensitive,
                    true,
                )
                .map_err(|error| QueryError::Pattern {
                    field: "와일드카드",
                    error,
                })?,
            ),
            mode => {
                // 대소문자 무시일 때만 바늘을 소문자로 접는다. 구분일 때는 원문 그대로 비교한다
                // (예전에는 바늘에 대문자가 없으면 입력을 접어 'abc'가 'ABC'와 일치했다).
                let needle = if self.case_sensitive {
                    self.text.clone()
                } else {
                    self.text.to_lowercase()
                };
                TextMatcher::Literal {
                    needle,
                    mode,
                    case_sensitive: self.case_sensitive,
                }
            }
        };
        Ok(matcher)
    }
}

/// 컴파일된 텍스트 일치 검사기.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TextMatcher {
    /// 부분 문자열 비교(대소문자 무시면 바늘을 소문자로 접어 둔다).
    Literal {
        /// 비교할 문자열.
        needle: String,
        /// 비교 방식(Contains/StartsWith/EndsWith/Equals 중 하나).
        mode: TextMatchMode,
        /// 대소문자 구분 여부(무시면 양쪽을 소문자로 접어 비교한다).
        case_sensitive: bool,
    },
    /// 정규식(와일드카드 포함).
    Regex(Regex),
}

impl TextMatcher {
    /// 문자열이 조건에 맞는가.
    #[must_use]
    pub fn is_match(&self, haystack: &str) -> bool {
        match self {
            Self::Regex(regex) => regex.is_match(haystack),
            Self::Literal {
                needle,
                mode,
                case_sensitive,
            } => {
                // 구분이면 원문 그대로, 무시면 양쪽을 같은 규칙으로 접어 비교한다.
                // (예전에는 '바늘에 대문자가 있는가'로 접을지 말지 정해서 구분 모드가 깨졌다.)
                let folded;
                let text = if *case_sensitive {
                    haystack
                } else if haystack.chars().any(char::is_uppercase) {
                    folded = haystack.to_lowercase();
                    folded.as_str()
                } else {
                    haystack
                };
                match mode {
                    TextMatchMode::Contains => text.contains(needle.as_str()),
                    TextMatchMode::StartsWith => text.starts_with(needle.as_str()),
                    TextMatchMode::EndsWith => text.ends_with(needle.as_str()),
                    TextMatchMode::Equals => text == needle,
                    // compile이 Literal로 만들지 않는다.
                    TextMatchMode::Wildcard | TextMatchMode::Regex => false,
                }
            }
        }
    }
}

/// 값 종류 조건(원본 `cmbValueType`: 숫자/문자열/벡터 + 우리 확장).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ValueKind {
    /// 가리지 않는다.
    #[default]
    Any,
    /// 숫자(short/int/uint/long/float/double).
    Number,
    /// 문자열·UOL.
    Text,
    /// 벡터.
    Vector,
    /// 캔버스.
    Canvas,
    /// 사운드.
    Sound,
    /// 이미지 노드.
    Image,
    /// 원시 데이터·동영상·Lua.
    Binary,
}

impl ValueKind {
    /// UI 순서.
    pub const ALL: [Self; 8] = [
        Self::Any,
        Self::Number,
        Self::Text,
        Self::Vector,
        Self::Canvas,
        Self::Sound,
        Self::Image,
        Self::Binary,
    ];

    /// 화면·저장 파일에 쓰는 이름.
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::Any => "전체",
            Self::Number => "숫자",
            Self::Text => "문자열",
            Self::Vector => "벡터",
            Self::Canvas => "캔버스",
            Self::Sound => "사운드",
            Self::Image => "이미지",
            Self::Binary => "바이너리",
        }
    }

    /// 저장 파일 키.
    #[must_use]
    pub const fn key(self) -> &'static str {
        match self {
            Self::Any => "any",
            Self::Number => "number",
            Self::Text => "text",
            Self::Vector => "vector",
            Self::Canvas => "canvas",
            Self::Sound => "sound",
            Self::Image => "image",
            Self::Binary => "binary",
        }
    }

    /// 저장 파일 키를 읽는다.
    #[must_use]
    pub fn from_key(key: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|kind| kind.key() == key)
    }

    /// 값이 이 종류인가.
    #[must_use]
    pub fn matches(self, value: &WzValue) -> bool {
        match self {
            Self::Any => true,
            Self::Number => numeric_value(value).is_some(),
            Self::Text => matches!(value, WzValue::String(_) | WzValue::Uol(_)),
            Self::Vector => matches!(value, WzValue::Vector { .. }),
            Self::Canvas => matches!(value, WzValue::Canvas(_)),
            Self::Sound => matches!(value, WzValue::Sound(_)),
            Self::Image => matches!(value, WzValue::Image(_) | WzValue::MsImage(_)),
            Self::Binary => matches!(
                value,
                WzValue::Raw(_) | WzValue::RawData(_) | WzValue::Video(_) | WzValue::Lua(_)
            ),
        }
    }
}

/// 질의 오류.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum QueryError {
    /// 정규식·와일드카드 문법 오류.
    Pattern {
        /// 어느 조건인지(사람이 읽는 이름).
        field: &'static str,
        /// 엔진 오류.
        error: RegexError,
    },
    /// 저장 파일 읽기 오류.
    Text {
        /// 1부터 세는 줄 번호.
        line: usize,
        /// 메시지.
        message: String,
    },
}

impl fmt::Display for QueryError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Pattern { field, error } => write!(formatter, "{field}: {error}"),
            Self::Text { line, message } => write!(formatter, "{line}번째 줄: {message}"),
        }
    }
}

impl std::error::Error for QueryError {}

/// 검색 조건 묶음(저장·편집의 단위).
#[derive(Debug, Clone, PartialEq)]
pub struct QuerySpec {
    /// 이름 조건(없으면 가리지 않는다).
    pub name: Option<TextPattern>,
    /// 값 조건(없으면 가리지 않는다).
    pub value: Option<TextPattern>,
    /// 값 종류.
    pub value_kind: ValueKind,
    /// 숫자 하한(포함).
    pub number_min: Option<f64>,
    /// 숫자 상한(포함).
    pub number_max: Option<f64>,
    /// 루트 기준 최대 깊이(0 = 루트만).
    pub max_depth: Option<usize>,
    /// 열지 않은 `.img` 내부까지 검색할지.
    pub include_images: bool,
    /// 결과 상한(도달하면 중단하고 "잘림"으로 표시).
    pub result_limit: usize,
}

impl Default for QuerySpec {
    fn default() -> Self {
        Self {
            name: None,
            value: None,
            value_kind: ValueKind::Any,
            number_min: None,
            number_max: None,
            max_depth: None,
            include_images: true,
            result_limit: 50_000,
        }
    }
}

impl QuerySpec {
    /// 조건이 하나도 없는가(모든 노드와 일치 — 실수로 거대한 결과를 만들 수 있다).
    #[must_use]
    pub fn is_unconditional(&self) -> bool {
        let no_name = self.name.as_ref().is_none_or(TextPattern::is_empty);
        let no_value = self.value.as_ref().is_none_or(TextPattern::is_empty);
        no_name
            && no_value
            && self.value_kind == ValueKind::Any
            && self.number_min.is_none()
            && self.number_max.is_none()
    }

    /// 검색기에 넣을 형태로 컴파일한다.
    ///
    /// # Errors
    ///
    /// 정규식·와일드카드 문법이 틀리면 [`QueryError::Pattern`].
    pub fn compile(&self) -> Result<CompiledQuery, QueryError> {
        let name = match &self.name {
            Some(pattern) if !pattern.is_empty() => Some(pattern.compile()?),
            _ => None,
        };
        let value = match &self.value {
            Some(pattern) if !pattern.is_empty() => Some(pattern.compile()?),
            _ => None,
        };
        Ok(CompiledQuery {
            name,
            value,
            value_kind: self.value_kind,
            number_min: self.number_min,
            number_max: self.number_max,
            max_depth: self.max_depth,
            include_images: self.include_images,
            limit: self.result_limit.max(1),
        })
    }

    /// 저장 파일 텍스트(`key=value` 줄, `#` 주석).
    #[must_use]
    pub fn to_text(&self) -> String {
        let mut out = String::from("# wcr-query 1\n");
        let (name_mode, name_text, name_case) = pattern_fields(self.name.as_ref());
        out.push_str(&format!("name_mode={}\n", name_mode));
        out.push_str(&format!("name_text={}\n", escape(&name_text)));
        out.push_str(&format!("name_case={}\n", u8::from(name_case)));
        let (value_mode, value_text, value_case) = pattern_fields(self.value.as_ref());
        out.push_str(&format!("value_mode={}\n", value_mode));
        out.push_str(&format!("value_text={}\n", escape(&value_text)));
        out.push_str(&format!("value_case={}\n", u8::from(value_case)));
        out.push_str(&format!("kind={}\n", self.value_kind.key()));
        out.push_str(&format!("number_min={}\n", number_text(self.number_min)));
        out.push_str(&format!("number_max={}\n", number_text(self.number_max)));
        out.push_str(&format!(
            "max_depth={}\n",
            self.max_depth
                .map(|depth| depth.to_string())
                .unwrap_or_default()
        ));
        out.push_str(&format!(
            "include_images={}\n",
            u8::from(self.include_images)
        ));
        out.push_str(&format!("limit={}\n", self.result_limit));
        out
    }

    /// 저장 파일 텍스트를 읽는다.
    ///
    /// 값(`name_text`·`value_text`)의 앞뒤 공백은 **그대로 보존한다** — 정규식 끝 공백처럼
    /// 의미가 있는 글자를 잃지 않기 위해서다. 키만 trim하고, 줄 끝 개행(`\r\n`)만 걷어낸다.
    ///
    /// # Errors
    ///
    /// 모르는 키·숫자 형식 오류를 [`QueryError::Text`]로 돌려준다.
    pub fn from_text(text: &str) -> Result<Self, QueryError> {
        let mut spec = Self::default();
        let mut name_mode = TextMatchMode::Contains;
        let mut name_text = String::new();
        let mut name_case = false;
        let mut value_mode = TextMatchMode::Contains;
        let mut value_text = String::new();
        let mut value_case = false;

        for (index, raw) in text.lines().enumerate() {
            let line_number = index + 1;
            let line = raw.trim_end_matches('\r');
            // 줄 앞쪽 공백만 무시한다. 값의 뒤 공백은 의미가 있으므로 자르지 않는다.
            let content = line.trim_start();
            if content.trim().is_empty() || content.starts_with('#') {
                continue;
            }
            let (key, value) = content.split_once('=').ok_or_else(|| QueryError::Text {
                line: line_number,
                message: format!("'key=value' 형식이 아니다: {}", content.trim_end()),
            })?;
            let key = key.trim();
            let value = unescape(value);
            match key {
                "name_mode" => {
                    name_mode =
                        TextMatchMode::from_key(&value).ok_or_else(|| QueryError::Text {
                            line: line_number,
                            message: format!("모르는 비교 방식: {value}"),
                        })?;
                }
                "name_text" => name_text = value,
                "name_case" => name_case = parse_bool(&value, line_number)?,
                "value_mode" => {
                    value_mode =
                        TextMatchMode::from_key(&value).ok_or_else(|| QueryError::Text {
                            line: line_number,
                            message: format!("모르는 비교 방식: {value}"),
                        })?;
                }
                "value_text" => value_text = value,
                "value_case" => value_case = parse_bool(&value, line_number)?,
                "kind" => {
                    spec.value_kind =
                        ValueKind::from_key(&value).ok_or_else(|| QueryError::Text {
                            line: line_number,
                            message: format!("모르는 값 종류: {value}"),
                        })?;
                }
                "number_min" => spec.number_min = parse_number(&value, line_number)?,
                "number_max" => spec.number_max = parse_number(&value, line_number)?,
                "max_depth" => {
                    spec.max_depth = if value.trim().is_empty() {
                        None
                    } else {
                        Some(
                            value
                                .trim()
                                .parse::<usize>()
                                .map_err(|_| QueryError::Text {
                                    line: line_number,
                                    message: format!("깊이는 정수여야 한다: {value}"),
                                })?,
                        )
                    };
                }
                "include_images" => spec.include_images = parse_bool(&value, line_number)?,
                "limit" => {
                    spec.result_limit =
                        value
                            .trim()
                            .parse::<usize>()
                            .map_err(|_| QueryError::Text {
                                line: line_number,
                                message: format!("결과 상한은 정수여야 한다: {value}"),
                            })?;
                }
                other => {
                    return Err(QueryError::Text {
                        line: line_number,
                        message: format!("모르는 설정 키: {other}"),
                    });
                }
            }
        }

        if !name_text.is_empty() {
            spec.name = Some(TextPattern {
                text: name_text,
                mode: name_mode,
                case_sensitive: name_case,
            });
        }
        if !value_text.is_empty() {
            spec.value = Some(TextPattern {
                text: value_text,
                mode: value_mode,
                case_sensitive: value_case,
            });
        }
        Ok(spec)
    }
}

/// 컴파일된 질의. 반복 적용해도 정규식을 다시 컴파일하지 않는다.
#[derive(Debug, Clone)]
pub struct CompiledQuery {
    name: Option<TextMatcher>,
    value: Option<TextMatcher>,
    value_kind: ValueKind,
    number_min: Option<f64>,
    number_max: Option<f64>,
    max_depth: Option<usize>,
    include_images: bool,
    limit: usize,
}

impl CompiledQuery {
    /// 노드가 이 질의에 맞는가(깊이는 호출자가 넘긴다).
    #[must_use]
    pub fn matches(&self, node: &WzNode, depth: usize) -> bool {
        if let Some(max) = self.max_depth
            && depth > max
        {
            return false;
        }
        if let Some(name) = &self.name
            && !name.is_match(&node.name)
        {
            return false;
        }
        if !self.value_kind.matches(&node.value) {
            return false;
        }
        if let Some(value) = &self.value
            && !value.is_match(&value_text(&node.value))
        {
            return false;
        }
        if self.number_min.is_some() || self.number_max.is_some() {
            let Some(number) = numeric_value(&node.value) else {
                return false;
            };
            if !number.is_finite() {
                return false;
            }
            if self
                .number_min
                .is_some_and(|min| !min.is_finite() || number < min)
            {
                return false;
            }
            if self
                .number_max
                .is_some_and(|max| !max.is_finite() || number > max)
            {
                return false;
            }
        }
        true
    }

    /// 결과 표에 넣을 값 요약.
    #[must_use]
    pub fn result_value(&self, node: &WzNode) -> String {
        value_text(&node.value)
    }

    /// 열지 않은 이미지 내부까지 훑는가.
    #[must_use]
    pub const fn include_images(&self) -> bool {
        self.include_images
    }

    /// 루트 기준 최대 깊이.
    #[must_use]
    pub const fn max_depth(&self) -> Option<usize> {
        self.max_depth
    }

    /// 결과 상한.
    #[must_use]
    pub const fn limit(&self) -> usize {
        self.limit
    }

    /// 조건이 없어 모든 노드와 일치하는가(결과 상한이 유일한 방어선).
    #[must_use]
    pub fn is_match_all(&self) -> bool {
        self.name.is_none()
            && self.value.is_none()
            && self.value_kind == ValueKind::Any
            && self.number_min.is_none()
            && self.number_max.is_none()
    }
}

/// 검색 결과 한 줄.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SearchHit {
    /// 사람이 읽는 경로(`Mob.img/dup`).
    pub name_path: String,
    /// 각 조각의 부모 안 색인(중복 이름 구분). 앱이 이 값으로 `NodePath`를 복원한다.
    pub indices: Vec<usize>,
    /// 값 타입 이름.
    pub type_name: String,
    /// 값 요약(문자열이면 본문, 숫자면 숫자).
    pub value: String,
}

impl SearchHit {
    /// 노드와 경로 조각으로 결과를 만든다.
    #[must_use]
    pub fn new(name_path: impl Into<String>, indices: Vec<usize>, node: &WzNode) -> Self {
        Self {
            name_path: name_path.into(),
            indices,
            type_name: node.value.type_name().to_owned(),
            value: value_text(&node.value),
        }
    }
}

/// 값의 문자열 표현(검색·결과 표시).
#[must_use]
pub fn value_text(value: &WzValue) -> String {
    match value {
        WzValue::String(text) => text.clone(),
        WzValue::Uol(text) => text.clone(),
        WzValue::Int(v) => v.to_string(),
        WzValue::UInt(v) => v.to_string(),
        WzValue::Long(v) => v.to_string(),
        WzValue::Short(v) => v.to_string(),
        WzValue::Bool(v) => v.to_string(),
        WzValue::Float(v) => v.to_string(),
        WzValue::Double(v) => v.to_string(),
        WzValue::Vector { x, y } => format!("{x},{y}"),
        WzValue::Convex { points } => format!("<convex {} points>", points.len()),
        WzValue::Raw(bytes) => format!("<raw {} bytes>", bytes.len()),
        WzValue::Image(image) => format!("<image {} bytes>", image.size),
        WzValue::MsImage(image) => format!("<ms image {} bytes>", image.size),
        WzValue::Canvas(canvas) => format!("{}x{}", canvas.width, canvas.height),
        WzValue::Sound(sound) => format!("<sound {}ms>", sound.duration_ms),
        WzValue::RawData(data) => format!("<rawdata {} bytes>", data.data_length),
        WzValue::Video(video) => format!("<video {} bytes>", video.data_length),
        WzValue::Lua(code) => format!("<lua {} bytes>", code.len()),
        WzValue::Pixels { width, height, .. } => format!("{width}x{height}"),
        WzValue::None | WzValue::Null => String::new(),
    }
}

/// 값이 숫자면 그 값을 돌려준다(숫자 범위 조건용).
#[must_use]
pub fn numeric_value(value: &WzValue) -> Option<f64> {
    match value {
        WzValue::Short(v) => Some(f64::from(*v)),
        WzValue::Int(v) => Some(f64::from(*v)),
        WzValue::UInt(v) => Some(f64::from(*v)),
        WzValue::Long(v) => Some(*v as f64),
        WzValue::Float(v) => Some(f64::from(*v)),
        WzValue::Double(v) => Some(*v),
        _ => None,
    }
}

fn pattern_fields(pattern: Option<&TextPattern>) -> (&'static str, String, bool) {
    match pattern {
        Some(pattern) => (
            pattern.mode.key(),
            pattern.text.clone(),
            pattern.case_sensitive,
        ),
        None => (TextMatchMode::Contains.key(), String::new(), false),
    }
}

fn number_text(value: Option<f64>) -> String {
    value.map_or_else(String::new, crate::chara::value::format_float)
}

fn parse_bool(value: &str, line: usize) -> Result<bool, QueryError> {
    match value.trim() {
        "1" | "on" | "true" | "예" => Ok(true),
        "0" | "off" | "false" | "아니오" | "" => Ok(false),
        other => Err(QueryError::Text {
            line,
            message: format!("참/거짓 값이 아니다: {other}"),
        }),
    }
}

fn parse_number(value: &str, line: usize) -> Result<Option<f64>, QueryError> {
    let trimmed = value.trim();
    if trimmed.is_empty() {
        return Ok(None);
    }
    let parsed = trimmed.parse::<f64>().map_err(|_| QueryError::Text {
        line,
        message: format!("숫자가 아니다: {trimmed}"),
    })?;
    if !parsed.is_finite() {
        return Err(QueryError::Text {
            line,
            message: format!("유한한 숫자가 아니다: {trimmed}"),
        });
    }
    Ok(Some(parsed))
}

fn escape(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for character in text.chars() {
        match character {
            '%' => out.push_str("%25"),
            '\n' => out.push_str("%0A"),
            '\r' => out.push_str("%0D"),
            other => out.push(other),
        }
    }
    out
}

fn unescape(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut chars = text.chars();
    while let Some(character) = chars.next() {
        if character != '%' {
            out.push(character);
            continue;
        }
        let rest: String = chars.clone().take(2).collect();
        match rest.to_ascii_uppercase().as_str() {
            "25" => {
                out.push('%');
                chars.next();
                chars.next();
            }
            "0A" => {
                out.push('\n');
                chars.next();
                chars.next();
            }
            "0D" => {
                out.push('\r');
                chars.next();
                chars.next();
            }
            _ => out.push('%'),
        }
    }
    out
}

/// 단순 노드 질의(초기 슬라이스 — 이름/값/깊이만). 새 코드는 [`QuerySpec`]을 쓴다.
#[derive(Debug, Clone, Default)]
pub struct NodeQuery {
    /// 이름에 포함되어야 하는 문자열(대소문자 구분).
    pub name_contains: Option<String>,
    /// 값의 문자열 표현에 포함되어야 하는 문자열(대소문자 구분).
    pub value_contains: Option<String>,
    /// 루트 기준 최대 깊이(0 = 루트만).
    pub max_depth: Option<usize>,
}

impl NodeQuery {
    /// 빈 질의(모든 노드와 일치).
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// 이름 조건을 추가한다.
    #[must_use]
    pub fn with_name(mut self, needle: impl Into<String>) -> Self {
        self.name_contains = Some(needle.into());
        self
    }

    /// 값 조건을 추가한다.
    #[must_use]
    pub fn with_value(mut self, needle: impl Into<String>) -> Self {
        self.value_contains = Some(needle.into());
        self
    }

    /// 깊이 제한을 추가한다.
    #[must_use]
    pub const fn with_max_depth(mut self, depth: usize) -> Self {
        self.max_depth = Some(depth);
        self
    }

    /// 노드 하나가 질의와 일치하는가(깊이 조건 제외 — 호출자가 판단한다).
    #[must_use]
    pub fn matches(&self, node: &WzNode) -> bool {
        if let Some(needle) = &self.name_contains
            && !node.name.contains(needle.as_str())
        {
            return false;
        }
        if let Some(needle) = &self.value_contains
            && !value_text(&node.value).contains(needle.as_str())
        {
            return false;
        }
        true
    }

    /// 트리 전체를 훑어 일치하는 노드를 경로와 함께 돌려준다.
    #[must_use]
    pub fn run<'a>(&self, root: &'a WzNode) -> Vec<(&'a WzNode, String)> {
        let mut hits = Vec::new();
        self.run_inner(root, "", 0, &mut hits);
        hits
    }

    fn run_inner<'a>(
        &self,
        node: &'a WzNode,
        path: &str,
        depth: usize,
        hits: &mut Vec<(&'a WzNode, String)>,
    ) {
        if self.max_depth.is_some_and(|max| depth > max) {
            return;
        }
        let node_path = node.path(path);

        if self.matches(node) {
            hits.push((node, node_path.clone()));
        }

        if self.max_depth.is_some_and(|max| depth == max) {
            return;
        }
        for child in &node.children {
            self.run_inner(child, &node_path, depth + 1, hits);
        }
    }
}

#[cfg(test)]
mod tests {
    use wcr_wz::WzNode;

    use super::{
        CompiledQuery, NodeQuery, QueryError, QuerySpec, TextMatchMode, TextPattern, ValueKind,
    };

    fn fixture() -> WzNode {
        let mut root = WzNode::directory("String.wz");
        let mut mob = WzNode::directory("Mob.img");
        mob.push(WzNode::string("100100", "달팽이"));
        mob.push(WzNode::string("100101", "파란 달팽이"));
        mob.push(WzNode::int("level", 12));
        root.push(mob);
        root.push(WzNode::int("top", 1));
        root
    }

    #[test]
    fn matches_name_and_value() {
        let root = fixture();

        let hits = NodeQuery::new().with_value("달팽이").run(&root);
        assert_eq!(hits.len(), 2);
        assert_eq!(hits[0].1, "String.wz/Mob.img/100100");

        let hits = NodeQuery::new().with_name("1001").run(&root);
        assert_eq!(hits.len(), 2);

        let hits = NodeQuery::new().with_name("없는이름").run(&root);
        assert!(hits.is_empty());
    }

    #[test]
    fn respects_max_depth() {
        let root = fixture();
        let hits = NodeQuery::new().with_max_depth(1).run(&root);

        // 루트(0) + Mob.img(1) + top(1) = 3, 100100/100101(2)는 제외
        assert_eq!(hits.len(), 3);
        assert!(hits.iter().all(|(_, path)| path.matches('/').count() <= 1));
    }

    #[test]
    fn empty_query_matches_everything() {
        let root = fixture();
        let hits = NodeQuery::new().run(&root);
        assert_eq!(hits.len(), root.node_count());
    }

    #[test]
    fn spec_compiles_text_modes_and_case() {
        let spec = QuerySpec {
            name: Some(TextPattern {
                text: "MOB".to_owned(),
                mode: TextMatchMode::StartsWith,
                case_sensitive: false,
            }),
            ..QuerySpec::default()
        };
        let query = spec.compile().expect("compile");
        let root = fixture();
        assert!(
            query.matches(&root.children[0], 1),
            "Mob.img는 'MOB'으로 시작"
        );
        assert!(!query.matches(&root.children[1], 1));
    }

    #[test]
    fn wildcard_and_regex_modes() {
        let root = fixture();
        let query = QuerySpec {
            name: Some(TextPattern {
                text: "Mob*.img".to_owned(),
                mode: TextMatchMode::Wildcard,
                case_sensitive: true,
            }),
            ..QuerySpec::default()
        }
        .compile()
        .expect("compile");
        assert!(query.matches(&root.children[0], 1));

        let query = QuerySpec {
            name: Some(TextPattern::regex("^[A-Z]ob\\.img$")),
            ..QuerySpec::default()
        }
        .compile()
        .expect("compile");
        assert!(query.matches(&root.children[0], 1));
    }

    #[test]
    fn number_range_and_kind_filter() {
        let root = fixture();
        let level = &root.children[0].children[2];
        let query = QuerySpec {
            value_kind: ValueKind::Number,
            number_min: Some(10.0),
            number_max: Some(20.0),
            ..QuerySpec::default()
        }
        .compile()
        .expect("compile");
        assert!(query.matches(level, 2));
        assert!(!query.matches(&root.children[1], 1), "top=1은 범위 밖");

        let query = QuerySpec {
            value_kind: ValueKind::Text,
            ..QuerySpec::default()
        }
        .compile()
        .expect("compile");
        assert!(!query.matches(level, 2), "숫자는 문자열 조건이 아니다");
    }

    #[test]
    fn depth_limit_applies_before_other_conditions() {
        let root = fixture();
        let query = QuerySpec {
            max_depth: Some(1),
            ..QuerySpec::default()
        }
        .compile()
        .expect("compile");
        assert!(query.matches(&root, 0));
        assert!(query.matches(&root.children[0], 1));
        assert!(!query.matches(&root.children[0].children[0], 2));
    }

    #[test]
    fn spec_text_roundtrips() {
        let spec = QuerySpec {
            name: Some(TextPattern {
                text: "달팽이 100%".to_owned(),
                mode: TextMatchMode::Regex,
                case_sensitive: true,
            }),
            value: Some(TextPattern {
                text: "a=b\nc".to_owned(),
                mode: TextMatchMode::Equals,
                case_sensitive: false,
            }),
            value_kind: ValueKind::Text,
            number_min: Some(-1.5),
            number_max: Some(100.0),
            max_depth: Some(4),
            include_images: false,
            result_limit: 1234,
        };
        let text = spec.to_text();
        let restored = QuerySpec::from_text(&text).expect("parse");
        assert_eq!(restored, spec);
        assert_eq!(restored.compile().map(|_| ()), Ok(()));
    }

    #[test]
    fn spec_text_reports_bad_lines() {
        let error = QuerySpec::from_text("name_mode=nope\n").expect_err("오류");
        assert!(matches!(error, QueryError::Text { line: 1, .. }));
        let error = QuerySpec::from_text("name_text=x\nlimit=abc\n").expect_err("오류");
        assert!(matches!(error, QueryError::Text { line: 2, .. }));
        let error = QuerySpec::from_text("unknown=1\n").expect_err("오류");
        assert!(matches!(error, QueryError::Text { line: 1, .. }));
    }

    #[test]
    fn invalid_regex_is_reported_with_field() {
        let spec = QuerySpec {
            name: Some(TextPattern::regex("(abc")),
            ..QuerySpec::default()
        };
        let error = spec.compile().expect_err("오류");
        assert!(matches!(
            error,
            QueryError::Pattern {
                field: "정규식",
                ..
            }
        ));
    }

    #[test]
    fn case_sensitive_literals_compare_the_original_haystack() {
        // 예전에는 바늘에 대문자가 없으면 (= 소문자만 넣으면) 입력을 소문자로 접어
        // 대소문자 구분이 무시됐다. 네 가지 비교 방식 전부 원문 그대로 비교해야 한다.
        let cases = [
            (TextMatchMode::Contains, "xxABCxx", "xxabcxx"),
            (TextMatchMode::StartsWith, "ABCxx", "abcxx"),
            (TextMatchMode::EndsWith, "xxABC", "xxabc"),
            (TextMatchMode::Equals, "ABC", "abc"),
        ];
        for (mode, upper, lower) in cases {
            let pattern = TextPattern {
                text: "abc".to_owned(),
                mode,
                case_sensitive: true,
            };
            let matcher = pattern.compile().expect("compile");
            assert!(
                !matcher.is_match(upper),
                "{mode:?}: 대소문자를 구분해야 하는데 '{upper}'가 일치했다"
            );
            assert!(
                matcher.is_match(lower),
                "{mode:?}: 같은 글자는 일치해야 한다"
            );

            let insensitive = TextPattern {
                case_sensitive: false,
                ..pattern.clone()
            };
            assert!(
                insensitive.compile().expect("compile").is_match(upper),
                "{mode:?}: 대소문자 무시는 여전히 일치해야 한다"
            );
        }

        // 질의 전체 경로(CompiledQuery)에서도 같다.
        let spec = QuerySpec {
            name: Some(TextPattern {
                text: "mob".to_owned(),
                mode: TextMatchMode::Contains,
                case_sensitive: true,
            }),
            ..QuerySpec::default()
        };
        let query = spec.compile().expect("compile");
        let root = fixture();
        assert!(
            !query.matches(&root.children[0], 1),
            "'mob'이 'Mob.img'에 일치했다"
        );
        let exact = QuerySpec {
            name: Some(TextPattern {
                text: "Mob".to_owned(),
                mode: TextMatchMode::Contains,
                case_sensitive: true,
            }),
            ..QuerySpec::default()
        }
        .compile()
        .expect("compile");
        assert!(exact.matches(&root.children[0], 1));
    }

    #[test]
    fn spec_text_keeps_leading_and_trailing_spaces() {
        let spec = QuerySpec {
            name: Some(TextPattern {
                text: "^Mob ".to_owned(),
                mode: TextMatchMode::Regex,
                case_sensitive: true,
            }),
            value: Some(TextPattern {
                text: " a=b ".to_owned(),
                mode: TextMatchMode::Equals,
                case_sensitive: false,
            }),
            number_min: Some(1.0),
            max_depth: Some(2),
            result_limit: 77,
            ..QuerySpec::default()
        };
        let restored = QuerySpec::from_text(&spec.to_text()).expect("parse");
        assert_eq!(
            restored.name.as_ref().map(|pattern| pattern.text.as_str()),
            Some("^Mob "),
            "정규식 끝 공백이 저장/불러오기에서 사라졌다"
        );
        assert_eq!(
            restored.value.as_ref().map(|pattern| pattern.text.as_str()),
            Some(" a=b ")
        );
        assert_eq!(restored, spec);

        // CRLF 파일도 같은 값으로 읽는다(줄 끝 개행만 걷어낸다).
        let crlf = spec.to_text().replace('\n', "\r\n");
        assert_eq!(QuerySpec::from_text(&crlf).expect("parse"), spec);
    }

    #[test]
    fn unconditional_spec_is_detected() {
        assert!(QuerySpec::default().is_unconditional());
        assert!(
            QuerySpec::default()
                .compile()
                .map(|q| q.is_match_all())
                .unwrap_or(false)
        );
        let spec = QuerySpec {
            value_kind: ValueKind::Canvas,
            ..QuerySpec::default()
        };
        assert!(!spec.is_unconditional());
        let compiled: CompiledQuery = spec.compile().expect("compile");
        assert!(!compiled.is_match_all());
    }

    #[test]
    fn wildcard_mode_matches_multiline_descriptions() {
        let matcher = TextPattern {
            text: "*피해*".to_owned(),
            mode: TextMatchMode::Wildcard,
            case_sensitive: false,
        }
        .compile()
        .expect("compile");
        assert!(matcher.is_match("첫줄\n피해 증가\n셋째줄"));

        let q_matcher = TextPattern {
            text: "a?b".to_owned(),
            mode: TextMatchMode::Wildcard,
            case_sensitive: true,
        }
        .compile()
        .expect("compile");
        assert!(q_matcher.is_match("a\nb"));

        let regex_matcher = TextPattern::regex("^a.b$").compile().expect("compile");
        assert!(!regex_matcher.is_match("a\nb"));
    }

    #[test]
    fn non_finite_numbers_are_rejected_in_matches_and_text_parsing() {
        let query = QuerySpec {
            number_min: Some(0.0),
            number_max: Some(100.0),
            ..QuerySpec::default()
        }
        .compile()
        .expect("compile");
        let nan_f = WzNode::new("f", wcr_wz::WzValue::Float(f32::NAN));
        let nan_d = WzNode::new("d", wcr_wz::WzValue::Double(f64::NAN));
        let inf_f = WzNode::new("i", wcr_wz::WzValue::Float(f32::INFINITY));
        assert!(!query.matches(&nan_f, 0));
        assert!(!query.matches(&nan_d, 0));
        assert!(!query.matches(&inf_f, 0));

        // 직접 구성한 NaN 범위도 통과시키지 않는다.
        let nan_bound = QuerySpec {
            number_min: Some(f64::NAN),
            ..QuerySpec::default()
        }
        .compile()
        .expect("compile");
        assert!(!nan_bound.matches(&WzNode::int("ok", 10), 0));

        // `.wq` 텍스트에서도 NaN/inf 를 거부한다.
        for line in ["number_min=NaN", "number_max=inf", "number_min=-infinity"] {
            assert!(
                QuerySpec::from_text(line).is_err(),
                "{line}은 오류여야 한다"
            );
        }
    }

    #[test]
    fn spec_to_text_formats_large_floats_without_i64_saturation() {
        let spec = QuerySpec {
            number_min: Some(1e20),
            number_max: Some(2.0_f64.powi(63)),
            ..QuerySpec::default()
        };
        let text = spec.to_text();
        assert!(!text.contains("9223372036854775807"), "{text}");
        assert!(
            text.contains("number_min=100000000000000000000\n"),
            "{text}"
        );
    }
}
