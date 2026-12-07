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

use crate::chara::link::{NodeLookup, NoLookup, lookup};
use crate::chara::value::read_string;

/// 날짜 토큰을 실제 날짜 문구로 바꾼다(원본 `StringTagConverter.ConvertDateWZ2`).
///
/// `Etc/DateListWZ2.img`를 찾는 조회기가 필요하다([`NodeLookup`]).
#[must_use]
pub fn convert_date_wz2<L: NodeLookup + ?Sized>(info: &str, find: &L) -> String {
    let parts: Vec<&str> = info
        .split('|')
        .filter(|part| !part.is_empty())
        .collect();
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
        if !(1..=12).contains(&month) || !(1..=31).contains(&day) || hour > 23 || minute > 59 {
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
            let Some(end) = after.find('}') else {
                out.push_str(after);
                return out;
            };
            let token = after.get(1..end).unwrap_or("");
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
    use crate::chara::link::{NodeLookup, NoLookup};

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
        assert_eq!(
            convert_date_wz2("1|2", &bag),
            "2026년 12월 31일 23시 59분"
        );
    }

    #[test]
    fn shallow_parts_use_bag() {
        let image = date_list();
        let bag = Bag {
            nodes: BTreeMap::from([("Etc/DateListWZ2.img".to_owned(), &image)]),
        };
        assert_eq!(
            convert_date_wz2("1|2|A", &bag),
            "2026-12-31 23:59"
        );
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
        date_list.push(group);
        image.push(date_list);
        let bag = Bag {
            nodes: BTreeMap::from([("Etc/DateListWZ2.img".to_owned(), &image)]),
        };
        assert_eq!(convert_date_wz2("1|2", &bag), "1|2");
    }
}
