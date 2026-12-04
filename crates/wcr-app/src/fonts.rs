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

use std::path::PathBuf;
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
/// [`install_korean`]과 같은 후보 순서를 쓴다. 폰트가 없으면 `None`.
#[must_use]
pub fn read_korean_font() -> Option<(PathBuf, Vec<u8>)> {
    for candidate in default_candidates() {
        if let Ok(bytes) = std::fs::read(&candidate.path) {
            return Some((candidate.path, bytes));
        }
    }
    None
}

/// 실제로 존재하는 첫 후보를 폴백 폰트로 설치한다.
///
/// 설치했으면 그 경로를, 시스템에 한글 폰트가 없으면 `None`을 돌려준다(앱은 계속 동작한다).
pub fn install_korean(ctx: &egui::Context) -> Option<PathBuf> {
    for candidate in default_candidates() {
        let Ok(bytes) = std::fs::read(&candidate.path) else {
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
    use super::candidates;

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
}
