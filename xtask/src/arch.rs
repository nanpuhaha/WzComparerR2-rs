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
    /// 매니페스트에서 허용하는 의존성 이름.
    allowed_deps: &'static [&'static str],
    /// 소스에서 등장하면 안 되는 식별자(모듈 경로 접두).
    forbidden_source: &'static [&'static str],
}

const RULES: &[Rule] = &[
    Rule {
        // 순수 파서: 외부 의존성 0.
        krate: "wcr-wz",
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
        // 렌더 계층: 파서·도메인 + GPU.
        krate: "wcr-render",
        allowed_deps: &["wcr-wz", "wcr-core", "wgpu", "pollster"],
        forbidden_source: &["eframe", "egui_dock", "wcr_app"],
    },
    Rule {
        // 앱: 창·이벤트·설정·UI를 아는 유일한 계층.
        krate: "wcr-app",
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
];

/// 검사 실행.
pub(crate) fn run() -> ExitCode {
    let root = repo_root();
    let mut violations = Vec::new();

    for rule in RULES {
        let manifest = manifest_path(&root, rule.krate);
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

        let src = source_dir(&root, rule.krate);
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

    if violations.is_empty() {
        println!(
            "PASS verify-arch: 크레이트 경계 위반 없음 ({}개 규칙)",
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

/// 저장소 루트(`xtask`의 부모).
fn repo_root() -> PathBuf {
    let manifest_dir = env!("CARGO_MANIFEST_DIR");
    Path::new(manifest_dir)
        .parent()
        .map_or_else(|| PathBuf::from(manifest_dir), Path::to_path_buf)
}

fn manifest_path(root: &Path, krate: &str) -> PathBuf {
    root.join("crates").join(krate).join("Cargo.toml")
}

fn source_dir(root: &Path, krate: &str) -> PathBuf {
    root.join("crates").join(krate).join("src")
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
        assert!(references_crate("use egui::Context;", "egui"));
        assert!(references_crate(
            "let ctx: egui::Context = ui.ctx();",
            "egui"
        ));
        assert!(!references_crate("// egui를 쓰지 않는다", "egui"));
        assert!(!references_crate("let text = \"egui\";", "egui"));
    }
}
