//! 검색 결과 내보내기(SRCH-02): TXT · JSON · XML.
//!
//! 원본 `WzQueryControl`은 결과 표를 `txt`/`json`/`xml`로 저장한다. 여기서는 **문자열만**
//! 만들고(디스크를 모르는 계층), `wcr-app`이 `export_dir`에 쓴다.
//!
//! # 형식
//!
//! * TXT — 머리말 3줄(출처·질의·개수) + `경로<TAB>타입<TAB>값` 줄.
//! * JSON — `{"source":…,"query":…,"count":…,"results":[{"path":…,"indices":[…],"type":…,"value":…}]}`.
//! * XML — `<wcr-search source="…" query="…" count="…"><hit path="…" type="…">값</hit>…`.
//!
//! JSON·XML은 직접 이스케이프한다(새 크레이트 없이, `serde` 미도입 — ADR 0012).
//! XML 1.0은 제어 문자(`U+0000`~`U+001F` 중 탭·줄바꿈·복귀 제외)를 **문서에 담을 수 없다**
//! (문자 참조도 허용되지 않는다). 그래서 그 글자는 `U+FFFD`(치환 문자)로 바꾼다 —
//! 그대로 쓰면 파서가 문서 전체를 거부한다.
//! 골든: `golden/search/hits.{txt,json,xml}`.

use crate::query::SearchHit;

/// 내보낼 검색 한 판.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SearchExport {
    /// 문서 이름(파일/폴더 이름).
    pub source: String,
    /// 검색 조건 요약(사람이 읽는 한 줄).
    pub query: String,
    /// 결과.
    pub hits: Vec<SearchHit>,
}

impl SearchExport {
    /// 새 내보내기 묶음.
    #[must_use]
    pub fn new(source: impl Into<String>, query: impl Into<String>, hits: Vec<SearchHit>) -> Self {
        Self {
            source: source.into(),
            query: query.into(),
            hits,
        }
    }
}

/// TXT 표현.
#[must_use]
pub fn to_txt(export: &SearchExport) -> String {
    let mut out = String::new();
    out.push_str(&format!("출처\t{}\n", sanitize_tsv(&export.source)));
    out.push_str(&format!("질의\t{}\n", sanitize_tsv(&export.query)));
    out.push_str(&format!("결과\t{}건\n", export.hits.len()));
    for hit in &export.hits {
        out.push_str(&format!(
            "{}\t{}\t{}\n",
            sanitize_tsv(&hit.name_path),
            sanitize_tsv(&hit.type_name),
            sanitize_tsv(&hit.value)
        ));
    }
    out
}

fn sanitize_tsv(text: &str) -> String {
    text.replace(['\n', '\r', '\t'], " ")
}

/// JSON 표현.
#[must_use]
pub fn to_json(export: &SearchExport) -> String {
    let mut out = String::from("{");
    out.push_str(&format!("\"source\":{},", json_string(&export.source)));
    out.push_str(&format!("\"query\":{},", json_string(&export.query)));
    out.push_str(&format!("\"count\":{},", export.hits.len()));
    out.push_str("\"results\":[");
    for (index, hit) in export.hits.iter().enumerate() {
        if index > 0 {
            out.push(',');
        }
        out.push_str("{\"path\":");
        out.push_str(&json_string(&hit.name_path));
        out.push_str(",\"indices\":[");
        for (position, part) in hit.indices.iter().enumerate() {
            if position > 0 {
                out.push(',');
            }
            out.push_str(&part.to_string());
        }
        out.push_str("],\"type\":");
        out.push_str(&json_string(&hit.type_name));
        out.push_str(",\"value\":");
        out.push_str(&json_string(&hit.value));
        out.push('}');
    }
    out.push_str("]}\n");
    out
}

/// XML 표현.
#[must_use]
pub fn to_xml(export: &SearchExport) -> String {
    let mut out = String::from("<?xml version=\"1.0\" encoding=\"utf-8\"?>\n");
    out.push_str(&format!(
        "<wcr-search source=\"{}\" query=\"{}\" count=\"{}\">\n",
        xml_escape_attr(&export.source),
        xml_escape_attr(&export.query),
        export.hits.len()
    ));
    for hit in &export.hits {
        out.push_str(&format!(
            "  <hit path=\"{}\" indices=\"{}\" type=\"{}\">{}</hit>\n",
            xml_escape_attr(&hit.name_path),
            hit.indices
                .iter()
                .map(usize::to_string)
                .collect::<Vec<_>>()
                .join(","),
            xml_escape_attr(&hit.type_name),
            xml_escape(&hit.value)
        ));
    }
    out.push_str("</wcr-search>\n");
    out
}

fn json_string(text: &str) -> String {
    let mut out = String::with_capacity(text.len() + 2);
    out.push('"');
    for character in text.chars() {
        match character {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            '\u{08}' => out.push_str("\\b"),
            '\u{0C}' => out.push_str("\\f"),
            character if (character as u32) < 0x20 => {
                out.push_str(&format!("\\u{:04x}", character as u32));
            }
            other => out.push(other),
        }
    }
    out.push('"');
    out
}

fn xml_escape(text: &str) -> String {
    xml_escape_inner(text, false)
}

fn xml_escape_attr(text: &str) -> String {
    xml_escape_inner(text, true)
}

