//! `cargo xtask gate` — 머지 전 고정 검증.
//!
//! 순서를 고정한 이유: 싼 검사부터 돌려 실패를 빨리 보여 주고, 마지막에 무거운 테스트를 둔다.
//! 모든 단계가 통과해야만 `gate`가 성공한다. "완료 전에 gate를 통과한다"는 규칙의 실행기다.

use std::process::{Command, ExitCode};

use crate::{arch, golden};

/// 검증 실행.
pub(crate) fn run() -> ExitCode {
    println!("== wcr gate ==");

    let steps: &[(&str, &[&str])] = &[
        ("fmt", &["fmt", "--all", "--check"]),
        (
            "clippy",
            &[
                "clippy",
                "--workspace",
                "--all-targets",
                "--",
                "-D",
                "warnings",
            ],
        ),
        ("test", &["test", "--workspace"]),
    ];

    if arch::run() != ExitCode::SUCCESS {
        return fail("verify-arch");
    }

    for (name, args) in steps {
        if !cargo(args) {
            return fail(name);
        }
    }

    if golden::verify_in_gate() != ExitCode::SUCCESS {
        return fail("verify-golden");
    }

    println!("== gate PASS ==");
    ExitCode::SUCCESS
}

/// UI 테스트만 실행한다(`cargo xtask verify-ui`).
pub(crate) fn verify_ui() -> ExitCode {
    let ok = cargo(&[
        "test",
        "-p",
        "wcr-app",
        "--test",
        "ui_smoke",
        "--",
        "--nocapture",
    ]);
    if ok {
        ExitCode::SUCCESS
    } else {
        fail("verify-ui")
    }
}

fn fail(step: &str) -> ExitCode {
    eprintln!("== gate FAIL: {step} ==");
    ExitCode::FAILURE
}

fn cargo(args: &[&str]) -> bool {
    let cargo_bin = std::env::var("CARGO").unwrap_or_else(|_| "cargo".to_owned());
    println!("\n$ cargo {}", args.join(" "));

    match Command::new(cargo_bin).args(args).status() {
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
