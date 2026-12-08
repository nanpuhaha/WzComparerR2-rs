//! NPC 대사 모델 (CHR-06) — 원본 `NpcQuote.cs`.
//!
//! `String.wz/Npc.img/<ID>`의 `n0..n99`·`f0..`·`w0..`·`d0..` 값을 읽고, 대사 안의 태그
//! (`#p<ID>#` NPC 이름, `#m<ID>#` 맵 이름, `#t<ID>#` 아이템 이름 …)를 문자열 사전으로 바꾼다.
//!
//! # 원본과 같은 점
//!
//! * `n`/`f`/`w`/`d` 각각 0부터 99까지, 값이 있는 것만 담는다.
//! * 태그는 `#(p|o|m|t|q|i|v|y|illu)<1~9자리>…#` 꼴이고, 이름이 없으면 ID 문자열로 대체한다.
//! * 쓰지 않는 태그(`#b`·`#k`·`#r` 등)는 지우고, `#n`은 공백으로 바꾼다.
//!
//! # 원본과 다른 점(의도)
//!
//! * `#es`는 `items`처럼 `es`로 접힌다 — 원본은 피신시킬 때 `#`를 남겨 `#es`가 그대로 노출된다.
//! * `SpecialQuote`(`Npc.img/<ID>/dialogue` 노드)와 `bubble`(퀘스트별 대사)은 `StringLinker`가
//!   노드를 빌려 주지 않으므로(`find_node_from_source` 미이식) 비어 있다 — 앱이 원본 노드를
//!   들고 있을 때 [`NpcQuote::push_special`]로 채운다.

use std::collections::BTreeMap;

use crate::string_linker::{StringLinker, StringTable};

/// NPC 대사 묶음(원본 `NpcQuote`).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct NpcQuote {
    /// 기본 대사(`n0`…).
    pub n_quote: BTreeMap<i32, String>,
    /// `f0`…
    pub f_quote: BTreeMap<i32, String>,
    /// `w0`…
    pub w_quote: BTreeMap<i32, String>,
    /// `d0`…
    pub d_quote: BTreeMap<i32, String>,
    /// 대화(`dialogue`) 노드에서 온 대사(앱이 채운다).
    pub special_quote: BTreeMap<i32, String>,
}

impl NpcQuote {
    /// 문자열 사전에서 NPC 대사를 만든다(원본 `NpcQuote.CreateFromNode`).
    ///
    /// 사전에 NPC가 없으면 `None`.
    #[must_use]
    pub fn from_linker(npc_id: i32, linker: &StringLinker) -> Option<Self> {
        let entry = linker.get(StringTable::Npc, npc_id)?;
        let mut quote = Self::default();
        for kind in ["n", "f", "w", "d"] {
            for index in 0..100 {
                let key = format!("{kind}{index}");
                let Some(text) = entry.get(&key) else {
                    continue;
                };
                let text = parse_string(text, linker);
                match kind {
                    "n" => {
                        quote.n_quote.insert(index, text);
                    }
                    "f" => {
                        quote.f_quote.insert(index, text);
                    }
                    "w" => {
                        quote.w_quote.insert(index, text);
                    }
                    "d" => {
                        quote.d_quote.insert(index, text);
                    }
                    _ => {}
                }
            }
        }
        Some(quote)
    }

    /// `dialogue` 노드의 자식(`<ID>` → 대사)을 `special_quote`에 넣는다.
    pub fn push_special(&mut self, id: i32, text: &str, linker: &StringLinker) {
        self.special_quote.insert(id, parse_string(text, linker));
    }

    /// 대사 총 개수(진단용).
    #[must_use]
    pub fn len(&self) -> usize {
        self.n_quote.len()
            + self.f_quote.len()
            + self.w_quote.len()
            + self.d_quote.len()
            + self.special_quote.len()
    }

    /// 대사가 하나도 없는가.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }
}

