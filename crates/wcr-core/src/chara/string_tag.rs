//! 문자열 태그 변환 (CHR-06) — 원본 `StringTagConverter.cs`.
//!
//! `Etc/DateListWZ2.img`는 실제 날짜 대신 `키|분류|표시형식` 토큰을 아이템 설명에 넣는다.
//! 원본 `ConvertDateWZ2`는 그 토큰을 `DateList/키/분류`의 `yyyyMMddHHmm` 값과
//! `returnType/표시형식`으로 바꾼다.
//!
//! # 원본과 같은 점
//!
//! * `|`가 하나도 없으면(조각 2개 미만) 원문 그대로.
//! * 날짜 값이 없거나 12자리 `yyyyMMddHHmm`로 해석되지 않으면 원문 그대로.
//! * 표시형식이 없으면 `{YYYY}년 {MM}월 {DD}일 {hh}시 {mm}분`.
//! * `{YYYY}`·`{YY}`·`{MM}`·`{M}`·`{DD}`·`{D}`·`{hh}`·`{h}`·`{mm}`·`{m}`만 바꾸고 나머지
//!   글자는 그대로 둔다.

use crate::chara::link::{NoLookup, NodeLookup, lookup};
use crate::chara::value::read_string;

/// 날짜 토큰을 실제 날짜 문구로 바꾼다(원본 `StringTagConverter.ConvertDateWZ2`).
///
/// `Etc/DateListWZ2.img`를 찾는 조회기가 필요하다([`NodeLookup`]).
#[must_use]
pub fn convert_date_wz2<L: NodeLookup + ?Sized>(info: &str, find: &L) -> String {
    let parts: Vec<&str> = info.split('|').filter(|part| !part.is_empty()).collect();
    if parts.len() < 2 {
        return info.to_owned();
    }
    let Some(date_list) = lookup(find, "Etc/DateListWZ2.img") else {
        return info.to_owned();
    };
    let Some(datetime) = date_list
        .find_path(&format!("DateList/{}/{}", parts[0], parts[1]))
        .and_then(read_string)
    else {
        return info.to_owned();
    };
    let Some(time) = DateTime12::parse(&datetime) else {
        return info.to_owned();
    };
    let mut format = None;
    if parts.len() == 3
        && let Some(text) = date_list
            .find_path(&format!("returnType/{}", parts[2]))
            .and_then(read_string)
    {
        format = Some(text);
    }
    let format = format.unwrap_or_else(|| "{YYYY}년 {MM}월 {DD}일 {hh}시 {mm}분".to_owned());
    time.format(&format)
}

/// `yyyyMMddHHmm`(12자리) 시각.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct DateTime12 {
    year: i32,
    month: u32,
    day: u32,
    hour: u32,
    minute: u32,
}

impl DateTime12 {
    fn parse(text: &str) -> Option<Self> {
        let text = text.trim();
        if text.len() != 12 || !text.bytes().all(|byte| byte.is_ascii_digit()) {
            return None;
        }
        let year = text.get(0..4)?.parse().ok()?;
        let month: u32 = text.get(4..6)?.parse().ok()?;
        let day: u32 = text.get(6..8)?.parse().ok()?;
        let hour: u32 = text.get(8..10)?.parse().ok()?;
        let minute: u32 = text.get(10..12)?.parse().ok()?;
        // 원본은 `DateTime.TryParseExact("yyyyMMddHHmm")` — 달력에 없는 날짜는 거부한다
        // (`202602312359`·`000001010000`). 예전에는 "1~31일"만 보아 통과시겼다.
        if !(1..=12).contains(&month)
            || day == 0
            || day > days_in_month(year, month)
            || hour > 23
            || minute > 59
            || year < 1
        {
            return None;
        }
        Some(Self {
            year,
            month,
            day,
            hour,
            minute,
        })
    }

    fn format(&self, format: &str) -> String {
        let mut out = String::with_capacity(format.len() + 8);
        let mut rest = format;
        while let Some(start) = rest.find('{') {
            out.push_str(rest.get(..start).unwrap_or(""));
            let after = rest.get(start..).unwrap_or("");
            // `{{`는 원본처럼 그대로 둔다(닫는 괄호도 없는 것으로 본다).
            if let Some(escaped) = after.strip_prefix("{{") {
                out.push_str("{{");
                rest = escaped;
                continue;
            }
            let Some(end) = after.find('}') else {
                out.push_str(after);
                return out;
            };
            let token = after.get(1..end).unwrap_or("");
            // 미닫힘 `{`가 뒤쪽 토큰을 통째로 삼키지 않도록, 사이에 `{`가 또 있으면
            // 마지막 `{`로 다시 맞춘다(`{안내: {YYYY}년 {MM}월` 같은 문구).
            if token.contains('{')
                && let Some(inner) = after.get(..end).and_then(|head| head.rfind('{'))
                && inner > 0
            {
                out.push_str(after.get(..inner).unwrap_or(""));
                rest = after.get(inner..).unwrap_or("");
                continue;
            }
            match token {
                "YYYY" => out.push_str(&format!("{:04}", self.year)),
                "YY" => out.push_str(&format!("{:02}", self.year.rem_euclid(100))),
                "MM" => out.push_str(&format!("{:02}", self.month)),
                "M" => out.push_str(&self.month.to_string()),
                "DD" => out.push_str(&format!("{:02}", self.day)),
                "D" => out.push_str(&self.day.to_string()),
                "hh" => out.push_str(&format!("{:02}", self.hour)),
                "h" => out.push_str(&self.hour.to_string()),
                "mm" => out.push_str(&format!("{:02}", self.minute)),
                "m" => out.push_str(&self.minute.to_string()),
                _ => out.push_str(after.get(..=end).unwrap_or("")),
            }
            rest = after.get(end + 1..).unwrap_or("");
        }
        out.push_str(rest);
        out
    }
}

