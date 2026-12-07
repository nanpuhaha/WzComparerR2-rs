//! 내보내기 파일 이름 규칙 — **한 곳**에 둔다.
//!
//! 같은 규칙이 `state.rs`(사운드·캔버스), `batch.rs`(툴팁 카드), `search.rs`(검색 결과),
//! `maprender.rs`(맵 PNG)에 흩어져 있으면 한 곳만 고쳐도 나머지가 옛 규칙으로 남는다.
//! (실제로 사운드 쪽만 공백 처리와 예약 이름 회피가 빠져 있었다.)
//!
//! * [`sanitize_file_stem`] — 사용자 데이터(노드 경로·카드 이름)에서 파일 이름을 만든다.
//! * [`unique_export_path`] — 같은 이름이 있으면 `-1`, `-2` …를 붙여 덮어쓰지 않는다.

use std::path::{Path, PathBuf};

/// 파일 이름에 쓸 수 없거나 쓰지 않는 문자(`\`는 Windows 경로 구분자다).
const UNSAFE: [char; 10] = ['/', '\\', ':', '*', '?', '"', '<', '>', '|', ' '];

/// 이름 길이 상한(바이트가 아니라 글자 수). 확장자·접미사가 붙을 자리를 남긴다.
const MAX_STEM_CHARS: usize = 80;

/// 임시 접미사 없이 `-N`을 붙여 볼 최대 횟수. 넘으면 시각(ns)을 붙인다.
const MAX_SEQUENCE: u32 = 9999;

/// 위험한 문자를 `_`로 바꾸고, 앞뒤 공백·점을 지우고, 길이를 자른다.
///
/// `fallback`은 결과가 비었을 때 쓸 이름이다(종류마다 다르다 — `sound`, `tooltip`).
/// 윈도 예약 장치 이름(`CON`, `NUL`, `COM1` …)은 확장자가 붙어도 만들 수 없으므로 `_`를 덧붙인다.
#[must_use]
pub(crate) fn sanitize_file_stem(name: &str, fallback: &str) -> String {
    // 공백만 있는 이름은 fallback으로 간다(공백은 아래에서 `_`가 되므로 먼저 다듬는다).
    let mut out: String = name
        .trim()
        .chars()
        .map(|ch| {
            if UNSAFE.contains(&ch) || ch.is_control() {
                '_'
            } else {
                ch
            }
        })
        .collect();
    out = out.trim().trim_matches('.').to_owned();

    if out.chars().count() > MAX_STEM_CHARS {
        out = out.chars().take(MAX_STEM_CHARS).collect();
        out = out.trim_end_matches([' ', '.']).to_owned();
    }

    if out.is_empty() {
        fallback.to_owned()
    } else if is_windows_device(&out) {
        escape_windows_device(out)
    } else {
        out
    }
}

/// 예약 이름 뒤에 `_`를 붙인다. 첫 `.` 앞 세그먼트만 장치 이름이라 거기에 붙인다
/// (`CON.img` → `CON_.img`, `CON` → `CON_`).
fn escape_windows_device(name: String) -> String {
    match name.split_once('.') {
        Some((head, rest)) => format!("{head}_.{rest}"),
        None => format!("{name}_"),
    }
}

/// 윈도에서 파일 이름으로 쓸 수 없는 **예약 장치 이름**인가(`CON`, `NUL`, `COM1` …).
///
/// Windows는 첫 번째 `.` 앞의 세그먼트만 본다 — `CON.img.png`나 `NUL.wav`도 장치로 취급돼
/// 파일을 만들지 못한다. WZ 노드 이름에는 `.img`가 흔하므로 통째로 비교하면 놓친다.
fn is_windows_device(name: &str) -> bool {
    let segment = name.split('.').next().unwrap_or(name);
    let upper = segment.to_ascii_uppercase();
    if matches!(upper.as_str(), "CON" | "PRN" | "AUX" | "NUL") {
        return true;
    }
    let bytes = upper.as_bytes();
    bytes.len() == 4
        && (bytes[..3] == *b"COM" || bytes[..3] == *b"LPT")
        && bytes[3].is_ascii_digit()
        && bytes[3] != b'0'
}

/// `dir`에 `name`을 쓰되, 이미 있으면 `이름-1.확장자`, `이름-2.확장자` …로 비켜 간다.
///
/// 조용히 덮어쓰면 사용자가 방금 내보낸 파일을 같은 초에 두 번 눌러 잃는다
/// (`stage2_regressions`의 회귀). 확장자는 마지막 `.` 뒤를 그대로 쓴다.
#[must_use]
pub(crate) fn unique_export_path(dir: &Path, name: &str) -> PathBuf {
    let first = dir.join(name);
    if !first.exists() {
        return first;
    }

    let (stem, extension) = split_extension(name);
    for sequence in 1..=MAX_SEQUENCE {
        let candidate = dir.join(match extension {
            Some(extension) => format!("{stem}-{sequence}.{extension}"),
            None => format!("{stem}-{sequence}"),
        });
        if !candidate.exists() {
            return candidate;
        }
    }

    let stamp = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|value| value.as_nanos())
        .unwrap_or(0);
    dir.join(match extension {
        Some(extension) => format!("{stem}-{stamp}.{extension}"),
        None => format!("{stem}-{stamp}"),
    })
}

