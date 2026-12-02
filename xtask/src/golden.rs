//! 골든셋 비교 (`cargo xtask verify-golden`).
//!
//! # 골든이란
//!
//! `docs/feature-map.md` §9의 정합 등급:
//! L1 노드/문자열 완전 일치 → L2 이미지 해시 일치 → L3 픽셀 diff 허용치 → L4 주관 판정.
//!
//! 이 도구는 **L1/L2를 CI에서 차단**하는 최소 구현이다. 원본 C#으로 만든 산출물
//! (XML 덤프, 대표 툴팁 PNG, 맵 스크린샷, HTML 리포트)을 `golden/`에 두고,
//! Rust 결과물과 파일 단위로 비교한다.
//!
//! # 형식
//!
//! `golden/checksums.txt`:
//!
//! ```text
//! <16자리 hex FNV-1a-64>  <golden 기준 상대 경로>
//! ```
//!
//! 체크섬은 의존성 없이 계산하려고 FNV-1a 64비트를 쓴다. 암호학적 해시가 아니라
//! "파일이 조용히 바뀌었는지"만 본다(골든 갱신은 `--update` + 리뷰).
//!
//! # 현재 상태
//!
//! 스타터에는 골든 코퍼스가 아직 없다(`checksums.txt` 없음 → SKIP, 성공 처리).
//! 골든을 만들려면 `cargo xtask verify-golden --update`.

use std::path::{Path, PathBuf};
use std::process::ExitCode;

const CHECKSUM_FILE: &str = "golden/checksums.txt";

/// 명령 실행.
pub(crate) fn run(args: &[String]) -> ExitCode {
    let root = repo_root();
    let update = args.iter().any(|arg| arg == "--update");

    if update {
        return update_checksums(&root);
    }

    let Some(entries) = load_entries(&root) else {
        println!("SKIP verify-golden: {CHECKSUM_FILE} 없음(골든 코퍼스 미구성)");
        return ExitCode::SUCCESS;
    };

    if entries.is_empty() {
        println!("SKIP verify-golden: 골든 엔트리 0개");
        return ExitCode::SUCCESS;
    }

    let mut failures = Vec::new();
    for (expected, rel) in &entries {
        let path = root.join(rel);
        match std::fs::read(&path) {
            Ok(bytes) => {
                let actual = fnv1a64(&bytes);
                if actual != *expected {
                    failures.push(format!(
                        "{rel}: 체크섬 불일치 (기대 {expected:016x}, 실제 {actual:016x})"
                    ));
                }
            }
            Err(err) => failures.push(format!("{rel}: 읽을 수 없다 ({err})")),
        }
    }

    if failures.is_empty() {
        println!("PASS verify-golden: {}개 엔트리 일치", entries.len());
        ExitCode::SUCCESS
    } else {
        eprintln!("FAIL verify-golden: {}건", failures.len());
        for failure in &failures {
            eprintln!("  - {failure}");
        }
        eprintln!(
            "의도된 변경이면 `cargo xtask verify-golden --update` 후 diff를 리뷰에 첨부한다."
        );
        ExitCode::FAILURE
    }
}

/// `gate`에서 부른다. 골든이 없으면 통과(스타터 기본 상태).
pub(crate) fn verify_in_gate() -> ExitCode {
    run(&[])
}

fn load_entries(root: &Path) -> Option<Vec<(u64, String)>> {
    let text = std::fs::read_to_string(root.join(CHECKSUM_FILE)).ok()?;
    let mut entries = Vec::new();

    for line in text.lines() {
        let line = line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let mut parts = line.split_whitespace();
        let (Some(hash), Some(path)) = (parts.next(), parts.next()) else {
            continue;
        };
        if let Ok(value) = u64::from_str_radix(hash, 16) {
            entries.push((value, path.to_owned()));
        }
    }

    Some(entries)
}

fn update_checksums(root: &Path) -> ExitCode {
    let golden_dir = root.join("golden");
    let mut files = Vec::new();
    collect_files(&golden_dir, &golden_dir, &mut files);

    if files.is_empty() {
        println!("SKIP verify-golden --update: golden/ 아래에 파일이 없다");
        return ExitCode::SUCCESS;
    }

    files.sort();

    let mut out =
        String::from("# cargo xtask verify-golden --update 로 생성. 직접 고치지 않는다.\n");
    for rel in &files {
        match std::fs::read(root.join(rel)) {
            Ok(bytes) => out.push_str(&format!("{:016x}  {rel}\n", fnv1a64(&bytes))),
            Err(err) => {
                eprintln!("FAIL: {rel} 읽기 실패 ({err})");
                return ExitCode::FAILURE;
            }
        }
    }

    let path = root.join(CHECKSUM_FILE);
    if let Some(parent) = path.parent()
        && let Err(err) = std::fs::create_dir_all(parent)
    {
        eprintln!("FAIL: {} 생성 실패 ({err})", parent.display());
        return ExitCode::FAILURE;
    }

    match std::fs::write(&path, out) {
        Ok(()) => {
            println!("PASS verify-golden --update: {}개 엔트리 기록", files.len());
            ExitCode::SUCCESS
        }
        Err(err) => {
            eprintln!("FAIL: {} 쓰기 실패 ({err})", path.display());
            ExitCode::FAILURE
        }
    }
}

fn collect_files(base: &Path, dir: &Path, out: &mut Vec<String>) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            collect_files(base, &path, out);
        } else if path.file_name().is_some_and(|name| name != "checksums.txt")
            && let Ok(rel) = path.strip_prefix(base)
        {
            out.push(format!("golden/{}", rel.display()));
        }
    }
}

fn repo_root() -> PathBuf {
    let manifest_dir = env!("CARGO_MANIFEST_DIR");
    Path::new(manifest_dir)
        .parent()
        .map_or_else(|| PathBuf::from(manifest_dir), Path::to_path_buf)
}

/// FNV-1a 64비트 체크섰(의존성 없는 골든 비교용).
fn fnv1a64(bytes: &[u8]) -> u64 {
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    for byte in bytes {
        hash ^= u64::from(*byte);
        hash = hash.wrapping_mul(0x0000_0100_0000_01B3);
    }
    hash
}

#[cfg(test)]
mod tests {
    use super::fnv1a64;

    #[test]
    fn fnv_is_stable_and_sensitive() {
        assert_eq!(fnv1a64(b""), 0xcbf2_9ce4_8422_2325);
        assert_ne!(fnv1a64(b"a"), fnv1a64(b"b"));
        assert_eq!(fnv1a64(b"wz"), fnv1a64(b"wz"));
    }
}
