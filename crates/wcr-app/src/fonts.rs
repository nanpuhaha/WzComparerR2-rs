//! 한글 폰트 폴백.
//!
//! `egui` 기본 폰트(Ubuntu-Light/Hack/이모지)에는 **한글 글리프가 없다.** WZ 노드 이름과 문자열은
//! 한글이 흔하므로, 시작할 때 시스템에 있는 한글 폰트 하나를 찾아 기본 패밀리의 **폴백**으로 붙인다.
//!
//! # 왜 번들하지 않는가
//!
//! `AGENTS.md` §2.5·`verify-arch`가 저장소에 게임 자산과 큰 바이너리를 두지 않게 한다.
//! 한글 폰트 파일은 수 MB이고 라이선스도 제각각이라 저장소에 넣지 않는다. 대신 OS별 표준 위치를
//! 순서대로 찾고, 없으면 **조용히 기본 폰트로 돌아간다**(앱은 뜨고, 한글만 네모로 보인다).
//!
//! 환경 변수 `WCR_KOREAN_FONT`가 있으면 그 파일을 가장 먼저 쓴다(테스트·사용자 지정 폰트).
//! `.ttc`(폰트 컬렉션)는 `FontData::index`로 얼굴을 고른다 — epaint 0.37은 `skrifa`로 읽으므로
//! TrueType·CFF·컬렉션을 모두 지원한다.

use std::path::{Path, PathBuf};
use std::sync::Arc;

/// 폰트 정의에 넣는 이름.
const FONT_NAME: &str = "korean-fallback";

/// 폰트 파일 하나와 컬렉션 안 얼굴 색인.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FontCandidate {
    /// 파일 경로.
    pub path: PathBuf,
    /// `.ttc` 안의 얼굴 색인(단일 폰트는 0).
    pub index: u32,
}

/// 찾아볼 시스템 폰트 목록(우선순위 순).
///
/// `override_path`는 `WCR_KOREAN_FONT` 값이다. 있으면 맨 앞에 둔다.
#[must_use]
pub fn candidates(override_path: Option<&str>) -> Vec<FontCandidate> {
    let mut candidates = Vec::new();
    if let Some(path) = override_path.filter(|path| !path.trim().is_empty()) {
        candidates.push(FontCandidate {
            path: PathBuf::from(path),
            index: 0,
        });
    }

    #[cfg(target_os = "windows")]
    {
        for name in ["malgun.ttf", "gulim.ttc", "batang.ttc", "NanumGothic.ttf"] {
            candidates.push(FontCandidate {
                path: PathBuf::from(r"C:\Windows\Fonts").join(name),
                index: 0,
            });
        }
    }
    #[cfg(target_os = "macos")]
    {
        candidates.push(FontCandidate {
            path: PathBuf::from("/System/Library/Fonts/AppleSDGothicNeo.ttc"),
            index: 0,
        });
        for path in [
            "/System/Library/Fonts/Supplemental/AppleGothic.ttf",
            "/Library/Fonts/AppleGothic.ttf",
            "/System/Library/Fonts/Supplemental/NanumGothic.ttf",
        ] {
            candidates.push(FontCandidate {
                path: PathBuf::from(path),
                index: 0,
            });
        }
    }
    #[cfg(not(any(target_os = "windows", target_os = "macos")))]
    {
        for path in [
            "/usr/share/fonts/truetype/nanum/NanumGothic.ttf",
            "/usr/share/fonts/truetype/nanum/NanumGothicBold.ttf",
            "/usr/share/fonts/opentype/nanum/NanumGothic.otf",
            "/usr/share/fonts/truetype/noto/NotoSansKR-Regular.ttf",
            "/usr/share/fonts/opentype/noto/NotoSansCJK-Regular.ttc",
            "/usr/share/fonts/truetype/baekmuk/gulim.ttf",
            "/usr/share/fonts/truetype/unfonts-core/UnDotum.ttf",
        ] {
            candidates.push(FontCandidate {
                path: PathBuf::from(path),
                index: 0,
            });
        }
    }

    candidates
}

/// 환경 변수까지 포함한 후보 목록.
#[must_use]
pub fn default_candidates() -> Vec<FontCandidate> {
    let override_path = std::env::var("WCR_KOREAN_FONT").ok();
    candidates(override_path.as_deref())
}

/// 실제로 존재하는 첫 한글 폰트 파일을 읽는다(툴팁 래스터라이즈용).
///
/// 폰트 파일 최대 읽기 크기(64MiB — 과도한 메모리 할당 방지).
const MAX_FONT_BYTES: u64 = 64 * 1024 * 1024;

/// 상한 [`MAX_FONT_BYTES`] 안에서 폰트 파일을 읽는다.
fn read_font_bounded(path: &Path) -> Result<Option<Vec<u8>>, String> {
    use std::io::Read as _;

    let file = match std::fs::File::open(path) {
        Ok(file) => file,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(error) => return Err(format!("{}: {error}", path.display())),
    };
    let meta = file
        .metadata()
        .map_err(|error| format!("{}: {error}", path.display()))?;
    if !meta.is_file() {
        return Ok(None);
    }
    if meta.len() > MAX_FONT_BYTES {
        return Err(format!(
            "{}: 폰트 파일이 너무 크다({}바이트 > {MAX_FONT_BYTES})",
            path.display(),
            meta.len()
        ));
    }
    let mut bytes = Vec::with_capacity(usize::try_from(meta.len()).unwrap_or(0));
    file.take(MAX_FONT_BYTES + 1)
        .read_to_end(&mut bytes)
        .map_err(|error| format!("{}: {error}", path.display()))?;
    if bytes.len() as u64 > MAX_FONT_BYTES {
        return Err(format!(
            "{}: 폰트 파일이 너무 크다(>{MAX_FONT_BYTES}바이트)",
            path.display()
        ));
    }
    Ok(Some(bytes))
}

