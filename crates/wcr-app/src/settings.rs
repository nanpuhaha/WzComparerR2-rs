//! 설정·최근 문서·레이아웃 저장 (APP-02).
//!
//! # 왜 INI가 아니라 자체 텍스트인가
//!
//! 원본은 `ConfigManager`(INI + 리플렉션)로 설정을 저장한다. 우리에게 필요한 것은
//! **최근 문서 목록·창 크기·패널 비율·볼륨** 몇 개뿐이고, `serde`/INI 크레이트를 더하면
//! `wcr-app`의 의존성이 늘어난다(`verify-arch`가 허용 목록으로 막는다). 그래서
//! `key=value` 한 줄 형식으로 직접 쓴다(ADR 0008).
//!
//! # 안전하게 읽는 규칙
//!
//! * 파일이 없거나 읽을 수 없으면 **기본값**으로 시작한다(앱이 설정 때문에 죽지 않는다).
//! * 모르는 키·깨진 줄·범위를 벗어난 숫자는 **그 줄만** 버린다.
//! * 저장은 임시 파일에 쓴 뒤 이름을 바꾼다(중간에 죽어도 반쯤 쓰인 파일이 남지 않는다).
//! * 경로 값은 `%`·줄바꿈만 이스케이프한다(`=`는 값 쪽에 있어도 되므로 그대로 둔다).

use std::path::{Path, PathBuf};

/// 최근 문서 목록의 최대 개수(원본 `HistoryList`와 같은 정도).
pub const RECENT_LIMIT: usize = 10;

/// 설정 파일 이름.
pub const SETTINGS_FILE: &str = "settings.txt";

/// 설정 형식 버전(앞으로 형식이 바뀌면 올린다).
const SETTINGS_VERSION: &str = "1";

/// 패널 비율(0.0~1.0, 왼쪽/오른쪽/아래 분할).
///
/// 기본값은 [`crate::app::default_layout`]이 쓰는 값과 같다.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct LayoutFractions {
    /// 왼쪽(WZ 트리)이 차지하는 비율.
    pub left: f32,
    /// 오른쪽(프로퍼티)이 차지하는 비율.
    pub right: f32,
    /// 아래(비교)가 차지하는 비율.
    pub bottom: f32,
}

impl Default for LayoutFractions {
    fn default() -> Self {
        Self {
            left: 0.78,
            right: 0.72,
            bottom: 0.70,
        }
    }
}

impl LayoutFractions {
    /// 0.15~0.85로 자른 값(사용자가 패널을 끝까지 끌어도 다시 열 수 있게).
    #[must_use]
    pub fn sanitized(self) -> Self {
        let clamp = |value: f32| {
            if value.is_nan() {
                0.5
            } else {
                value.clamp(0.15, 0.85)
            }
        };
        Self {
            left: clamp(self.left),
            right: clamp(self.right),
            bottom: clamp(self.bottom),
        }
    }
}

/// 앱 설정.
#[derive(Debug, Clone, PartialEq)]
pub struct Settings {
    /// 최근 연 문서(최신이 앞). 없는 경로도 남는다(다음에 열 때 오류로 알린다).
    pub recent: Vec<PathBuf>,
    /// 사운드·PNG 내보내기 폴더(없으면 임시 폴더).
    pub export_dir: Option<PathBuf>,
    /// 패널 비율.
    pub layout: LayoutFractions,
    /// 마지막 창 크기(논리 픽셀).
    pub window_size: Option<[f32; 2]>,
    /// 사운드 볼륨(0.0~1.0).
    pub volume: f32,
    /// 비교 탭의 "바뀐 항목만" 상태.
    pub only_changes: bool,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            recent: Vec::new(),
            export_dir: None,
            layout: LayoutFractions::default(),
            window_size: None,
            volume: wcr_render::audio::DEFAULT_VOLUME,
            only_changes: true,
        }
    }
}

impl Settings {
    /// 운영체제의 설정 폴더.
    ///
    /// * `WCR_CONFIG_DIR` 환경 변수가 있으면 그 폴더(테스트·이식용).
    /// * Windows: `%APPDATA%\wcr`
    /// * macOS: `~/Library/Application Support/wcr`
    /// * 그 밖: `$XDG_CONFIG_HOME/wcr` 또는 `~/.config/wcr`
    #[must_use]
    pub fn config_dir() -> PathBuf {
        Self::config_dir_with(|key| std::env::var_os(key))
    }

