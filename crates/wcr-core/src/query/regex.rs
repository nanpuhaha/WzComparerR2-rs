//! 정규식 엔진 (외부 크레이트 없이).
//!
//! 원본 검색(`WzQueryControl`의 "정규식" 비교)은 .NET `Regex`를 쓴다. 이 워크스페이스는
//! 새 외부 크레이트를 늘리지 않는 규칙(`AGENTS.md` §2, `docs/adr/0012`)이므로, 자주 쓰는
//! 문법만 백트래킹 없이(**Pike VM**) 구현한다.
//!
//! # 지원 문법
//!
//! | 문법 | 뜻 |
//! |---|---|
//! | `abc` | 리터럴 |
//! | `.` | 줄바꿈을 제외한 한 글자 |
//! | `^` `$` | 문자열 시작·끝 |
//! | `*` `+` `?` | 0회 이상·1회 이상·0~1회(탐욕) |
//! | `{n}` `{n,}` `{n,m}` | 반복 횟수 |
//! | `[...]` `[^...]` | 문자 집합(범위 `a-z` 포함) |
//! | `\d` `\D` `\w` `\W` `\s` `\S` | 숫자·단어·공백 |
//! | `\n` `\t` `\\` `\.` … | 이스케이프 |
//! | `(...)` `(?:...)` | 그룹(캡처는 하지 않는다 — 일치 여부만 본다) |
//! | `a\|b` | 선택 |
//!
//! 지원하지 않는 문법은 **조용히 리터럴로 바꾸지 않고 오류로 돌려준다**: 역참조(`\1`),
//! 단어 경계(`\b`·`\B`), 앵커(`\A`·`\Z`·`\z`·`\G`), 유니코드 속성(`\p`·`\P`),
//! 16·32진 이스케이프(`\x`·`\u`·`\U`), 이름 있는 역참조(`\k`), 인용 구간(`\Q…\E`),
//! 중첩 수량자(`a{2}{3}`), 괄호 깊이 128 초과. 예전에는 `\1`이 리터럴 '1'로,
//! `\b`가 'b'로 해석되어 **다른 뜻의 검색**이 조용히 실행됐다(ADR 0012 위반).
//!
//! # 왜 Pike VM인가
//!
//! 백트래킹 엔진은 `(a+)+$` 같은 패턴에서 지수 시간이 걸린다. 검색은 수백만 노드에
//! 적용되므로 한 번의 `is_match`가 입력 길이 × 프로그램 크기로 제한되는 편이 안전하다.
//! 대신 역참조(`\1`)와 룩어라운드는 지원하지 않는다(원본 검색에서도 거의 쓰지 않는다).
//!
//! # 대소문자 무시
//!
//! `fold`는 `char::to_lowercase`의 첫 글자를 쓴다(간이 유니코드 소문자). 컴파일할 때
//! 리터럴과 문자 집합의 **양 끝**을 접고, 입력도 같은 함수로 접어 비교한다.

use std::fmt;

/// 프로그램 명령 하나를 실행한 상한(무한 루프 방지).
const MAX_PROGRAM: usize = 100_000;
/// `{n,m}` 반복을 펼칠 때 복사하는 최대 횟수.
const MAX_REPEAT: usize = 1_000;
/// 괄호 중첩 깊이 상한.
///
/// 파서·컴파일러는 그룹마다 재귀한다. 깊이를 제한하지 않으면 `((((…` 같은 패턴 하나로
/// 스택이 넘쳐 프로세스가 `abort`된다(되돌릴 수 없는 실패). 128단계면 실제 검색 패턴에는
/// 넉넉하고, 2MB 테스트 스레드 스택에서도 안전하다.
const MAX_NESTING: usize = 128;

/// 정규식 오류.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RegexError {
    /// 사람이 읽는 메시지(한국어).
    pub message: String,
    /// 패턴 안 위치(글자 단위, 0부터).
    pub position: usize,
}