/// 실제로 존재하는 첫 한글 폰트 파일을 읽는다(툴팁 래스터라이즈용).
///
/// [`install_korean`]과 같은 후보 순서(`WCR_KOREAN_FONT` 우선)를 쓴다.
/// 반환값은 `(파일 경로, 바이트, .ttc 글꼴 인덱스)`이고, 폰트가 없으면 `None`.
#[must_use]
pub fn read_korean_font() -> Option<(PathBuf, Vec<u8>, u32)> {
    let env_override = std::env::var("WCR_KOREAN_FONT").ok();
    for candidate in candidates(env_override.as_deref()) {
        if let Ok(Some(bytes)) = read_font_bounded(&candidate.path) {
            return Some((candidate.path, bytes, candidate.index));
        }
    }
    None
}

/// 후보 폰트를 순서대로 읽어 파싱에 처음 성공한 결과를 돌려준다(`.ttc`/손상 파일 폴백).
///
/// # Errors
///
/// 후보 파일이 하나도 없으면 `None`, 파일이 있었지만 읽기·크기 상한·파싱이 모두 실패하면 `Some(마지막 오류)`.
pub fn load_first_korean_font<T>(
    mut parse: impl FnMut(&Path, Vec<u8>, u32) -> Result<T, String>,
) -> Result<(PathBuf, T), Option<String>> {
    let env_override = std::env::var("WCR_KOREAN_FONT").ok();
    let list = candidates(env_override.as_deref());
    load_first_from_candidates(&list, |path, bytes, index| parse(path, bytes, index))
}

fn load_first_from_candidates<T>(
    list: &[FontCandidate],
    mut parse: impl FnMut(&Path, Vec<u8>, u32) -> Result<T, String>,
) -> Result<(PathBuf, T), Option<String>> {
    let mut last_error: Option<String> = None;
    for candidate in list {
        match read_font_bounded(&candidate.path) {
            Ok(Some(bytes)) => match parse(&candidate.path, bytes, candidate.index) {
                Ok(parsed) => return Ok((candidate.path.clone(), parsed)),
                Err(error) => {
                    last_error = Some(format!("{}: {error}", candidate.path.display()));
                }
            },
            Ok(None) => {}
            Err(error) => last_error = Some(error),
        }
    }
    Err(last_error)
}

/// 실제로 존재하는 첫 후보를 폴백 폰트로 설치한다.
///
/// 설치했으면 그 경로를, 시스템에 한글 폰트가 없으면 `None`을 돌려준다(앱은 계속 동작한다).
pub fn install_korean(ctx: &egui::Context) -> Option<PathBuf> {
    let env_override = std::env::var("WCR_KOREAN_FONT").ok();
    for candidate in candidates(env_override.as_deref()) {
        let Ok(Some(bytes)) = read_font_bounded(&candidate.path) else {
            continue;
        };
        let mut fonts = egui::FontDefinitions::default();
        let mut data = egui::FontData::from_owned(bytes);
        data.index = candidate.index;
        fonts.font_data.insert(FONT_NAME.to_owned(), Arc::new(data));
        for family in [egui::FontFamily::Proportional, egui::FontFamily::Monospace] {
            fonts
                .families
                .entry(family)
                .or_default()
                .push(FONT_NAME.to_owned());
        }
        ctx.set_fonts(fonts);
        return Some(candidate.path);
    }
    None
}

#[cfg(test)]
mod tests {
    use super::{FontCandidate, candidates, load_first_from_candidates};

    #[test]
    fn override_path_comes_first() {
        let found = candidates(Some("/tmp/custom-korean.ttf"));
        assert_eq!(
            found
                .first()
                .map(|candidate| candidate.path.to_string_lossy().into_owned()),
            Some("/tmp/custom-korean.ttf".to_owned())
        );
        assert!(found.len() > 1, "시스템 후보가 뒤따른다");
    }

    #[test]
    fn blank_override_is_ignored() {
        let with_blank = candidates(Some("   "));
        let without = candidates(None);
        assert_eq!(with_blank, without);
    }

    #[test]
    fn install_does_not_panic_without_fonts() {
        // 테스트 환경에는 한글 폰트가 없을 수 있다. 어느 쪽이든 앱이 죽지 않아야 한다.
        let ctx = egui::Context::default();
        let _ = super::install_korean(&ctx);
    }

    #[test]
    fn failed_candidate_falls_through_to_next_candidate() {
        let dir = std::env::temp_dir().join(format!("wcr-font-fallback-{}", std::process::id()));
        let _ = std::fs::create_dir_all(&dir);
        let first = dir.join("first.ttc");
        let second = dir.join("second.ttf");
        std::fs::write(&first, [1, 2, 3]).expect("임시 파일 1");
        std::fs::write(&second, [4, 5, 6]).expect("임시 파일 2");

        let list = vec![
            FontCandidate {
                path: first.clone(),
                index: 2,
            },
            FontCandidate {
                path: second.clone(),
                index: 0,
            },
        ];
        let mut seen = Vec::new();
        let res = load_first_from_candidates(&list, |path, _bytes, index| {
            seen.push((path.to_path_buf(), index));
            if path == first {
                Err("ttc rejected".to_owned())
            } else {
                Ok("ok")
            }
        });

        assert_eq!(res.expect("두 번째 후보로 폴백"), (second.clone(), "ok"));
        assert_eq!(seen, vec![(first, 2), (second, 0)]);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