    /// 환경 변수 조회를 주입할 수 있는 `config_dir`(테스트용).
    #[must_use]
    pub fn config_dir_with(lookup: impl Fn(&str) -> Option<std::ffi::OsString>) -> PathBuf {
        let non_empty = |key: &str| lookup(key).filter(|value| !value.is_empty());
        if let Some(dir) = non_empty("WCR_CONFIG_DIR") {
            return PathBuf::from(dir);
        }
        #[cfg(target_os = "windows")]
        if let Some(base) = non_empty("APPDATA") {
            return PathBuf::from(base).join("wcr");
        }
        #[cfg(target_os = "macos")]
        if let Some(home) = non_empty("HOME") {
            return PathBuf::from(home)
                .join("Library")
                .join("Application Support")
                .join("wcr");
        }
        #[cfg(all(not(target_os = "windows"), not(target_os = "macos")))]
        {
            if let Some(base) = non_empty("XDG_CONFIG_HOME") {
                return PathBuf::from(base).join("wcr");
            }
            if let Some(home) = non_empty("HOME") {
                return PathBuf::from(home).join(".config").join("wcr");
            }
        }
        std::env::temp_dir().join("wcr")
    }

    /// 기본 설정 파일 경로(`<설정 폴더>/settings.txt`).
    #[must_use]
    pub fn default_path() -> PathBuf {
        Self::config_dir().join(SETTINGS_FILE)
    }

    /// 파일을 읽는다. 없거나 읽을 수 없으면 기본값.
    #[must_use]
    pub fn load(path: &Path) -> Self {
        match std::fs::read_to_string(path) {
            Ok(text) => Self::from_text(&text),
            Err(_) => Self::default(),
        }
    }

    /// 설정을 파일에 쓴다(고유 임시 파일 → 이름 바꾸기).
    ///
    /// # Errors
    ///
    /// 폴더를 만들 수 없거나, 쓰기·이름 바꾸기가 실패하면 사람이 읽는 메시지.
    pub fn save(&self, path: &Path) -> Result<(), String> {
        use std::sync::atomic::{AtomicU64, Ordering};
        static TEMP_SEQ: AtomicU64 = AtomicU64::new(0);

        if let Some(parent) = path.parent()
            && !parent.as_os_str().is_empty()
        {
            std::fs::create_dir_all(parent)
                .map_err(|error| format!("설정 폴더를 만들지 못했다: {error}"))?;
        }
        let seq = TEMP_SEQ.fetch_add(1, Ordering::Relaxed);
        let file_name = path
            .file_name()
            .and_then(|name| name.to_str())
            .unwrap_or(SETTINGS_FILE);
        let temporary =
            path.with_file_name(format!(".{file_name}.{}.{seq}.tmp", std::process::id()));
        std::fs::write(&temporary, self.to_text()).map_err(|error| {
            let _ = std::fs::remove_file(&temporary);
            format!("설정을 쓰지 못했다: {error}")
        })?;
        if let Err(error) = std::fs::rename(&temporary, path) {
            let _ = std::fs::remove_file(&temporary);
            return Err(format!("설정을 저장하지 못했다: {error}"));
        }
        Ok(())
    }

    /// 텍스트 형식으로 직렬화한다.
    #[must_use]
    pub fn to_text(&self) -> String {
        let mut out = String::new();
        out.push_str("# WzComparerR2 Rust 설정. 직접 고쳐도 되지만, 앱이 다시 씁니다.\n");
        out.push_str(&format!("version={SETTINGS_VERSION}\n"));
        for (index, path) in self.recent.iter().enumerate() {
            out.push_str(&format!(
                "recent.{index}={}\n",
                escape(&path.to_string_lossy())
            ));
        }
        if let Some(dir) = &self.export_dir {
            out.push_str(&format!("export_dir={}\n", escape(&dir.to_string_lossy())));
        }
        out.push_str(&format!("layout_left={:.3}\n", self.layout.left));
        out.push_str(&format!("layout_right={:.3}\n", self.layout.right));
        out.push_str(&format!("layout_bottom={:.3}\n", self.layout.bottom));
        if let Some([width, height]) = self.window_size {
            out.push_str(&format!("window_width={width:.0}\n"));
            out.push_str(&format!("window_height={height:.0}\n"));
        }
        out.push_str(&format!("volume={:.3}\n", self.volume));
        out.push_str(&format!("only_changes={}\n", u8::from(self.only_changes)));
        out
    }