/// 원본 `stringParse` — 태그 치환 + 미사용 태그 제거.
#[must_use]
pub fn parse_string(text: &str, linker: &StringLinker) -> String {
    let mut out = String::with_capacity(text.len());
    let chars: Vec<char> = text.chars().collect();
    let mut index = 0_usize;
    while index < chars.len() {
        if chars[index] != '#' {
            out.push(chars[index]);
            index += 1;
            continue;
        }
        // `#` 뒤 태그 글자(영문 1~4자) + 숫자 + `#`.
        let mut cursor = index + 1;
        let mut tag = String::new();
        while cursor < chars.len() && chars[cursor].is_ascii_alphabetic() && tag.len() < 4 {
            tag.push(chars[cursor]);
            cursor += 1;
        }
        let lower = tag.to_ascii_lowercase();
        if !matches!(
            lower.as_str(),
            "p" | "o" | "m" | "t" | "q" | "i" | "v" | "y" | "illu"
        ) {
            // 태그가 아니면 `#`을 그대로 둔다(색 태그는 아래 제거 목록이 처리한다).
            out.push('#');
            index += 1;
            continue;
        }
        while cursor < chars.len() && chars[cursor].is_whitespace() {
            cursor += 1;
        }
        let digits_start = cursor;
        while cursor < chars.len() && chars[cursor].is_ascii_digit() {
            cursor += 1;
        }
        let digits: String = chars[digits_start..cursor].iter().collect();
        let Some(end) = chars[cursor..].iter().position(|c| *c == '#') else {
            out.push('#');
            index += 1;
            continue;
        };
        if digits.is_empty() || digits.len() > 9 {
            out.push('#');
            index += 1;
            continue;
        }
        let id: i32 = digits.parse().unwrap_or(-1);
        out.push_str(&lookup_name(&lower, id, linker));
        index = cursor + end + 1;
    }
    // 미사용 태그 제거(원본 `stringParse` 뒷부분).
    //
    // 원본은 `#es`를 `#ＥＳ`로 피신시킨 뒤 `#e`를 지우고 `ＥＳ`를 `es`로 되돌리는데, 피신시킬 때
    // `#`를 남기므로 결과가 `#es`(샵 포함)로 돌아온다 — 영어 복수 접미사가 그대로 노출된다.
    // 여기서는 **먼저** `#es`를 다른 문자로 바꿔 두고 `#e`를 지운 뒤 `es`로 되돌려
    // `item#es` → `items`가 되게 한다(태그의 의도대로, 원본보다 낫다).
    //
    // 피신 자리에 원본처럼 전각 `ＥＳ`를 쓰면, 대사 안의 정상적인 전각 글자 `ＥＳ`까지
    // `es`로 손상되므로 단어 중간에 나올 수 없는 제어 문자를 표지로 쓴다.
    const ES_MARK: char = '\u{1}';
    out = out.replace("#es", &format!("{ES_MARK}s"));
    for tag in [
        "#b", "#k", "#kk", "#K", "#r", "#g", "#l", "#eqp#", "#e", "#E",
    ] {
        out = out.replace(tag, "");
    }
    out = out.replace(ES_MARK, "");
    out.replace("#n", " ")
}

