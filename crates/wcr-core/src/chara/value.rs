//! 노드 값 읽기 헬퍼 — 원본 `Wz_Node.GetValueEx<T>` 대응.
//!
//! 원본 C#은 `GetValueEx<int>(기본값)`처럼 **값 타입이 다르면 기본값으로 떨어지는** 읽기를
//! 곳곳에서 쓴다. Slice 2의 모델들(`Skill`/`Mob`/`Npc`/`SetItem`/`Potential`/`Addition`)이 같은
//! 규칙을 공유하도록 여기에 모은다(`chara::gear`의 지역 헬퍼는 Slice 1 그대로 둔다).

use wcr_wz::{WzNode, WzValue};

/// 정수(없거나 다른 타입이면 `None`).
#[must_use]
pub fn read_int(node: &WzNode) -> Option<i32> {
    match &node.value {
        WzValue::Int(value) => Some(*value),
        WzValue::Short(value) => Some(i32::from(*value)),
        WzValue::UInt(value) => i32::try_from(*value).ok(),
        WzValue::Long(value) => i32::try_from(*value).ok(),
        WzValue::Bool(value) => Some(i32::from(*value)),
        _ => None,
    }
}

/// 정수(숫자 문자열도 읽는다) — 원본 `GetValueEx<int>`.
///
/// 원본 `Wz_Node.GetValue<T>`는 `value is T`가 아니면 `ObjectConverter.TryParse`로
/// **문자열을 숫자로 바꾼다**. 실제 `Map`의 `life/<n>/id`는 문자열(`"1541067"`)이라
/// 이 규칙이 없으면 등장 몹·NPC 목록이 통째로 빈다. Slice 3 이전 모델(`read_int`)은
/// 동작을 바꾸지 않도록 그대로 두고, CHR-06 모델들이 이 함수를 쓴다.
#[must_use]
pub fn read_int_ex(node: &WzNode) -> Option<i32> {
    read_int(node).or_else(|| match &node.value {
        WzValue::String(text) => text.trim().parse().ok(),
        // C# `Convert.ToInt32(double)`는 짝수 반올림(`Math.Round` 기본)이고, NaN·무한대·범위 밖은
        // 예외다. 예전에는 `as i32` 포화 변환 때문에 `NaN`이 `0`, `±Inf`가 `±i32::MAX`가 되어
        // 기본값(`-1` 등)을 덮어썼다.
        WzValue::Float(value) => double_to_int(f64::from(*value)),
        WzValue::Double(value) => double_to_int(*value),
        _ => None,
    })
}

/// `Convert.ToInt32(double)` — 짝수 반올림 후 `i32` 범위 안일 때만 값.
///
/// `NaN`·`±Inf`·범위 밖은 `None`(원본은 `OverflowException` — 읽는 쪽이 기본값을 쓴다).
fn double_to_int(value: f64) -> Option<i32> {
    let rounded = value.round_ties_even();
    if !rounded.is_finite() || rounded < f64::from(i32::MIN) || rounded > f64::from(i32::MAX) {
        return None;
    }
    Some(rounded as i32)
}

/// 실수(숫자 문자열도 읽는다) — 원본 `GetValueEx<float>`.
#[must_use]
pub fn read_f64_ex(node: &WzNode) -> Option<f64> {
    read_f64(node).or_else(|| match &node.value {
        WzValue::String(text) => text.trim().parse().ok(),
        _ => None,
    })
}

/// 64비트 정수(`maxHP`처럼 int 범위를 넘는 값).
#[must_use]
pub fn read_i64(node: &WzNode) -> Option<i64> {
    match &node.value {
        WzValue::Int(value) => Some(i64::from(*value)),
        WzValue::Short(value) => Some(i64::from(*value)),
        WzValue::UInt(value) => Some(i64::from(*value)),
        WzValue::Long(value) => Some(*value),
        WzValue::Bool(value) => Some(i64::from(*value)),
        _ => None,
    }
}

/// 링크 ID(정수 또는 숫자 문자열 `"0100100"`).
#[must_use]
pub(crate) fn read_link_id(node: &WzNode) -> Option<i32> {
    read_int(node).or_else(|| match &node.value {
        WzValue::String(text) => {
            let trimmed = text.trim();
            if !trimmed.is_empty() && trimmed.bytes().all(|b| b.is_ascii_digit()) {
                trimmed.parse().ok()
            } else {
                None
            }
        }
        _ => None,
    })
}

/// 실수(정수도 실수로 읽는다 — 원본 `GetValueEx<float>`는 숫자면 받는다).
#[must_use]
pub fn read_f64(node: &WzNode) -> Option<f64> {
    match &node.value {
        WzValue::Float(value) => Some(f64::from(*value)),
        WzValue::Double(value) => Some(*value),
        WzValue::Int(value) => Some(f64::from(*value)),
        WzValue::Short(value) => Some(f64::from(*value)),
        WzValue::UInt(value) => Some(f64::from(*value)),
        WzValue::Long(value) => Some(*value as f64),
        _ => None,
    }
}

/// 문자열.
#[must_use]
pub fn read_string(node: &WzNode) -> Option<String> {
    match &node.value {
        WzValue::String(value) => Some(value.clone()),
        _ => None,
    }
}