    /// 텍스트에서 설정을 읽는다(깨진 줄은 버린다).
    #[must_use]
    pub fn from_text(text: &str) -> Self {
        let mut settings = Self::default();
        let mut recents: Vec<(usize, PathBuf)> = Vec::new();
        let mut width: Option<f32> = None;
        let mut height: Option<f32> = None;

        for raw in text.lines() {
            let line = raw.trim_end_matches(['\r', '\n']);
            let trimmed = line.trim();
            if trimmed.is_empty() || trimmed.starts_with('#') {
                continue;
            }
            let Some((raw_key, raw_value)) = line.split_once('=') else {
                continue;
            };
            let key = raw_key.trim();
            let value = raw_value.trim();

            if let Some(index) = key
                .strip_prefix("recent.")
                .and_then(|number| number.parse::<usize>().ok())
            {
                recents.push((index, PathBuf::from(unescape(raw_value))));
            } else if key == "export_dir" {
                let decoded = unescape(raw_value);
                if !decoded.is_empty() {
                    settings.export_dir = Some(PathBuf::from(decoded));
                }
            } else if key == "layout_left" {
                if let Some(parsed) = parse_f32(value) {
                    settings.layout.left = parsed;
                }
            } else if key == "layout_right" {
                if let Some(parsed) = parse_f32(value) {
                    settings.layout.right = parsed;
                }
            } else if key == "layout_bottom" {
                if let Some(parsed) = parse_f32(value) {
                    settings.layout.bottom = parsed;
                }
            } else if key == "window_width" {
                width = parse_f32(value).filter(|value| *value > 0.0);
            } else if key == "window_height" {
                height = parse_f32(value).filter(|value| *value > 0.0);
            } else if key == "volume" {
                if let Some(parsed) = parse_f32(value) {
                    settings.volume = parsed.clamp(0.0, 1.0);
                }
            } else if key == "only_changes" {
                settings.only_changes = matches!(value, "1" | "true" | "yes");
            }
        }

        recents.sort_by_key(|(index, _)| *index);
        settings.recent = recents
            .into_iter()
            .map(|(_, path)| path)
            .filter(|path| !path.as_os_str().is_empty())
            .take(RECENT_LIMIT)
            .collect();
        settings.layout = settings.layout.sanitized();
        if let (Some(width), Some(height)) = (width, height) {
            settings.window_size = Some([width, height]);
        }
        settings
    }

    /// 최근 목록 맨 앞에 넣는다(중복 제거 + 개수 제한).
    pub fn push_recent(&mut self, path: &Path) {
        self.recent.retain(|existing| existing != path);
        self.recent.insert(0, path.to_path_buf());
        self.recent.truncate(RECENT_LIMIT);
    }

    /// 최근 목록을 비운다.
    pub fn clear_recent(&mut self) {
        self.recent.clear();
    }
}

fn parse_f32(value: &str) -> Option<f32> {
    value.parse::<f32>().ok().filter(|value| value.is_finite())
}

/// 한 줄 값을 안전하게 만든다(`%`, 줄바꿈, 앞뒤 공백·탭).
fn escape(value: &str) -> String {
    let mut out = String::with_capacity(value.len());
    let chars: Vec<char> = value.chars().collect();
    for (index, &character) in chars.iter().enumerate() {
        let edge = index == 0 || index + 1 == chars.len();
        match character {
            '%' => out.push_str("%25"),
            '\n' => out.push_str("%0A"),
            '\r' => out.push_str("%0D"),
            ' ' if edge => out.push_str("%20"),
            '\t' if edge => out.push_str("%09"),
            other => out.push(other),
        }
    }
    out
}