fn xml_escape_inner(text: &str, escape_whitespace: bool) -> String {
    let mut out = String::with_capacity(text.len());
    for character in text.chars() {
        match character {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&apos;"),
            '\t' if escape_whitespace => out.push_str("&#x9;"),
            '\n' if escape_whitespace => out.push_str("&#xA;"),
            '\r' if escape_whitespace => out.push_str("&#xD;"),
            // XML 1.0의 Char 프로덕션 밖(제어 문자·U+FFFE·U+FFFF)은 표현할 수 없다.
            character if is_xml_forbidden(character) => out.push('\u{FFFD}'),
            other => out.push(other),
        }
    }
    out
}

/// XML 1.0 문서에 넣을 수 없는 글자인가.
fn is_xml_forbidden(character: char) -> bool {
    matches!(character as u32, 0x00..=0x08 | 0x0B | 0x0C | 0x0E..=0x1F | 0xFFFE | 0xFFFF)
}

#[cfg(test)]
mod tests {
    use super::{SearchExport, to_json, to_txt, to_xml};
    use crate::query::SearchHit;

    fn export() -> SearchExport {
        SearchExport::new(
            "String.wz",
            "이름 포함 \"달팽\" · 값 종류 전체 / 이미지 내부 포함",
            vec![
                SearchHit {
                    name_path: "Mob.img/100100".to_owned(),
                    indices: vec![0, 0],
                    type_name: "string".to_owned(),
                    value: "달팽이".to_owned(),
                },
                SearchHit {
                    name_path: "Mob.img/quote\"tab\there".to_owned(),
                    indices: vec![0, 2],
                    type_name: "string".to_owned(),
                    value: "a<b & c".to_owned(),
                },
            ],
        )
    }

    #[test]
    fn txt_has_header_and_tab_separated_rows() {
        let text = to_txt(&export());
        let lines: Vec<&str> = text.lines().collect();
        assert_eq!(lines[0], "출처\tString.wz");
        assert_eq!(lines[2], "결과\t2건");
        assert_eq!(lines[3], "Mob.img/100100\tstring\t달팽이");
        // 탭·줄바꿈은 경로/타입/값 전부에서 공백으로 바뀐다(TSV 열 수가 유지된다).
        assert_eq!(lines[4], "Mob.img/quote\"tab here\tstring\ta<b & c");
        assert_eq!(lines[4].split('\t').count(), 3);

        let dirty = SearchExport::new(
            "A\tB\nC.wz",
            "이름\t질의\r\n줄",
            vec![SearchHit {
                name_path: "p\t1\n2".to_owned(),
                indices: vec![0],
                type_name: "str\ting".to_owned(),
                value: "v\r\n1".to_owned(),
            }],
        );
        let dirty_txt = to_txt(&dirty);
        let dirty_lines: Vec<&str> = dirty_txt.lines().collect();
        assert_eq!(dirty_lines.len(), 4, "{dirty_txt}");
        assert_eq!(dirty_lines[0].split('\t').count(), 2);
        assert_eq!(dirty_lines[1].split('\t').count(), 2);
        assert_eq!(dirty_lines[3].split('\t').count(), 3);
    }

    #[test]
    fn json_escapes_and_keeps_indices() {
        let json = to_json(&export());
        assert!(json.starts_with('{') && json.ends_with("}\n"));
        assert!(json.contains("\"count\":2"));
        assert!(json.contains("\"indices\":[0,0]"));
        assert!(json.contains("\\\"tab\\there"), "{json}");
        assert!(!json.contains('\t'));
    }

    #[test]
    fn xml_escapes_values() {
        let xml = to_xml(&export());
        assert!(xml.contains("<wcr-search source=\"String.wz\""));
        assert!(xml.contains("count=\"2\""));
        assert!(xml.contains("a&lt;b &amp; c"));
        assert!(xml.contains("indices=\"0,2\""));
    }

    #[test]
    fn xml_replaces_characters_xml_cannot_carry() {
        // WZ 값에 섞일 수 있는 제어 문자는 XML 1.0 문서에 담을 수 없다(문자 참조도 금지).
        // 그대로 쓰면 파서가 문서 전체를 거부하므로 치환 문자로 바꿉다.
        let export = SearchExport::new(
            "String.wz",
            "질의",
            vec![SearchHit {
                name_path: "Mob.img/bell".to_owned(),
                indices: vec![0, 1],
                type_name: "string".to_owned(),
                value: "bell\u{07}char\u{0B}".to_owned(),
            }],
        );
        let xml = to_xml(&export);
        assert!(!xml.contains('\u{07}'), "XML에 제어 문자가 그대로 들어갔다");
        assert!(!xml.contains('\u{0B}'));
        assert!(xml.contains("bell\u{FFFD}char\u{FFFD}"), "{xml}");
        // 속성 안의 탭·줄바꿈·복귀는 XML 1.0 정규화를 피하도록 문자 참조로 이스케이프하고, 본문은 그대로 유지한다.
        let export = SearchExport::new(
            "X.wz",
            "a\tb\nc\rd",
            vec![SearchHit {
                name_path: "p\tq".to_owned(),
                indices: vec![0],
                type_name: "string".to_owned(),
                value: "a\tb\nc\rd".to_owned(),
            }],
        );
        let xml = to_xml(&export);
        assert!(xml.contains("query=\"a&#x9;b&#xA;c&#xD;d\""), "{xml}");
        assert!(xml.contains("path=\"p&#x9;q\""), "{xml}");
        assert!(xml.contains(">a\tb\nc\rd</hit>"), "{xml}");
    }

    #[test]
    fn empty_result_still_forms_valid_documents() {
        let export = SearchExport::new("X.wz", "질의", Vec::new());
        assert!(to_txt(&export).contains("결과\t0건"));
        assert!(to_json(&export).ends_with("\"results\":[]}\n"));
        assert!(to_xml(&export).contains("count=\"0\""));
    }
}