/// 노드 값 → 문자열(원본 `Convert.ToString`).
#[must_use]
pub fn value_text(node: &WzNode) -> Option<String> {
    match &node.value {
        WzValue::String(text) => Some(text.clone()),
        WzValue::Int(value) => Some(value.to_string()),
        WzValue::Short(value) => Some(value.to_string()),
        WzValue::Long(value) => Some(value.to_string()),
        WzValue::UInt(value) => Some(value.to_string()),
        WzValue::Bool(value) => Some(if *value { "True" } else { "False" }.to_owned()),
        WzValue::Float(value) => Some(format_float(f64::from(*value))),
        WzValue::Double(value) => Some(format_float(*value)),
        _ => None,
    }
}

/// C# `float.ToString()`와 같이 뒤쪽 0을 지운다(`1.5`, `2`).
#[must_use]
pub fn format_float(value: f64) -> String {
    // 정수로 떨어져도 `i64` 범위 밖(`1e20`)이면 `as i64`가 포화해
    // `9223372036854775807`이 된다(교차 리뷰 재현). 그때는 f64 표기를 그대로 쓴다.
    if value.is_finite()
        && (value - value.round()).abs() < f64::EPSILON
        && value >= i64::MIN as f64
        // `i64::MAX as f64`는 `2^63`으로 **반올림**된다. `<=`로 두면 `2.0_f64.powi(63)`이
        // 범위 안으로 들어와 `as i64` 포화(9223372036854775807)로 1이 틀린다(교차 리뷰 재현).
        && value < i64::MAX as f64
    {
        return format!("{}", value.round() as i64);
    }
    let mut text = format!("{value}");
    if text.contains('.') {
        while text.ends_with('0') {
            text.pop();
        }
        if text.ends_with('.') {
            text.pop();
        }
    }
    text
}

/// 벡터 값(`lt`/`rb`).
#[must_use]
pub fn read_vector(node: &WzNode) -> Option<(i32, i32)> {
    match node.value {
        WzValue::Vector { x, y } => Some((x, y)),
        _ => None,
    }
}

/// 자식이 숫자 이름(0, 1, 2 …)인 목록을 차례로 읽는다(원본의 `for (i=0;;i++)` 패턴).
pub fn indexed_children(node: &WzNode) -> Vec<&WzNode> {
    let mut out = Vec::new();
    let mut index = 0_i32;
    while let Some(child) = node.find(&index.to_string()) {
        out.push(child);
        index += 1;
    }
    out
}

/// 1부터 시작하는 레벨 목록(원본 `level` 노드 순회).
pub fn indexed_children_from_one(node: &WzNode) -> Vec<&WzNode> {
    let mut out = Vec::new();
    let mut index = 1_i32;
    while let Some(child) = node.find(&index.to_string()) {
        out.push(child);
        index += 1;
    }
    out
}

#[cfg(test)]
mod tests {
    use wcr_wz::WzNode;

    use super::{format_float, read_f64, read_i64, read_int, read_int_ex, value_text};

    #[test]
    fn ints_accept_any_integer_width() {
        assert_eq!(read_int(&WzNode::int("a", 5)), Some(5));
        let mut node = WzNode::directory("b");
        node.value = wcr_wz::WzValue::Long(9_000_000_000);
        assert_eq!(read_int(&node), None, "int 범위를 넘으면 None");
        assert_eq!(read_i64(&node), Some(9_000_000_000));
    }

    /// 회귀(교차 리뷰 M1): `NaN`·`±Inf`·범위 밖 실수는 기본값을 덮어쓰지 않는다.
    #[test]
    fn non_finite_floats_do_not_become_numbers() {
        let mut node = WzNode::directory("a");
        for value in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY, 1e20, -1e20] {
            node.value = wcr_wz::WzValue::Double(value);
            assert_eq!(read_int_ex(&node), None, "{value}");
        }
        node.value = wcr_wz::WzValue::Double(2.5);
        assert_eq!(read_int_ex(&node), Some(2), "짝수 반올림");
        node.value = wcr_wz::WzValue::Double(3.5);
        assert_eq!(read_int_ex(&node), Some(4));
        node.value = wcr_wz::WzValue::Double(f64::from(i32::MAX));
        assert_eq!(read_int_ex(&node), Some(i32::MAX));
        node.value = wcr_wz::WzValue::String(" -17 ".to_owned());
        assert_eq!(read_int_ex(&node), Some(-17));
    }

    #[test]
    fn floats_and_text_format_like_dotnet() {
        assert_eq!(format_float(2.0), "2");
        assert_eq!(format_float(1.5), "1.5");
        let mut node = WzNode::directory("f");
        node.value = wcr_wz::WzValue::Double(0.25);
        assert_eq!(read_f64(&node), Some(0.25));
        assert_eq!(value_text(&node).as_deref(), Some("0.25"));
    }

    /// `i64` 범위를 넘는 정수값은 포화(`9223372036854775807`)시키지 않는다(교차 리뷰 재현).
    #[test]
    fn huge_integral_floats_are_not_saturated() {
        assert_eq!(format_float(1e20), "100000000000000000000");
        assert_eq!(format_float(1e18), "1000000000000000000");
        assert_eq!(format_float(-1e20), "-100000000000000000000");
        assert_eq!(format_float(f64::INFINITY), "inf");
        // `i64::MAX as f64`는 `2^63`이다 — 그 값 자체가 정수 경로로 들어가면 1이 틀린다.
        let boundary = format_float(2.0_f64.powi(63));
        assert_ne!(boundary, "9223372036854775807", "포화했다: {boundary}");
        assert!(boundary.starts_with("922337203685477"), "{boundary}");
        // 아래쪽 경계(`i64::MIN`)는 정확히 표현되므로 정수로 찍는다.
        assert_eq!(format_float(-(2.0_f64.powi(63))), "-9223372036854775808");
    }
}