impl fmt::Display for RegexError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            formatter,
            "정규식 오류({}번째 글자): {}",
            self.position + 1,
            self.message
        )
    }
}

impl std::error::Error for RegexError {}

/// 컴파일된 정규식.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Regex {
    program: Vec<Inst>,
    case_insensitive: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum Inst {
    Char(char),
    Any,
    Class {
        negated: bool,
        items: Vec<ClassItem>,
    },
    Start,
    End,
    Split(usize, usize),
    Jmp(usize),
    Match,
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum ClassItem {
    Range(char, char),
    Digit,
    Word,
    Space,
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum Ast {
    Empty,
    Char(char),
    Any,
    Class {
        negated: bool,
        items: Vec<ClassItem>,
    },
    Start,
    End,
    Concat(Vec<Ast>),
    Alt(Vec<Ast>),
    Repeat {
        node: Box<Ast>,
        min: usize,
        max: Option<usize>,
    },
}

fn fold(character: char) -> char {
    character.to_lowercase().next().unwrap_or(character)
}

impl Regex {
    /// 패턴을 컴파일한다.
    ///
    /// # Errors
    ///
    /// 문법 오류(닫히지 않은 괄호·문자 집합, 잘못된 반복, 너무 큰 프로그램)를 돌려준다.
    pub fn new(pattern: &str) -> Result<Self, RegexError> {
        Self::with_options(pattern, false)
    }

    /// 대소문자 무시 여부를 지정해 컴파일한다.
    ///
    /// # Errors
    ///
    /// [`Regex::new`]와 같다.
    pub fn with_options(pattern: &str, case_insensitive: bool) -> Result<Self, RegexError> {
        let mut parser = Parser {
            chars: pattern.chars().collect(),
            position: 0,
            depth: 0,
        };
        let ast = parser.parse_alternation()?;
        if parser.position < parser.chars.len() {
            return Err(RegexError {
                message: format!("예상하지 못한 글자 '{}'", parser.chars[parser.position]),
                position: parser.position,
            });
        }
        let mut program = Vec::new();
        compile(&ast, case_insensitive, &mut program)?;
        program.push(Inst::Match);
        Ok(Self {
            program,
            case_insensitive,
        })
    }

    /// 문자열 어딘가에 일치하는 부분이 있는가(`^`/`$`로 고정하지 않으면 부분 일치).
    #[must_use]
    pub fn is_match(&self, text: &str) -> bool {
        let mut input: Vec<char> = text.chars().collect();
        if self.case_insensitive {
            for character in &mut input {
                *character = fold(*character);
            }
        }
        self.run(&input)
    }

    /// 컴파일된 프로그램 길이(진단용).
    #[must_use]
    pub fn program_len(&self) -> usize {
        self.program.len()
    }

    fn run(&self, input: &[char]) -> bool {
        let mut current = ThreadList::new(self.program.len());
        let mut next = ThreadList::new(self.program.len());
        let length = input.len();

        for position in 0..=length {
            // 비고정 검색: 모든 위치에서 새 시도를 낮은 우선순위로 넣는다.
            if self.add_thread(&mut current, 0, position, length) {
                return true;
            }
            // `current.pcs`는 이 루프에서 늘지 않는다(새 스레드는 `next`로만 간다).
            // 그래서 복제하지 않고 그대로 읽는다 — 검색은 수백만 노드에 적용된다.
            let character = input.get(position).copied();
            for &thread in &current.pcs {
                match &self.program[thread] {
                    Inst::Char(expected) => {
                        if character == Some(*expected)
                            && self.add_thread(&mut next, thread + 1, position + 1, length)
                        {
                            return true;
                        }
                    }
                    Inst::Any => {
                        if character.is_some_and(|character| character != '\n')
                            && self.add_thread(&mut next, thread + 1, position + 1, length)
                        {
                            return true;
                        }
                    }
                    Inst::Class { negated, items } => {
                        let inside = character
                            .is_some_and(|character| class_matches(*negated, items, character));
                        if inside && self.add_thread(&mut next, thread + 1, position + 1, length) {
                            return true;
                        }
                    }
                    // 소비하지 않는 명령은 add_thread가 이미 따라갔다.
                    Inst::Start | Inst::End | Inst::Split(..) | Inst::Jmp(..) | Inst::Match => {}
                }
            }
            std::mem::swap(&mut current, &mut next);
            next.clear();
        }
        false
    }

    /// 명령 하나를 목록에 넣고, 소비하지 않는 명령(Split/Jmp/앵커)을 따라간다.
    ///
    /// `Match`에 도달하면 `true`(그 자리에서 일치).
    fn add_thread(
        &self,
        list: &mut ThreadList,
        start: usize,
        position: usize,
        length: usize,
    ) -> bool {
        let mut stack = vec![start];
        while let Some(thread) = stack.pop() {
            if list.mark(thread) {
                continue;
            }
            match self.program.get(thread) {
                None => continue,
                Some(Inst::Jmp(target)) => stack.push(*target),
                Some(Inst::Split(first, second)) => {
                    stack.push(*second);
                    stack.push(*first);
                }
                Some(Inst::Start) => {
                    if position == 0 {
                        stack.push(thread + 1);
                    }
                }
                Some(Inst::End) => {
                    if position == length {
                        stack.push(thread + 1);
                    }
                }
                Some(Inst::Match) => return true,
                Some(Inst::Char(_) | Inst::Any | Inst::Class { .. }) => {}
            }
        }
        false
    }
}

fn class_matches(negated: bool, items: &[ClassItem], character: char) -> bool {
    let inside = items.iter().any(|item| match *item {
        ClassItem::Range(low, high) => low <= character && character <= high,
        ClassItem::Digit => character.is_ascii_digit(),
        ClassItem::Word => character.is_alphanumeric() || character == '_',
        ClassItem::Space => matches!(character, ' ' | '\t' | '\n' | '\r' | '\u{0B}' | '\u{0C}'),
    });
    inside != negated
}

/// 중복 방문을 표시하는 스레드 목록(세대 카운터로 매 위치마다 비우지 않는다).
#[derive(Debug)]
struct ThreadList {
    pcs: Vec<usize>,
    seen: Vec<u32>,
    generation: u32,
}

impl ThreadList {
    fn new(program_len: usize) -> Self {
        Self {
            pcs: Vec::new(),
            seen: vec![0; program_len],
            generation: 1,
        }
    }

    /// 처음 보는 명령이면 목록에 넣고 `false`, 이미 봤으면 `true`.
    fn mark(&mut self, thread: usize) -> bool {
        if thread >= self.seen.len() {
            return true;
        }
        if self.seen[thread] == self.generation {
            return true;
        }
        self.seen[thread] = self.generation;
        self.pcs.push(thread);
        false
    }

    fn clear(&mut self) {
        self.pcs.clear();
        self.generation = self.generation.wrapping_add(1);
        if self.generation == 0 {
            // 세대가 한 바퀴 돌면 표시를 지운다(수명 동안 사실상 도달하지 않는다).
            self.seen.fill(0);
            self.generation = 1;
        }
    }
}

struct Parser {
    chars: Vec<char>,
    position: usize,
    /// 지금 열려 있는 그룹 수(재귀 깊이).
    depth: usize,
}

impl Parser {
    fn peek(&self) -> Option<char> {
        self.chars.get(self.position).copied()
    }

    fn bump(&mut self) -> Option<char> {
        let character = self.peek()?;
        self.position += 1;
        Some(character)
    }

    fn eat(&mut self, expected: char) -> bool {
        if self.peek() == Some(expected) {
            self.position += 1;
            true
        } else {
            false
        }
    }

    fn error(&self, message: impl Into<String>) -> RegexError {
        RegexError {
            message: message.into(),
            position: self.position,
        }
    }

    fn parse_alternation(&mut self) -> Result<Ast, RegexError> {
        let mut branches = vec![self.parse_sequence()?];
        while self.eat('|') {
            branches.push(self.parse_sequence()?);
        }
        Ok(if branches.len() == 1 {
            branches.pop().unwrap_or(Ast::Empty)
        } else {
            Ast::Alt(branches)
        })
    }

    fn parse_sequence(&mut self) -> Result<Ast, RegexError> {
        let mut items = Vec::new();
        while let Some(character) = self.peek() {
            if matches!(character, '|' | ')') {
                break;
            }
            let atom = self.parse_atom()?;
            let atom = self.parse_quantifier(atom)?;
            items.push(atom);
        }
        Ok(match items.len() {
            0 => Ast::Empty,
            1 => items.pop().unwrap_or(Ast::Empty),
            _ => Ast::Concat(items),
        })
    }

    fn parse_atom(&mut self) -> Result<Ast, RegexError> {
        let Some(character) = self.bump() else {
            return Ok(Ast::Empty);
        };
        match character {
            '(' => {
                if self.depth >= MAX_NESTING {
                    return Err(
                        self.error(format!("괄호 중첩이 너무 깊다(상한 {MAX_NESTING}단계)"))
                    );
                }
                // `(?:...)`는 캡처하지 않는다(우리는 일치 여부만 본다).
                if self.peek() == Some('?') && self.chars.get(self.position + 1) == Some(&':') {
                    self.position += 2;
                }
                self.depth += 1;
                let inner = self.parse_alternation();
                self.depth -= 1;
                let inner = inner?;
                if !self.eat(')') {
                    return Err(self.error("닫는 괄호 ')'가 없다"));
                }
                Ok(inner)
            }
            '[' => self.parse_class(),
            '.' => Ok(Ast::Any),
            '^' => Ok(Ast::Start),
            '$' => Ok(Ast::End),
            '\\' => self.parse_escape(),
            ')' => Err(self.error("짝이 없는 닫는 괄호 ')'")),
            '*' | '+' | '?' => Err(self.error(format!("'{}' 앞에 반복할 항목이 없다", character))),
            other => Ok(Ast::Char(other)),
        }
    }

    fn parse_quantifier(&mut self, atom: Ast) -> Result<Ast, RegexError> {
        let (min, max) = match self.peek() {
            Some('*') => {
                self.position += 1;
                (0, None)
            }
            Some('+') => {
                self.position += 1;
                (1, None)
            }
            Some('?') => {
                self.position += 1;
                (0, Some(1))
            }
            Some('{') => {
                // `{` 뒤가 숫자가 아니면 리터럴로 둔다(RE2와 같은 관대한 처리).
                let saved = self.position;
                self.position += 1;
                match self.parse_braces() {
                    Some((min, max)) => {
                        if max.is_some_and(|max| max < min) {
                            return Err(self.error("반복 범위의 끝이 시작보다 작다"));
                        }
                        (min, max)
                    }
                    None => {
                        self.position = saved;
                        return Ok(atom);
                    }
                }
            }
            _ => return Ok(atom),
        };
        // `a**`·`a{2}{3}` 같은 이중 반복은 오류로 둔다(의도가 분명하지 않다).
        if matches!(self.peek(), Some('*' | '+' | '?')) {
            return Err(self.error("반복 기호가 연달아 나왔다"));
        }
        if self.peek() == Some('{') {
            // `{` 뒤가 숫자가 아니면 리터럴이다(`a{2}{x}`). 그때만 통과시킨다.
            let saved = self.position;
            self.position += 1;
            let nested = self.parse_braces().is_some();
            self.position = saved;
            if nested {
                return Err(self.error("반복 기호가 연달아 나왔다"));
            }
        }
        Ok(Ast::Repeat {
            node: Box::new(atom),
            min,
            max,
        })
    }

    fn parse_braces(&mut self) -> Option<(usize, Option<usize>)> {
        let min = self.parse_number()?;
        if self.eat('}') {
            return Some((min, Some(min)));
        }
        if !self.eat(',') {
            return None;
        }
        if self.eat('}') {
            return Some((min, None));
        }
        let max = self.parse_number()?;
        if !self.eat('}') {
            return None;
        }
        Some((min, Some(max)))
    }

    fn parse_number(&mut self) -> Option<usize> {
        let start = self.position;
        let mut value: usize = 0;
        while let Some(character) = self.peek() {
            let Some(digit) = character.to_digit(10) else {
                break;
            };
            value = value.checked_mul(10)?.checked_add(digit as usize)?;
            self.position += 1;
        }
        (self.position > start).then_some(value)
    }

    fn parse_class(&mut self) -> Result<Ast, RegexError> {
        let negated = self.eat('^');
        let mut items = Vec::new();
        let mut first = true;
        loop {
            let Some(character) = self.peek() else {
                return Err(self.error("닫는 대괄호 ']'가 없다"));
            };
            if character == ']' && !first {
                self.position += 1;
                break;
            }
            first = false;
            let item = if character == '\\' {
                self.position += 1;
                match self.parse_class_escape()? {
                    Escape::Item(item) => item,
                    Escape::Char(low) => ClassItem::Range(low, low),
                    Escape::NegatedItem(_) => {
                        return Err(self.error("문자 집합 안에서는 \\D·\\W·\\S를 쓸 수 없다"));
                    }
                }
            } else {
                self.position += 1;
                // 범위 `a-z` (`-`가 끝에 오면 리터럴)
                if self.peek() == Some('-')
                    && self
                        .chars
                        .get(self.position + 1)
                        .is_some_and(|next| *next != ']')
                {
                    self.position += 1;
                    let Some(high) = self.bump() else {
                        return Err(self.error("범위의 끝 글자가 없다"));
                    };
                    let high = if high == '\\' {
                        match self.parse_class_escape()? {
                            Escape::Item(item) => {
                                return Err(
                                    self.error(format!("범위의 끝은 한 글자여야 한다: {:?}", item))
                                );
                            }
                            Escape::Char(character) => character,
                            Escape::NegatedItem(_) => {
                                return Err(self.error("범위의 끝에 \\D·\\W·\\S를 쓸 수 없다"));
                            }
                        }
                    } else {
                        high
                    };
                    if character > high {
                        return Err(self.error("문자 범위의 시작이 끝보다 크다"));
                    }
                    ClassItem::Range(character, high)
                } else {
                    ClassItem::Range(character, character)
                }
            };
            items.push(item);
        }
        if items.is_empty() {
            return Err(self.error("빈 문자 집합 '[]'"));
        }
        Ok(Ast::Class { negated, items })
    }

    fn parse_escape(&mut self) -> Result<Ast, RegexError> {
        match self.parse_class_escape()? {
            Escape::Char(character) => Ok(Ast::Char(character)),
            Escape::Item(item) => Ok(Ast::Class {
                negated: false,
                items: vec![item],
            }),
            Escape::NegatedItem(item) => Ok(Ast::Class {
                negated: true,
                items: vec![item],
            }),
        }
    }

    fn parse_class_escape(&mut self) -> Result<Escape, RegexError> {
        let Some(character) = self.bump() else {
            return Err(self.error("이스케이프 뒤에 글자가 없다"));
        };
        Ok(match character {
            'd' => Escape::Item(ClassItem::Digit),
            'D' => Escape::NegatedItem(ClassItem::Digit),
            'w' => Escape::Item(ClassItem::Word),
            'W' => Escape::NegatedItem(ClassItem::Word),
            's' => Escape::Item(ClassItem::Space),
            'S' => Escape::NegatedItem(ClassItem::Space),
            'n' => Escape::Char('\n'),
            'r' => Escape::Char('\r'),
            't' => Escape::Char('\t'),
            'a' => Escape::Char('\u{07}'),
            'f' => Escape::Char('\u{0C}'),
            'v' => Escape::Char('\u{0B}'),
            'e' => Escape::Char('\u{1B}'),
            '0' => Escape::Char('\0'),
            // 이스케이프한 문장부호(`\.`·`\[`·`\\` 등)는 그 글자 자체다.
            other if other.is_ascii() && !other.is_ascii_alphanumeric() => Escape::Char(other),
            // 그 밖의 ASCII 영숫자·비ASCII 글자는 문법이 있지만 이 엔진이 모르는 것이다.
            // 리터럴로 조용히 바꾸면 `\1`·`\b`가 **다른 뜻**으로 검색된다(ADR 0012 위반).
            other => return Err(self.error(unsupported_escape(other))),
        })
    }
}

/// 지원하지 않는 이스케이프의 안내 문구(조용한 리터럴 치환 금지 — ADR 0012).
fn unsupported_escape(character: char) -> String {
    match character {
        '1'..='9' => format!("역참조 '\\{character}'는 지원하지 않는다"),
        'b' | 'B' => "단어 경계 '\\b'·'\\B'는 지원하지 않는다(경계는 ^·$로만 지정)".to_owned(),
        'A' | 'Z' | 'z' | 'G' => {
            format!("앵커 '\\{character}'는 지원하지 않는다(문자열 시작·끝은 ^·$)")
        }
        'p' | 'P' => "유니코드 속성 '\\p'·'\\P'는 지원하지 않는다".to_owned(),
        'x' | 'u' | 'U' => {
            format!("16·32진 이스케이프 '\\{character}'는 지원하지 않는다(글자를 그대로 쓰세요)")
        }
        'k' => "이름 있는 역참조 '\\k'는 지원하지 않는다".to_owned(),
        'Q' | 'E' => "인용 구간 '\\Q…\\E'는 지원하지 않는다".to_owned(),
        _ => format!("지원하지 않는 이스케이프 '\\{character}'"),
    }
}

enum Escape {
    Char(char),
    Item(ClassItem),
    NegatedItem(ClassItem),
}

fn push(program: &mut Vec<Inst>, inst: Inst) -> Result<usize, RegexError> {
    if program.len() >= MAX_PROGRAM {
        return Err(RegexError {
            message: format!("프로그램이 너무 크다(상한 {MAX_PROGRAM} 명령)"),
            position: 0,
        });
    }
    program.push(inst);
    Ok(program.len() - 1)
}

fn compile(ast: &Ast, case_insensitive: bool, program: &mut Vec<Inst>) -> Result<(), RegexError> {
    match ast {
        Ast::Empty => {}
        Ast::Char(character) => {
            let character = if case_insensitive {
                fold(*character)
            } else {
                *character
            };
            push(program, Inst::Char(character))?;
        }
        Ast::Any => {
            push(program, Inst::Any)?;
        }
        Ast::Class { negated, items } => {
            let items = if case_insensitive {
                fold_items(items)
            } else {
                items.clone()
            };
            push(
                program,
                Inst::Class {
                    negated: *negated,
                    items,
                },
            )?;
        }
        Ast::Start => {
            push(program, Inst::Start)?;
        }
        Ast::End => {
            push(program, Inst::End)?;
        }
        Ast::Concat(items) => {
            for item in items {
                compile(item, case_insensitive, program)?;
            }
        }
        Ast::Alt(branches) => {
            let mut jumps = Vec::new();
            for branch in &branches[..branches.len().saturating_sub(1)] {
                let split = push(program, Inst::Split(0, 0))?;
                let first = program.len();
                compile(branch, case_insensitive, program)?;
                let jump = push(program, Inst::Jmp(0))?;
                jumps.push(jump);
                let second = program.len();
                if let Inst::Split(first_target, second_target) = &mut program[split] {
                    *first_target = first;
                    *second_target = second;
                }
            }
            if let Some(last) = branches.last() {
                compile(last, case_insensitive, program)?;
            }
            let end = program.len();
            for jump in jumps {
                if let Inst::Jmp(target) = &mut program[jump] {
                    *target = end;
                }
            }
        }
        Ast::Repeat { node, min, max } => {
            if min > &MAX_REPEAT || max.is_some_and(|max| max > MAX_REPEAT) {
                return Err(RegexError {
                    message: format!("반복 횟수가 너무 크다(상한 {MAX_REPEAT})"),
                    position: 0,
                });
            }
            for _ in 0..*min {
                compile(node, case_insensitive, program)?;
            }
            match max {
                None => {
                    // `L1: Split(L2, L3); L2: node; Jmp L1; L3:`
                    let split = push(program, Inst::Split(0, 0))?;
                    let body = program.len();
                    compile(node, case_insensitive, program)?;
                    push(program, Inst::Jmp(split))?;
                    let after = program.len();
                    if let Inst::Split(first, second) = &mut program[split] {
                        *first = body;
                        *second = after;
                    }
                }
                Some(max) => {
                    let extra = max.saturating_sub(*min);
                    let mut splits = Vec::new();
                    for _ in 0..extra {
                        let split = push(program, Inst::Split(0, 0))?;
                        let body = program.len();
                        compile(node, case_insensitive, program)?;
                        splits.push((split, body));
                    }
                    let after = program.len();
                    for (split, body) in splits {
                        if let Inst::Split(first, second) = &mut program[split] {
                            *first = body;
                            *second = after;
                        }
                    }
                }
            }
        }
    }
    Ok(())
}

/// 문자 집합의 범위를 소문자로 접는다(입력도 접히므로 `[A-Z]`가 `a`를 받는다).
fn fold_items(items: &[ClassItem]) -> Vec<ClassItem> {
    items
        .iter()
        .map(|item| match item {
            ClassItem::Range(low, high) => ClassItem::Range(fold(*low), fold(*high)),
            other => other.clone(),
        })
        .collect()
}

/// `*`/`?` 와일드카드 패턴을 정규식으로 바꾼다(전체 문자열 일치).
#[must_use]
pub fn wildcard_to_regex(pattern: &str) -> String {
    let mut out = String::with_capacity(pattern.len() + 4);
    out.push('^');
    for character in pattern.chars() {
        match character {
            '*' => out.push_str(".*"),
            '?' => out.push('.'),
            '.' | '+' | '(' | ')' | '[' | ']' | '{' | '}' | '|' | '^' | '$' | '\\' => {
                out.push('\\');
                out.push(character);
            }
            other => out.push(other),
        }
    }
    out.push('$');
    out
}

#[cfg(test)]
mod tests {
    use super::{Regex, wildcard_to_regex};

    fn matches(pattern: &str, text: &str) -> bool {
        Regex::new(pattern)
            .map(|regex| regex.is_match(text))
            .unwrap_or(false)
    }

    #[test]
    fn literals_and_partial_match() {
        assert!(matches("abc", "xxabcxx"));
        assert!(!matches("abc", "ab"));
        assert!(matches("달팽이", "파란 달팽이"));
    }

    #[test]
    fn anchors_and_dot() {
        assert!(matches("^abc$", "abc"));
        assert!(!matches("^abc$", "xabc"));
        assert!(matches("^a.c$", "abc"));
        assert!(!matches("^a.c$", "a\nc"));
    }

    #[test]
    fn quantifiers() {
        assert!(matches("^ab*c$", "ac"));
        assert!(matches("^ab*c$", "abbbc"));
        assert!(!matches("^ab+c$", "ac"));
        assert!(matches("^ab?c$", "abc"));
        assert!(matches("^a{2,3}$", "aa"));
        assert!(matches("^a{2,3}$", "aaa"));
        assert!(!matches("^a{2,3}$", "aaaa"));
        assert!(matches("^a{2,}$", "aaaaaaaa"));
        assert!(matches("^(ab)+$", "ababab"));
    }

    #[test]
    fn classes_and_escapes() {
        assert!(matches(r"^\d{3}$", "123"));
        assert!(!matches(r"^\d{3}$", "12a"));
        assert!(matches(r"^\w+$", "abc_123"));
        assert!(matches(r"^\s$", " "));
        assert!(matches("^[a-c]+$", "abcba"));
        assert!(matches("^[^0-9]+$", "abc"));
        assert!(!matches("^[^0-9]+$", "ab1"));
        assert!(matches(r"^a\.b$", "a.b"));
        assert!(!matches(r"^a\.b$", "axb"));
    }

    #[test]
    fn alternation_and_groups() {
        assert!(matches("^(cat|dog)$", "dog"));
        assert!(!matches("^(cat|dog)$", "cow"));
        assert!(matches("^(?:ab|cd)+$", "abcd"));
        assert!(matches("^a(b|c)*d$", "abcbd"));
    }

    #[test]
    fn case_insensitive_folds_both_sides() {
        let regex = Regex::with_options("^DALPAENG$", true).expect("compile");
        assert!(regex.is_match("dalpaeng"));
        let regex = Regex::with_options("^[A-Z]+$", true).expect("compile");
        assert!(regex.is_match("abc"));
        assert!(
            Regex::with_options("^달팽$", true)
                .map(|re| re.is_match("달팽"))
                .unwrap_or(false)
        );
    }

    #[test]
    fn rejects_broken_patterns() {
        for pattern in ["(abc", "[a-", "a**", "[]", "*a", "a{3,2}"] {
            assert!(Regex::new(pattern).is_err(), "{pattern}는 오류여야 한다");
        }
    }

    #[test]
    fn wildcard_conversion_matches_whole_string() {
        let regex = Regex::new(&wildcard_to_regex("Mob*.img")).expect("compile");
        assert!(regex.is_match("Mob.img"));
        assert!(regex.is_match("Mob010.img"));
        assert!(!regex.is_match("xMob.img"));
        let regex = Regex::new(&wildcard_to_regex("Mob?.img")).expect("compile");
        assert!(regex.is_match("Mob1.img"));
        assert!(!regex.is_match("Mob.img"));
    }

    #[test]
    fn unsupported_escapes_are_errors_not_literals() {
        // 예전에는 `\1`이 리터털 '1', `\b`가 'b'로 조용히 바뀌여 **다른 뜻**의 검색이 됐다.
        for pattern in [
            r"\1",
            r"(a)\1",
            r"^\bMob\b$",
            r"\B",
            r"\Aabc",
            r"abc\Z",
            r"abc\z",
            r"\p{L}+",
            r"\P{L}+",
            r"\x41",
            r"\u0041",
            r"\k<n>",
            r"\Qa.b\E",
            r"a{2}{3}",
            r"[\b]",
        ] {
            let error = Regex::new(pattern).expect_err("문법 오류여야 한다");
            assert!(!error.message.is_empty(), "{pattern}: 메시지가 비었다");
        }

        // 지원하는 이스케이프는 그대로 동작한다(문장부호·제어 문자·문자 클래스).
        assert!(matches(r"^a\.b$", "a.b"));
        assert!(matches(r"^\[x\]$", "[x]"));
        assert!(matches(r"^a\tb$", "a\tb"));
        assert!(
            matches("^a{2}{x}$", "aa{x}"),
            "`{{` 뒤가 숫자가 아니면 리터털이다"
        );
    }

    #[test]
    fn deep_nesting_is_an_error_not_a_stack_overflow() {
        let pattern = "(".repeat(4_000) + "a" + &")".repeat(4_000);
        let error = Regex::new(&pattern).expect_err("중첩 상한");
        assert!(error.message.contains("중첩"), "{error}");

        // 상한 안쪽은 그대로 컴파일·일치한다.
        let pattern = "(".repeat(64) + "a" + &")".repeat(64);
        assert!(
            Regex::new(&pattern)
                .map(|regex| regex.is_match("a"))
                .unwrap_or(false)
        );
    }

    #[test]
    fn pathological_pattern_stays_linear() {
        // 백트래킹 엔진이면 폭발하는 패턴. Pike VM은 프로그램×입력으로 제한된다.
        let regex = Regex::new("^(a+)+$").expect("compile");
        let text = "a".repeat(2_000) + "b";
        assert!(!regex.is_match(&text));
    }
}
