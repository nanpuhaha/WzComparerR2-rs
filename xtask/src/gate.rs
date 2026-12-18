//! `cargo xtask gate` — 머지 전 고정 검증.
//!
//! 순서를 고정한 이유: 싼 검사부터 돌려 실패를 빨리 보여 주고, 마지막에 무거운 테스트를 둔다.
//! 모든 단계가 통과해야만 `gate`가 성공한다. "완료 전에 gate를 통과한다"는 규칙의 실행기다.
//!
//! # 사각지대를 만들지 않는 규칙
//!
//! * `AGENTS.md` §4.3의 `--no-default-features` 불변식은 여기서 **항상** 확인한다
//!   (`clippy`·`test`를 GPU 없이 한 번 더).
//! * `cargo doc --workspace --no-deps`를 `-D warnings`로 돌려 깨진 문서 링크를 막는다.
//! * 오디오 출력(`cpal`)은 Linux에서 ALSA 개발 패키지를 요구한다. 없으면 워크스페이스
//!   명령에서 `--no-default-features`로 끄고 GPU만 되살려, 헤드리스 Linux에서도 같은
//!   gate를 돌 수 있게 한다(`WCR_AUDIO=0|1`로 강제 가능).

use std::process::{Command, ExitCode};

use crate::{arch, golden};

/// 검증 실행.
pub(crate) fn run() -> ExitCode {
    println!("== wcr gate ==");

    let audio = audio_supported();
    if !audio {
        println!(
            "  참고: ALSA(`pkg-config --exists alsa`)를 찾지 못해 `audio-cpal` 없이 검증한다.\n  \
             실제 장치 출력 경로는 CI(Ubuntu·macOS·Windows)에서 검증된다(`WCR_AUDIO=1`로 강제)."
        );
    }

    let workspace_flags = headless_flags(audio);

    let steps: Vec<(&str, Vec<String>)> = vec![
        ("fmt", args(&["fmt", "--all", "--check"])),
        (
            "clippy",
            joined(
                &["clippy", "--workspace", "--all-targets"],
                workspace_flags,
                &["--", "-D", "warnings"],
            ),
        ),
        (
            "clippy-render-headless",
            args(&[
                "clippy",
                "-p",
                "wcr-render",
                "--no-default-features",
                "--all-targets",
                "--",
                "-D",
                "warnings",
            ]),
        ),
        (
            "test",
            joined(&["test", "--workspace"], workspace_flags, &[]),
        ),
        (
            "test-render-headless",
            args(&["test", "-p", "wcr-render", "--no-default-features"]),
        ),
        (
            "doc",
            // `-j 1`: 같은 크레이트의 lib·bin 문서가 같은 출력 폴더(`target/doc/<크레이트>`)를
            // 동시에 지우고 다시 쓴다. 빠른 기계에서 rustdoc 두 개가 겹치면
            // "failed to remove directory target/doc/…"로 간헐 실패했다(레포에 `fix/flaky-doc-temp-file`
            // 브랜치가 있을 만큼 반복된 문제). 문서는 병렬 이득이 작아 직렬로 돌린다.
            joined(
                &["doc", "--workspace", "--no-deps", "-j", "1"],
                workspace_flags,
                &[],
            ),
        ),
    ];

    if arch::run() != ExitCode::SUCCESS {
        return fail("verify-arch");
    }

    for (name, step_args) in &steps {
        // rustdoc은 같은 출력 폴더(`target/doc/<크레이트>`)를 지우고 다시 쓰는데, 그 삭제가
        // 간헐적으로 실패한다(`failed to remove directory …`). 문서 산출물은 다시 만들 수 있으니
        // `doc` 단계만 한 번 재시도한다(다른 단계는 재시도하지 않는다 — 진짜 실패를 가리지 않게).
        let attempts = if *name == "doc" { 2 } else { 1 };
        let mut passed = false;
        for attempt in 1..=attempts {
            if cargo(step_args) {
                passed = true;
                break;
            }
            if attempt < attempts {
                eprintln!(
                    "  재시도 {attempt}/{attempts} — rustdoc 출력 폴더 삭제 실패는 일시적이다"
                );
            }
        }
        if !passed {
            return fail(name);
        }
    }

    if golden::verify_in_gate() != ExitCode::SUCCESS {
        return fail("verify-golden");
    }

    println!("\n== gate PASS ==");
    ExitCode::SUCCESS
}