/// [`escape`]의 역변환(알 수 없는 `%XX`는 그대로 둔다).
fn unescape(value: &str) -> String {
    let mut out = String::with_capacity(value.len());
    let bytes = value.as_bytes();
    let mut index = 0;
    while index < bytes.len() {
        if bytes[index] == b'%'
            && let Some(hex) = bytes.get(index + 1..index + 3)
            && let Ok(text) = std::str::from_utf8(hex)
        {
            let decoded = match text {
                "25" => Some('%'),
                "0A" => Some('\n'),
                "0D" => Some('\r'),
                "20" => Some(' '),
                "09" => Some('\t'),
                _ => None,
            };
            if let Some(character) = decoded {
                out.push(character);
                index += 3;
                continue;
            }
        }
        // UTF-8 문자 단위로 진행한다(끊어진 바이트를 만들지 않는다).
        let rest = &value[index..];
        let character = rest.chars().next().unwrap_or('\u{FFFD}');
        out.push(character);
        index += character.len_utf8();
    }
    out
}

#[cfg(test)]
mod tests {
    use std::path::{Path, PathBuf};

    use super::{LayoutFractions, RECENT_LIMIT, Settings, escape, unescape};

    fn temp_dir(tag: &str) -> PathBuf {
        use std::sync::atomic::{AtomicU64, Ordering};
        // 시각만으로는 병렬 테스트가 같은 폴더를 받아 서로의 픽스처를 지울 수 있다(맥 해상도 ~1µs).
        static COUNTER: AtomicU64 = AtomicU64::new(0);
        let dir = std::env::temp_dir().join(format!(
            "wcr-settings-{tag}-{}-{}",
            std::process::id(),
            COUNTER.fetch_add(1, Ordering::Relaxed)
        ));
        std::fs::create_dir_all(&dir).expect("임시 폴더");
        dir
    }

    #[test]
    fn text_roundtrip_keeps_every_field() {
        let settings = Settings {
            recent: vec![
                PathBuf::from("/games/Map.wz"),
                PathBuf::from("/games/Data(폴더)"),
            ],
            export_dir: Some(PathBuf::from("/tmp/내보내기")),
            layout: LayoutFractions {
                left: 0.62,
                right: 0.55,
                bottom: 0.44,
            },
            window_size: Some([1280.0, 800.0]),
            volume: 0.35,
            only_changes: false,
        };

        let text = settings.to_text();
        let loaded = Settings::from_text(&text);
        assert_eq!(loaded.recent, settings.recent);
        assert_eq!(loaded.export_dir, settings.export_dir);
        assert_eq!(loaded.layout, settings.layout);
        assert_eq!(loaded.window_size, settings.window_size);
        assert!((loaded.volume - 0.35).abs() < 1e-3);
        assert!(!loaded.only_changes);
    }

    #[test]
    fn save_and_load_file() {
        let dir = temp_dir("save");
        let path = dir.join("nested").join("settings.txt");
        let mut settings = Settings::default();
        settings.push_recent(Path::new("/a/String.wz"));
        settings.window_size = Some([1024.0, 700.0]);
        settings.save(&path).expect("저장");

        let loaded = Settings::load(&path);
        assert_eq!(loaded.recent, vec![PathBuf::from("/a/String.wz")]);
        assert_eq!(loaded.window_size, Some([1024.0, 700.0]));

        std::fs::remove_dir_all(dir).ok();
    }

    #[test]
    fn missing_or_broken_file_falls_back_to_defaults() {
        let dir = temp_dir("broken");
        let path = dir.join("settings.txt");
        assert_eq!(Settings::load(&path), Settings::default());

        std::fs::write(
            &path,
            "version=1\n깨진 줄\nvolume=abc\nlayout_left=0.02\nunknown=1\n",
        )
        .expect("쓰기");
        let loaded = Settings::load(&path);
        assert_eq!(
            loaded.volume,
            Settings::default().volume,
            "깨진 숫자는 무시"
        );
        assert_eq!(loaded.layout.left, 0.15, "범위를 벗어난 비율은 자른다");
        assert!(loaded.recent.is_empty());

        std::fs::remove_dir_all(dir).ok();
    }