/// `이름.확장자`를 `(이름, Some(확장자))`로 나눈다(점이 없으면 확장자 없음).
fn split_extension(name: &str) -> (&str, Option<&str>) {
    match name.rsplit_once('.') {
        Some((stem, extension)) if !stem.is_empty() && !extension.is_empty() => {
            (stem, Some(extension))
        }
        _ => (name, None),
    }
}

#[cfg(test)]
mod tests {
    use super::{sanitize_file_stem, split_extension, unique_export_path};

    #[test]
    fn replaces_path_separators_and_spaces() {
        assert_eq!(sanitize_file_stem("a/b\\c:d*e?f", "tooltip"), "a_b_c_d_e_f");
        assert_eq!(sanitize_file_stem("Mob.img/sfx", "sound"), "Mob.img_sfx");
        assert_eq!(sanitize_file_stem("사운드 1", "sound"), "사운드_1");
        assert_eq!(sanitize_file_stem("빨간 모자", "tooltip"), "빨간_모자");
        assert_eq!(sanitize_file_stem("///", "sound"), "___");
    }

    #[test]
    fn falls_back_when_nothing_is_left() {
        assert_eq!(sanitize_file_stem("  ", "tooltip"), "tooltip");
        assert_eq!(sanitize_file_stem("...", "tooltip"), "tooltip");
        assert_eq!(sanitize_file_stem("", "sound"), "sound");
    }

    #[test]
    fn escapes_windows_device_names() {
        for name in ["CON", "nul", "Com1", "lpt9", "PRN", "AUX"] {
            let out = sanitize_file_stem(name, "tooltip");
            assert_ne!(out, name, "{name}이 그대로 남았다");
        }
        assert_eq!(sanitize_file_stem("CONSOLE", "tooltip"), "CONSOLE");
    }

    #[test]
    fn escapes_windows_device_names_before_the_extension() {
        // Windows는 첫 `.` 앞 세그먼트만 본다 — `CON.img`도 콘솔 장치다.
        assert_eq!(sanitize_file_stem("CON.img", "sound"), "CON_.img");
        assert_eq!(sanitize_file_stem("nul.wav", "sound"), "nul_.wav");
        assert_eq!(sanitize_file_stem("COM1.tar.gz", "sound"), "COM1_.tar.gz");
        // 장치 이름이 아닌 세그먼트는 그대로 둔다.
        assert_eq!(sanitize_file_stem("normal.img", "sound"), "normal.img");
        assert_eq!(sanitize_file_stem("CONSOLE.img", "sound"), "CONSOLE.img");
        assert_eq!(sanitize_file_stem("COM0.img", "sound"), "COM0.img");
    }

    #[test]
    fn caps_the_length() {
        let long = "가".repeat(120);
        let out = sanitize_file_stem(&long, "tooltip");
        assert_eq!(out.chars().count(), 80);
    }

    #[test]
    fn splits_extension() {
        assert_eq!(split_extension("a.png"), ("a", Some("png")));
        assert_eq!(split_extension("map.full.png"), ("map.full", Some("png")));
        assert_eq!(split_extension("noext"), ("noext", None));
        assert_eq!(split_extension(".hidden"), (".hidden", None));
    }

    #[test]
    fn avoids_overwriting_an_existing_file() {
        let dir = std::env::temp_dir().join(format!(
            "wcr-export-path-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|value| value.as_nanos())
                .unwrap_or(0)
        ));
        std::fs::create_dir_all(&dir).expect("임시 폴더");

        let first = unique_export_path(&dir, "card.png");
        assert_eq!(
            first.file_name().and_then(|name| name.to_str()),
            Some("card.png")
        );
        std::fs::write(&first, b"1").expect("쓰기");

        let second = unique_export_path(&dir, "card.png");
        assert_eq!(
            second.file_name().and_then(|name| name.to_str()),
            Some("card-1.png")
        );
        std::fs::write(&second, b"2").expect("쓰기");

        let third = unique_export_path(&dir, "card.png");
        assert_eq!(
            third.file_name().and_then(|name| name.to_str()),
            Some("card-2.png")
        );

        std::fs::remove_dir_all(&dir).ok();
    }
}