fn lookup_name(tag: &str, id: i32, linker: &StringLinker) -> String {
    let fallback = || id.to_string();
    match tag {
        "p" => linker
            .get(StringTable::Npc, id)
            .map(|entry| entry.name.clone())
            .unwrap_or_else(fallback),
        "o" => {
            if id >= 100_000_000 {
                linker
                    .get(StringTable::Map, id)
                    .and_then(|entry| entry.map_name())
                    .map(str::to_owned)
                    .unwrap_or_else(fallback)
            } else {
                linker
                    .get(StringTable::Mob, id)
                    .map(|entry| entry.name.clone())
                    .unwrap_or_else(fallback)
            }
        }
        "m" => linker
            .get(StringTable::Map, id)
            .and_then(|entry| entry.map_name())
            .map(str::to_owned)
            .unwrap_or_else(fallback),
        "t" | "i" | "v" => linker
            .get(StringTable::Item, id)
            .or_else(|| linker.get(StringTable::Eqp, id))
            .map(|entry| entry.name.clone())
            .unwrap_or_else(fallback),
        "q" => linker
            .get(StringTable::Skill, id)
            .map(|entry| entry.name.clone())
            .unwrap_or_else(fallback),
        "y" => linker
            .get(StringTable::Quest, id)
            .map(|entry| entry.name.clone())
            .unwrap_or_else(fallback),
        _ => id.to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::{NpcQuote, parse_string};
    use crate::string_linker::{StringLinker, StringResult, StringTable};

    fn linker() -> StringLinker {
        let mut linker = StringLinker::new();
        let mut npc = StringResult {
            name: "상인".to_owned(),
            ..StringResult::default()
        };
        npc.extra
            .insert("n0".to_owned(), "#p1000000#의 가게".to_owned());
        npc.extra
            .insert("f0".to_owned(), "#b안녕#k #n반가워".to_owned());
        linker.insert(StringTable::Npc, 100, npc);
        linker.insert(
            StringTable::Npc,
            1_000_000,
            StringResult {
                name: "상인".to_owned(),
                ..StringResult::default()
            },
        );
        let mut map = StringResult {
            name: "헤네시스 : 마을".to_owned(),
            ..StringResult::default()
        };
        map.extra.insert("mapName".to_owned(), "마을".to_owned());
        linker.insert(StringTable::Map, 100_000_000, map);
        linker
    }

    #[test]
    fn quotes_are_collected_by_letter() {
        let quote = NpcQuote::from_linker(100, &linker()).expect("quote");
        assert_eq!(
            quote.n_quote.get(&0).map(String::as_str),
            Some("상인의 가게")
        );
        assert_eq!(
            quote.f_quote.get(&0).map(String::as_str),
            Some("안녕  반가워"),
            "#k 뒤 공백이 남고 #n이 공백으로 바뀐다(원본과 같다)"
        );
        assert_eq!(quote.len(), 2);
        assert!(NpcQuote::from_linker(999, &linker()).is_none());
    }

    #[test]
    fn tags_are_replaced_by_names_or_ids() {
        let linker = linker();
        assert_eq!(parse_string("#m100000000#으로", &linker), "마을으로");
        assert_eq!(parse_string("#p9999999#", &linker), "9999999");
        assert_eq!(parse_string("#t1234567#", &linker), "1234567");
        assert_eq!(parse_string("#b파랑#k 기본", &linker), "파랑 기본");
        assert_eq!(parse_string("줄#n바꿈", &linker), "줄 바꿈");
    }

    #[test]
    fn plural_suffix_becomes_es_without_the_hash() {
        // 원본은 `#es`를 피신시킬 때 `#`를 남겨 `#es`가 그대로 나온다(영어 복수 접미사가 노출된다).
        // 여기서는 `#e`를 먼저 지워 `items`가 된다 — 태그의 의도대로다(의도적 차이).
        let linker = linker();
        assert_eq!(parse_string("item#es", &linker), "items");
        assert_eq!(parse_string("#E아이템", &linker), "아이템");
        // 회귀(교차 리뷰 M6): 대사 안의 정상 전각 `ＥＳ`는 손상되지 않는다.
        assert_eq!(parse_string("ＴＥＳＴ", &linker), "ＴＥＳＴ");
    }

    #[test]
    fn malformed_tags_stay_literal() {
        let linker = linker();
        assert_eq!(parse_string("#p#", &linker), "#p#");
        assert_eq!(parse_string("끝 #p123", &linker), "끝 #p123");
        assert_eq!(parse_string("#c10%#", &linker), "#c10%#");
    }
}