    #[test]
    fn recent_list_dedupes_and_truncates() {
        let mut settings = Settings::default();
        for index in 0..(RECENT_LIMIT + 3) {
            settings.push_recent(Path::new(&format!("/wz/{index}.wz")));
        }
        assert_eq!(settings.recent.len(), RECENT_LIMIT);
        assert_eq!(settings.recent[0], PathBuf::from("/wz/12.wz"));

        // 같은 파일을 다시 열면 맨 앞으로 온다(중복 없음).
        settings.push_recent(Path::new("/wz/5.wz"));
        assert_eq!(settings.recent[0], PathBuf::from("/wz/5.wz"));
        assert_eq!(
            settings
                .recent
                .iter()
                .filter(|path| path.ends_with("5.wz"))
                .count(),
            1
        );

        settings.clear_recent();
        assert!(settings.recent.is_empty());
    }

    #[test]
    fn paths_with_separators_and_newlines_survive() {
        for value in ["C:\\Games\\Map.wz", "/a=b/c d.wz", "줄\n바꿈.wz", "100%.wz"] {
            assert_eq!(unescape(&escape(value)), value);
        }
        let settings = Settings {
            recent: vec![PathBuf::from("이상한=이름\n.wz")],
            ..Settings::default()
        };
        assert_eq!(
            Settings::from_text(&settings.to_text()).recent,
            settings.recent
        );
    }

    #[test]
    fn layout_fractions_are_clamped_and_nan_safe() {
        let fractions = LayoutFractions {
            left: 0.0,
            right: 2.0,
            bottom: f32::NAN,
        }
        .sanitized();
        assert_eq!(fractions.left, 0.15);
        assert_eq!(fractions.right, 0.85);
        assert_eq!(fractions.bottom, 0.5);
    }

    #[test]
    fn config_dir_honours_environment_override() {
        // 환경 변수를 실제로 바꾸면 `unsafe`가 필요하다(린트가 금지). 조회 함수를 주입해 검사한다.
        let dir = Settings::config_dir_with(|key| {
            (key == "WCR_CONFIG_DIR").then(|| std::ffi::OsString::from("/tmp/wcr-config-test"))
        });
        assert_eq!(dir, PathBuf::from("/tmp/wcr-config-test"));

        // XDG_CONFIG_HOME이 없으면 HOME 아래 `.config/wcr`(비 Windows·비 macOS에서만).
        let dir = Settings::config_dir_with(|key| match key {
            "HOME" => Some(std::ffi::OsString::from("/home/tester")),
            _ => None,
        });
        #[cfg(all(not(target_os = "windows"), not(target_os = "macos")))]
        assert_eq!(dir, PathBuf::from("/home/tester/.config/wcr"));
        #[cfg(target_os = "macos")]
        assert_eq!(
            dir,
            PathBuf::from("/home/tester/Library/Application Support/wcr")
        );
        #[cfg(target_os = "windows")]
        assert_eq!(dir, std::env::temp_dir().join("wcr"));
    }

    #[test]
    fn config_dir_with_ignores_empty_env_vars() {
        let dir = Settings::config_dir_with(|key| match key {
            "XDG_CONFIG_HOME" | "APPDATA" => Some(std::ffi::OsString::from("")),
            "HOME" => Some(std::ffi::OsString::from("/home/fallback")),
            _ => None,
        });
        #[cfg(all(not(target_os = "windows"), not(target_os = "macos")))]
        assert_eq!(dir, PathBuf::from("/home/fallback/.config/wcr"));
        #[cfg(target_os = "macos")]
        assert_eq!(
            dir,
            PathBuf::from("/home/fallback/Library/Application Support/wcr")
        );
        #[cfg(target_os = "windows")]
        assert_eq!(dir, std::env::temp_dir().join("wcr"));
    }

    #[test]
    fn leading_and_trailing_spaces_in_paths_roundtrip() {
        let settings = Settings {
            export_dir: Some(PathBuf::from(" /leading and trailing/ ")),
            recent: vec![PathBuf::from("\t/tabbed/Map.wz ")],
            ..Settings::default()
        };
        let parsed = Settings::from_text(&settings.to_text());
        assert_eq!(parsed.export_dir, settings.export_dir);
        assert_eq!(parsed.recent, settings.recent);
    }
}
