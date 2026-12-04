//! 크레이트 경계 검사 (`cargo xtask verify-arch`).
//!
//! # 왜 코드로 강제하는가
//!
//! "wcr-wz는 렌더러를 모른다"는 규칙을 문서에만 적으면 3개월 뒤엔 지켜지지 않는다.
//! 그래서 (a) 매니페스트의 의존성과 (b) 소스의 `use` 경로를 **둘 다** 스캔해
//! 위반을 사람이 아니라 CI가 잡게 한다. (`encode lessons in structure`)
//!
//! 규칙을 바꾸려면 이 파일의 [`RULES`]를 고쳐야 하고, 그 변경은 리뷰에서 보인다.

use std::path::{Path, PathBuf};
use std::process::ExitCode;

/// 크레이트 하나에 대한 허용 규칙.
struct Rule {
    /// 크레이트 이름(디렉터리 이름과 같다).
    krate: &'static str,
    /// `crates/` 아래가 아니라 저장소 루트에 있는가(`xtask`).
    at_root: bool,
    /// 매니페스트에서 허용하는 의존성 이름.
    allowed_deps: &'static [&'static str],
    /// 소스에서 등장하면 안 되는 식별자(모듈 경로 접두).
    forbidden_source: &'static [&'static str],
}

const RULES: &[Rule] = &[
    Rule {
        // 순수 파서: 외부 의존성 0.
        krate: "wcr-wz",
        at_root: false,
        allowed_deps: &[],
        forbidden_source: &[
            "egui",
            "eframe",
            "wgpu",
            "wcr_core",
            "wcr_render",
            "wcr_app",
        ],
    },
    Rule {
        // 도메인 계층: 파서만 안다.
        krate: "wcr-core",
        at_root: false,
        allowed_deps: &["wcr-wz"],
        forbidden_source: &[
            "egui",
            "eframe",
            "egui_dock",
            "wgpu",
            "wcr_render",
            "wcr_app",
        ],
    },
    Rule {
        // 렌더 계층: 파서·도메인 + GPU + 오디오(MAP-11).
        // `cpal`(장치 출력)·`symphonia`(MP3 디코드)는 unsafe FFI 없이 오디오를 다루기 위한
        // 크레이트다(ADR 0011). `cpal`은 선택 기능(`audio-cpal`)으로만 쓰인다.
        krate: "wcr-render",
        at_root: false,
        allowed_deps: &[
            "wcr-wz",
            "wcr-core",
            "wgpu",
            "pollster",
            "cpal",
            "symphonia",
            "ab_glyph",
        ],
        forbidden_source: &["eframe", "egui_dock", "wcr_app"],
    },
    Rule {
        // 앱: 창·이벤트·설정·UI를 아는 유일한 계층.
        krate: "wcr-app",
        at_root: false,
        allowed_deps: &[
            "wcr-wz",
            "wcr-core",
            "wcr-render",
            "egui",
            "eframe",
            "egui_dock",
            "egui_kittest",
            "kittest",
        ],
        forbidden_source: &[],
    },
    Rule {
        // 검증 CLI: 검증 대상 라이브러리를 쓰지 않는다(서로를 가려 주지 않게).
        krate: "xtask",
        at_root: true,
        allowed_deps: &[],
        forbidden_source: &[
            "wcr_wz",
            "wcr_core",
            "wcr_render",
            "wcr_app",
            "egui",
            "eframe",
            "wgpu",
        ],
    },
];

/// 저장소에 절대 커밋하면 안 되는 파일(게임 자산·원본 C# 소스).
fn forbidden_tracked_path(path: &str) -> bool {
    let lower = path.to_ascii_lowercase();
    lower.ends_with(".wz")
        || lower.ends_with(".ms")
        || lower.starts_with("upstream/")
        || lower.contains("/upstream/")
}