/// 그 달의 일수(윤년 포함) — `DateTime.TryParseExact`가 하는 달력 검사의 대응.
fn days_in_month(year: i32, month: u32) -> u32 {
    match month {
        1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
        4 | 6 | 9 | 11 => 30,
        2 => {
            let leap = (year % 4 == 0 && year % 100 != 0) || year % 400 == 0;
            if leap { 29 } else { 28 }
        }
        _ => 0,
    }
}

/// 조회기 없이 부르는 편의 함수 — `DateListWZ2.img`를 못 찾으므로 원문이 그대로 나온다.
#[must_use]
pub fn convert_date_wz2_plain(info: &str) -> String {
    convert_date_wz2(info, &NoLookup)
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;

    use wcr_wz::WzNode;

    use super::convert_date_wz2;
    use crate::chara::link::{NoLookup, NodeLookup};

    struct Bag<'a> {
        nodes: BTreeMap<String, &'a WzNode>,
    }

    impl NodeLookup for Bag<'_> {
        fn find(&self, path: &str) -> Option<&WzNode> {
            self.nodes.get(path).copied()
        }
    }

    fn date_list() -> WzNode {
        let mut image = WzNode::directory("DateListWZ2.img");
        let mut date_list = WzNode::directory("DateList");
        let mut group = WzNode::directory("1");
        group.push(WzNode::string("2", "202612312359"));
        date_list.push(group);
        image.push(date_list);
        let mut return_type = WzNode::directory("returnType");
        return_type.push(WzNode::string("A", "{YYYY}-{MM}-{DD} {hh}:{mm}"));
        image.push(return_type);
        image
    }

    #[test]
    fn converts_with_default_format() {
        let image = date_list();
        let mut nodes = BTreeMap::new();
        nodes.insert("Etc/DateListWZ2.img".to_owned(), &image);
        let bag = Bag { nodes };
        assert_eq!(convert_date_wz2("1|2", &bag), "2026년 12월 31일 23시 59분");
    }

    #[test]
    fn shallow_parts_use_bag() {
        let image = date_list();
        let bag = Bag {
            nodes: BTreeMap::from([("Etc/DateListWZ2.img".to_owned(), &image)]),
        };
        assert_eq!(convert_date_wz2("1|2|A", &bag), "2026-12-31 23:59");
    }

    #[test]
    fn missing_or_bad_values_keep_the_text() {
        let empty = WzNode::directory("DateListWZ2.img");
        let bag = Bag {
            nodes: BTreeMap::from([("Etc/DateListWZ2.img".to_owned(), &empty)]),
        };
        assert_eq!(convert_date_wz2("1|2", &bag), "1|2");
        assert_eq!(convert_date_wz2("plain", &NoLookup), "plain");
        assert_eq!(convert_date_wz2("a|b", &NoLookup), "a|b");
    }

    #[test]
    fn out_of_range_dates_are_rejected() {
        let mut image = WzNode::directory("DateListWZ2.img");
        let mut date_list = WzNode::directory("DateList");
        let mut group = WzNode::directory("1");
        group.push(WzNode::string("2", "202613312359"));
        // 달력에 없는 날짜(2월 31일·년도 0)도 원본 `TryParseExact`처럼 거부한다.
        group.push(WzNode::string("3", "202602312359"));
        group.push(WzNode::string("4", "000001010000"));
        // 윤년은 맞는다.
        group.push(WzNode::string("5", "202402292359"));
        date_list.push(group);
        image.push(date_list);
        let bag = Bag {
            nodes: BTreeMap::from([("Etc/DateListWZ2.img".to_owned(), &image)]),
        };
        assert_eq!(convert_date_wz2("1|2", &bag), "1|2");
        assert_eq!(convert_date_wz2("1|3", &bag), "1|3", "2월 31일");
        assert_eq!(convert_date_wz2("1|4", &bag), "1|4", "년도 0");
        assert_eq!(convert_date_wz2("1|5", &bag), "2024년 02월 29일 23시 59분");
    }

    /// 미닫힘 `{`가 뒤쪽 토큰을 삼키지 않는다.
    #[test]
    fn unclosed_braces_do_not_swallow_later_tokens() {
        let mut image = date_list();
        if let Some(return_type) = image
            .children
            .iter_mut()
            .find(|child| child.name == "returnType")
        {
            return_type.push(WzNode::string("B", "{안내: {YYYY}년 {MM}월"));
            return_type.push(WzNode::string("C", "{{YYYY}}"));
        }
        let bag = Bag {
            nodes: BTreeMap::from([("Etc/DateListWZ2.img".to_owned(), &image)]),
        };
        assert_eq!(
            convert_date_wz2("1|2|B", &bag),
            "{안내: 2026년 12월",
            "앞의 미닫힘 `{{`가 `{{YYYY}}`를 막지 않는다"
        );
        assert_eq!(convert_date_wz2("1|2|C", &bag), "{{YYYY}}");
    }
}
