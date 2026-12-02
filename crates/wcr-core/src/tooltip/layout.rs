//! 텍스트 측정·줄바꿈.
//!
//! # 왜 측정을 트레이트로 두는가
//!
//! 원본은 GDI+로 글자 폭을 재고, 그 값으로 줄바꿈·정렬을 결정한다. 폭 측정이 1px만 달라져도
//! 줄바꿈이 바뀌어 툴팁 전체 레이아웃이 틀어진다. 그래서 측정기를 주입 가능하게 만들고,
//! 골든 테스트에서는 **고정 폭 측정기**로 결정적으로 검증한다.
//!
//! 실제 백엔드는 `wcr-render`의 `swash`/`fontdb` 기반 측정기가 된다(CHR-10).
//! 폰트 파일은 저장소에 번들해 측정치를 고정한다.

/// 글자 폭을 재는 최소 인터페이스.
pub trait TextMeasure {
    /// 문자열의 폭(px).
    fn width(&self, text: &str, size: f32) -> f32;
}

/// 모든 글자를 `per_char` px로 세는 테스트용 측정기.
#[derive(Debug, Clone, Copy)]
pub struct FixedWidthMeasure {
    per_char: f32,
}

impl FixedWidthMeasure {
    /// 글자당 폭을 지정해 만든다.
    #[must_use]
    pub const fn new(per_char: f32) -> Self {
        Self { per_char }
    }
}

impl TextMeasure for FixedWidthMeasure {
    fn width(&self, text: &str, _size: f32) -> f32 {
        text.chars().count() as f32 * self.per_char
    }
}

/// 공백 기준으로 줄바꿈한다.
///
/// * 낱말 하나가 `max_width`보다 길면 그 낱말만으로 한 줄을 만든다(글자 단위로 쪼개지 않는다 —
///   원본도 낱말을 자르지 않고 넘치게 둔다).
/// * 빈 줄은 빈 문자열로 유지한다.
#[must_use]
pub fn wrap_text(text: &str, measure: &impl TextMeasure, size: f32, max_width: f32) -> Vec<String> {
    let mut lines = Vec::new();

    for raw_line in text.split('\n') {
        if raw_line.is_empty() {
            lines.push(String::new());
            continue;
        }

        let mut current = String::new();
        for word in raw_line.split_whitespace() {
            if current.is_empty() {
                current = word.to_owned();
                continue;
            }

            let candidate = format!("{current} {word}");
            if measure.width(&candidate, size) <= max_width {
                current = candidate;
            } else {
                lines.push(std::mem::take(&mut current));
                current = word.to_owned();
            }
        }

        lines.push(current);
    }

    lines
}

#[cfg(test)]
mod tests {
    use super::{FixedWidthMeasure, TextMeasure, wrap_text};

    // 글자당 10px: max_width 100 => 한 줄에 10글자.
    fn measure() -> FixedWidthMeasure {
        FixedWidthMeasure::new(10.0)
    }

    #[test]
    fn fixed_measure_counts_chars() {
        assert_eq!(measure().width("abcde", 12.0), 50.0);
        assert_eq!(measure().width("", 12.0), 0.0);
    }

    #[test]
    fn wraps_on_word_boundaries() {
        // 글자당 10px, max_width 100 => 한 줄에 10글자.
        let lines = wrap_text("one two three four", &measure(), 12.0, 100.0);
        assert_eq!(lines, vec!["one two", "three four"]);

        // 95px이면 "three four"(10자=100px)가 넘치므로 세 줄이 된다.
        let lines = wrap_text("one two three four", &measure(), 12.0, 95.0);
        assert_eq!(lines, vec!["one two", "three", "four"]);
    }

    #[test]
    fn keeps_long_word_intact() {
        let lines = wrap_text("aaaaaaaaaaaaaaaaaaaa bb", &measure(), 12.0, 50.0);
        assert_eq!(lines, vec!["aaaaaaaaaaaaaaaaaaaa", "bb"]);
    }

    #[test]
    fn preserves_explicit_newlines() {
        let lines = wrap_text("first\n\nsecond", &measure(), 12.0, 200.0);
        assert_eq!(lines, vec!["first", "", "second"]);
    }
}