/// 검사 실행.
pub(crate) fn run() -> ExitCode {
    let root = repo_root();
    let mut violations = Vec::new();

    for rule in RULES {
        let manifest = manifest_path(&root, rule);
        match std::fs::read_to_string(&manifest) {
            Ok(text) => {
                let deps = parse_dependencies(&text);
                for dep in &deps {
                    if !rule.allowed_deps.contains(&dep.as_str()) {
                        violations.push(format!(
                            "{}: 허용되지 않은 의존성 `{dep}` ({})",
                            rule.krate,
                            manifest.display()
                        ));
                    }
                }
            }
            Err(err) => violations.push(format!(
                "{}: 매니페스트를 읽을 수 없다: {err}",
                manifest.display()
            )),
        }

        for src in source_dirs(&root, rule) {
            for (path, text) in rust_sources(&src) {
                for forbidden in rule.forbidden_source {
                    for (line_no, line) in text.lines().enumerate() {
                        if references_crate(line, forbidden) {
                            violations.push(format!(
                                "{}: `{}` 참조 — {}:{}",
                                rule.krate,
                                forbidden,
                                path.display(),
                                line_no + 1
                            ));
                        }
                    }
                }
            }
        }
    }

    violations.extend(check_tracked_assets(&root));

    if violations.is_empty() {
        println!(
            "PASS verify-arch: 크레이트 경계·자산 규칙 위반 없음 ({}개 규칙)",
            RULES.len()
        );
        ExitCode::SUCCESS
    } else {
        eprintln!("FAIL verify-arch: 경계 위반 {}건", violations.len());
        for violation in &violations {
            eprintln!("  - {violation}");
        }
        eprintln!("\n규칙을 바꾸려면 xtask/src/arch.rs 의 RULES 를 고치고 리뷰를 받는다.");
        ExitCode::FAILURE
    }
}

/// `line`이 `name` 크레이트를 실제로 참조하는가.
///
/// 문자열("egui"가 설명문에 나오는 경우)과 코드(`egui::`, `use egui`)를 구분한다.
fn references_crate(line: &str, name: &str) -> bool {
    let trimmed = line.trim_start();

    // 주석은 규칙 설명에 크레이트 이름이 나오므로 건너뛴다.
    if trimmed.starts_with("//") {
        return false;
    }

    let patterns = [
        format!("{name}::"),
        format!("use {name};"),
        format!("use {name} as"),
        format!("extern crate {name}"),
    ];

    patterns
        .iter()
        .any(|pattern| line.contains(pattern.as_str()))
}

/// `[dependencies]`, `[dev-dependencies]`, `[build-dependencies]`, `[target.*.dependencies]`에서
/// 의존성 이름을 뽑는다. `name = ...` 및 `[dependencies.name]` 두 형태를 모두 처리한다.
fn parse_dependencies(manifest: &str) -> Vec<String> {
    let mut deps = Vec::new();
    let mut in_deps_section = false;

    for raw in manifest.lines() {
        let line = raw.trim();

        if line.starts_with('[') {
            let section = line.trim_start_matches('[').trim_end_matches(']');
            if let Some(rest) = section.strip_prefix("dependencies.") {
                // [dependencies.wcr-wz] 형태
                deps.push(rest.trim().to_owned());
                in_deps_section = false;
                continue;
            }
            in_deps_section = section == "dependencies"
                || section == "dev-dependencies"
                || section == "build-dependencies"
                || section.ends_with(".dependencies");
            continue;
        }

        if in_deps_section && let Some((name, _value)) = line.split_once('=') {
            // `foo.workspace = true` 처럼 키에 속성이 붙은 형태는 크레이트 이름만 취한다.
            let key = name.trim();
            let name = key.split_once('.').map_or(key, |(head, _rest)| head);
            if !name.is_empty() && !name.starts_with('#') {
                deps.push(name.to_owned());
            }
        }
    }

    deps
}

/// 게임 자산(WZ/MS)·원본 C# 소스가 git에 추적되고 있지 않은지 확인한다.
///
/// `AGENTS.md` §2.5는 문서 규칙이므로, 실수로 커밋되는 순간을 기계가 잡도록 여기에 둔다.
/// git을 쓸 수 없는 환경(소스 tarball 등)에서는 경고만 남기고 넘어간다.
fn check_tracked_assets(root: &Path) -> Vec<String> {
    let gitignore = std::fs::read_to_string(root.join(".gitignore")).unwrap_or_default();
    let mut violations = Vec::new();
    if !gitignore.lines().any(|line| line.trim() == "/upstream/") {
        violations.push(
            ".gitignore: `/upstream/` 규칙이 없다(로컬 전용 C# 원본이 커밋될 수 있다)".to_owned(),
        );
    }

    let output = std::process::Command::new("git")
        .arg("-C")
        .arg(root)
        .args(["ls-files", "-z"])
        .output();

    match output {
        Ok(output) if output.status.success() => {
            for path in output.stdout.split(|byte| *byte == 0) {
                if path.is_empty() {
                    continue;
                }
                let path = String::from_utf8_lossy(path);
                if forbidden_tracked_path(&path) {
                    violations.push(format!(
                        "추적 중인 금지 파일: `{path}` (게임 자산·원본 C#은 커밋하지 않는다)"
                    ));
                }
            }
        }
        _ => eprintln!("WARN verify-arch: git을 실행할 수 없어 추적 파일 검사를 건너뛴다"),
    }

    violations
}

