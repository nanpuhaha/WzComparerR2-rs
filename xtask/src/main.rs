//! `cargo xtask` — 저장소 고정 검증 CLI.
//!
//! 셸 스크립트 대신 Rust로 두는 이유:
//!
//! * Windows/macOS/Linux에서 같은 명령이 돈다.
//! * 검증 규칙이 코드라서 리뷰·테스트가 된다.
//! * `cargo xtask gate` 하나로 "머지 가능" 판정을 재현할 수 있다.
//!
//! 명령:
//!
//! * `gate` — 아키텍처 검사 → fmt → clippy(-D warnings) → test → doc → golden
//!   (`--no-default-features` GPU 비의존 빌드도 함께 본다. ALSA가 없는 Linux에서는
//!   `audio-cpal`을 빼고 돈다.)
//! * `verify-arch` — 크레이트 경계 위반만 검사
//! * `verify-ui` — `egui_kittest` UI 테스트 대상 전부(`gate`의 `test`가 어차피 돌린다)
//! * `verify-golden` — 골든 체크섬 비교(`--update`로 갱신)

#![allow(clippy::print_stdout, clippy::print_stderr)]
#![cfg_attr(test, allow(clippy::unwrap_used, clippy::expect_used, clippy::panic))]

mod arch;
mod gate;
mod golden;

use std::process::ExitCode;

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();

    match args.first().map(String::as_str) {
        Some("gate") => gate::run(),
        Some("verify-arch") => arch::run(),
        Some("verify-ui") => gate::verify_ui(),
        Some("verify-golden") => golden::run(&args[1..]),
        Some("help" | "--help" | "-h") | None => {
            print_help();
            ExitCode::SUCCESS
        }
        Some(other) => {
            eprintln!("알 수 없는 명령: {other}\n");
            print_help();
            ExitCode::FAILURE
        }
    }
}

fn print_help() {
    println!(
        "wcr xtask

사용법:
  cargo xtask gate            # 머지 전 전체 검증(arch → fmt → clippy → test → doc → golden)
  cargo xtask verify-arch     # 크레이트 경계 위반 검사
  cargo xtask verify-ui       # egui_kittest UI 테스트
  cargo xtask verify-golden   # 골든 체크섬 비교 (--update 로 갱신)
  cargo xtask help            # 이 도움말"
    );
}