/// UI 통합 테스트만 실행한다(`cargo xtask verify-ui`).
///
/// `gate`의 `cargo test --workspace`가 어차피 전부 돌리지만, 위젯을 고칠 때 빠르게
/// 화면 경로만 확인하려고 남긴다. 새 UI 테스트 파일을 만들면 [`UI_TESTS`]에 넣는다
/// (빠뜨리면 이 명령이 그 파일만 조용히 건너뛴다).
///
/// 오디오 판정은 [`run`]과 **같은** 규칙을 쓴다: 헤드리스 Linux에는 ALSA가 없어 기본
/// 기능(`audio-cpal`)으로 빌드하면 `alsa-sys`가 실패한다. UI 경로는 장치 출력을 쓰지 않으므로
/// 같은 플래그로 오디오만 빼고 GPU는 유지한다.
pub(crate) fn verify_ui() -> ExitCode {
    let audio = audio_supported();
    if !audio {
        println!("  참고: ALSA를 찾지 못해 `audio-cpal` 없이 UI 테스트를 돈다(gate와 같은 규칙).");
    }
    let flags = headless_flags(audio);

    for test in UI_TESTS {
        let ok = cargo(&joined(
            &["test", "-p", "wcr-app", "--test", test],
            flags,
            &["--", "--nocapture"],
        ));
        if !ok {
            return fail(&format!("verify-ui ({test})"));
        }
    }
    ExitCode::SUCCESS
}

/// 오디오를 끌 때 워크스페이스 명령에 붙일 플래그.
///
/// 각 패키지의 기본 기능을 끄고(`audio-cpal` 제거) GPU만 되살린다. macOS·Windows는 시스템
/// 프레임워크를 쓰므로 빈 목록이다.
fn headless_flags(audio: bool) -> &'static [&'static str] {
    if audio {
        &[]
    } else {
        &["--no-default-features", "--features", "wcr-render/gpu"]
    }
}

/// 화면(접근성 트리·클릭)을 실제로 검증하는 통합 테스트 대상.
const UI_TESTS: &[&str] = &[
    "ui_smoke",
    "charsim_ui",
    "charsim_slice2",
    "charsim_slice3",
    "charsim_slice4",
    "charsim_slice5",
    "maprender_slice1",
    "maprender_slice2",
    "maprender_slice3",
    "maprender_slice4",
    "stage2_regressions",
    "compare_export",
    "animation_slice",
];

/// 오디오 장치 출력(cpal)을 이 환경에서 빌드할 수 있는가.
///
/// Linux는 ALSA 개발 패키지가 필요하다(`pkg-config --exists alsa`로 본다). macOS·Windows는
/// 시스템 프레임워크를 쓰므로 항상 가능하다. `WCR_AUDIO=0`/`1`로 판정을 덮어쓸 수 있다.
fn audio_supported() -> bool {
    match std::env::var("WCR_AUDIO").as_deref() {
        Ok("0") => return false,
        Ok("1") => return true,
        _ => {}
    }

    if !cfg!(target_os = "linux") {
        return true;
    }

    Command::new("pkg-config")
        .args(["--exists", "alsa"])
        .status()
        .is_ok_and(|status| status.success())
}

fn fail(step: &str) -> ExitCode {
    eprintln!("== gate FAIL: {step} ==");
    ExitCode::FAILURE
}

fn args(items: &[&str]) -> Vec<String> {
    items.iter().map(|item| (*item).to_owned()).collect()
}

fn joined(head: &[&str], middle: &[&str], tail: &[&str]) -> Vec<String> {
    let mut out = args(head);
    out.extend(middle.iter().map(|item| (*item).to_owned()));
    out.extend(tail.iter().map(|item| (*item).to_owned()));
    out
}

fn cargo(step_args: &[String]) -> bool {
    let cargo_bin = std::env::var("CARGO").unwrap_or_else(|_| "cargo".to_owned());
    println!("\n$ cargo {}", step_args.join(" "));

    match Command::new(cargo_bin)
        .args(step_args)
        // 문서 경고(깨진 인트라독 링크, 코드블록 오류)를 실패로 만든다.
        .env("RUSTDOCFLAGS", "-D warnings")
        .status()
    {
        Ok(status) if status.success() => {
            println!("  PASS");
            true
        }
        Ok(status) => {
            eprintln!("  FAIL (exit {status})");
            false
        }
        Err(err) => {
            eprintln!("  FAIL (실행 불가: {err})");
            false
        }
    }
}