/// 저장소 루트(`xtask`의 부모).
fn repo_root() -> PathBuf {
    let manifest_dir = env!("CARGO_MANIFEST_DIR");
    Path::new(manifest_dir)
        .parent()
        .map_or_else(|| PathBuf::from(manifest_dir), Path::to_path_buf)
}

fn crate_dir(root: &Path, rule: &Rule) -> PathBuf {
    if rule.at_root {
        root.join(rule.krate)
    } else {
        root.join("crates").join(rule.krate)
    }
}

fn manifest_path(root: &Path, rule: &Rule) -> PathBuf {
    crate_dir(root, rule).join("Cargo.toml")
}

/// `src/`, `tests/`, `examples/`까지 경계 검사 대상이다(테스트도 경계를 넘을 수 있다).
fn source_dirs(root: &Path, rule: &Rule) -> Vec<PathBuf> {
    let base = crate_dir(root, rule);
    ["src", "tests", "examples"]
        .iter()
        .map(|name| base.join(name))
        .filter(|path| path.is_dir())
        .collect()
}

/// 디렉터리 아래 `*.rs` 파일을 모두 모은다.
fn rust_sources(dir: &Path) -> Vec<(PathBuf, String)> {
    let mut out = Vec::new();
    collect(dir, &mut out);
    out
}

fn collect(dir: &Path, out: &mut Vec<(PathBuf, String)>) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            collect(&path, out);
        } else if path.extension().is_some_and(|ext| ext == "rs")
            && let Ok(text) = std::fs::read_to_string(&path)
        {
            out.push((path, text));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{parse_dependencies, references_crate};

    #[test]
    fn flags_game_assets_and_upstream_paths() {
        assert!(super::forbidden_tracked_path("Map.wz"));
        assert!(super::forbidden_tracked_path("sub/Mob.ms"));
        assert!(super::forbidden_tracked_path("upstream/Wz_File.cs"));
        assert!(!super::forbidden_tracked_path(
            "golden/wz/pkg1_synthetic.bin"
        ));
        assert!(!super::forbidden_tracked_path("crates/wcr-wz/src/lib.rs"));
    }

    #[test]
    fn parses_plain_sections() {
        let manifest = r#"
            [dependencies]
            wcr-wz.workspace = true
            egui = "0.37"

            [dev-dependencies]
            egui_kittest.workspace = true
        "#;
        let deps = parse_dependencies(manifest);
        assert_eq!(deps, vec!["wcr-wz", "egui", "egui_kittest"]);
    }

    #[test]
    fn parses_table_form_and_ignores_other_sections() {
        let manifest = r#"
            [package]
            name = "x"

            [dependencies.wcr-core]
            path = "../wcr-core"

            [features]
            default = ["gpu"]
        "#;
        let deps = parse_dependencies(manifest);
        assert_eq!(deps, vec!["wcr-core"]);
    }

    #[test]
    fn detects_code_references_only() {
        // 리터럴을 그대로 쓰면 이 테스트 파일 자체가 경계 검사에 걸리므로 조립한다.
        let krate = "egui";
        assert!(references_crate(&format!("use {krate}::Context;"), krate));
        assert!(references_crate(
            &format!("let ctx: {krate}::Context = ui.ctx();"),
            krate
        ));
        assert!(!references_crate(
            &format!("// {krate}를 쓰지 않는다"),
            krate
        ));
        assert!(!references_crate(
            &format!("let text = \"{krate}\";"),
            krate
        ));
    }
}
