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
//! # 조용히 통과하지 않는 조건
//!
//! * 경로 구분자는 항상 `/`다. Windows에서 `--update`해도 Linux/macOS CI가 같은 파일을 본다.
//! * 깨진 줄·16진수가 아닌 체크섬·저장소 밖을 가리키는 경로는 무시하지 않고 실패다.
//! * `golden/` 아래에 있는데 체크섬에 없는 파일(새 골든을 `--update` 없이 커밋한 경우)도 실패다.
//! * 골든 파일이 있는데 `checksums.txt`가 없거나 엔트리가 0개면 실패다(삭제로 검사를 끌 수 없다).
//! * 골든 코퍼스 자체가 없는 스타터 상태(디렉터리가 비었거나 없음)만 `SKIP`으로 통과한다.

use std::path::{Path, PathBuf};
use std::process::ExitCode;

const CHECKSUM_FILE: &str = "golden/checksums.txt";
const GOLDEN_DIR: &str = "golden";

/// 명령 실행.
pub(crate) fn run(args: &[String]) -> ExitCode {
    let root = repo_root();
    let update = args.iter().any(|arg| arg == "--update");

    if update {
        return update_checksums(&root);
    }

    verify(&root)
}

/// `gate`에서 부른다.
pub(crate) fn verify_in_gate() -> ExitCode {
    run(&[])
}

fn verify(root: &Path) -> ExitCode {
    let golden_files = collect_files(&root.join(GOLDEN_DIR));

    let text = match std::fs::read_to_string(root.join(CHECKSUM_FILE)) {
        Ok(text) => text,
        Err(err) => {
            if golden_files.is_empty() {
                println!("SKIP verify-golden: {CHECKSUM_FILE} 없음(골든 코퍼스 미구성)");
                return ExitCode::SUCCESS;
            }
            eprintln!(
                "FAIL verify-golden: 골든 파일 {}개가 있는데 {CHECKSUM_FILE}를 읽을 수 없다 ({err})",
                golden_files.len()
            );
            eprintln!("`cargo xtask verify-golden --update`로 다시 만들고 diff를 리뷰한다.");
            return ExitCode::FAILURE;
        }
    };

    let entries = match parse_entries(&text) {
        Ok(entries) => entries,
        Err(errors) => {
            eprintln!(
                "FAIL verify-golden: {CHECKSUM_FILE} 형식 오류 {}건",
                errors.len()
            );
            for error in &errors {
                eprintln!("  - {error}");
            }
            eprintln!("형식: `<16자리 hex>  golden/<경로>` (경로 구분자는 `/`).");
            return ExitCode::FAILURE;
        }
    };

    if entries.is_empty() {
        if golden_files.is_empty() {
            println!("SKIP verify-golden: 골든 엔트리 0개(코퍼스 미구성)");
            return ExitCode::SUCCESS;
        }
        eprintln!(
            "FAIL verify-golden: 골든 파일 {}개가 있는데 {CHECKSUM_FILE} 엔트리가 0개다",
            golden_files.len()
        );
        eprintln!("`cargo xtask verify-golden --update`로 체크섬을 기록한다.");
        return ExitCode::FAILURE;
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

    // `--update` 없이 새 골든을 커밋하면 검사 대상에서 조용히 빠지므로 여기서 잡는다.
    let registered: std::collections::BTreeSet<&str> =
        entries.iter().map(|(_hash, rel)| rel.as_str()).collect();
    for rel in &golden_files {
        if !registered.contains(rel.as_str()) {
            failures.push(format!("{rel}: 체크섬에 없는 골든 파일"));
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

/// `checksums.txt` 본문을 `(체크섬, 경로)` 목록으로 읽는다.
///
/// 무시하는 줄은 빈 줄과 `#` 주석뿐이다. 그 밖의 어긋난 줄은 전부 모아 돌려준다.
fn parse_entries(text: &str) -> Result<Vec<(u64, String)>, Vec<String>> {
    let mut entries = Vec::new();
    let mut errors = Vec::new();

    for (index, raw) in text.lines().enumerate() {
        let line = raw.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }

        let line_no = index + 1;
        let mut parts = line.split_whitespace();
        let (Some(hash), Some(path), None) = (parts.next(), parts.next(), parts.next()) else {
            errors.push(format!(
                "{line_no}행: `<체크섬>  <경로>` 두 필드가 아니다: {line}"
            ));
            continue;
        };

        if hash.len() != 16 || !hash.bytes().all(|byte| byte.is_ascii_hexdigit()) {
            errors.push(format!("{line_no}행: 체크섬이 16자리 hex가 아니다: {hash}"));
            continue;
        }
        let Ok(value) = u64::from_str_radix(hash, 16) else {
            errors.push(format!("{line_no}행: 체크섬을 읽을 수 없다: {hash}"));
            continue;
        };

        if path.contains('\\') {
            errors.push(format!(
                "{line_no}행: 경로 구분자가 `\\`다(항상 `/`로 기록한다): {path}"
            ));
            continue;
        }
        if !path.starts_with("golden/") || path.contains("..") {
            errors.push(format!(
                "{line_no}행: 경로는 `golden/` 아래여야 한다: {path}"
            ));
            continue;
        }

        entries.push((value, path.to_owned()));
    }

    if errors.is_empty() {
        Ok(entries)
    } else {
        Err(errors)
    }
}

fn update_checksums(root: &Path) -> ExitCode {
    let files = collect_files(&root.join(GOLDEN_DIR));

    if files.is_empty() {
        println!("SKIP verify-golden --update: {GOLDEN_DIR}/ 아래에 파일이 없다");
        return ExitCode::SUCCESS;
    }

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

/// `golden/` 아래 파일을 `golden/<상대 경로>` 형태(`/` 구분자)로 모아 정렬한다.
///
/// `checksums.txt` 자신은 대상이 아니다(자기 체크섬을 넣으면 갱신할 때마다 어긋난다).
fn collect_files(golden_dir: &Path) -> Vec<String> {
    let mut out = Vec::new();
    collect(golden_dir, golden_dir, &mut out);
    out.sort();
    out
}

fn collect(base: &Path, dir: &Path, out: &mut Vec<String>) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            collect(base, &path, out);
        } else if path.file_name().is_some_and(|name| name != "checksums.txt")
            && let Ok(rel) = path.strip_prefix(base)
        {
            out.push(format!("{GOLDEN_DIR}/{}", join_components(rel)));
        }
    }
}

/// 경로를 항상 `/`로 잇는다(Windows `Path::display`의 `\`를 쓰지 않는다).
fn join_components(path: &Path) -> String {
    path.components()
        .map(|component| component.as_os_str().to_string_lossy().into_owned())
        .collect::<Vec<_>>()
        .join("/")
}

fn repo_root() -> PathBuf {
    let manifest_dir = env!("CARGO_MANIFEST_DIR");
    Path::new(manifest_dir)
        .parent()
        .map_or_else(|| PathBuf::from(manifest_dir), Path::to_path_buf)
}

/// FNV-1a 64비트 체크섬(의존성 없는 골든 비교용).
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
    use super::{fnv1a64, join_components, parse_entries};
    use std::path::Path;

    #[test]
    fn fnv_is_stable_and_sensitive() {
        assert_eq!(fnv1a64(b""), 0xcbf2_9ce4_8422_2325);
        assert_ne!(fnv1a64(b"a"), fnv1a64(b"b"));
        assert_eq!(fnv1a64(b"wz"), fnv1a64(b"wz"));
    }

    #[test]
    fn accepts_well_formed_entries() {
        let text = "# 주석\n\n0123456789abcdef  golden/wz/base.bin\n";
        let entries = parse_entries(text).expect("형식 오류가 없어야 한다");
        assert_eq!(entries.len(), 1);
        assert_eq!(entries[0].0, 0x0123_4567_89ab_cdef);
        assert_eq!(entries[0].1, "golden/wz/base.bin");
    }

    #[test]
    fn rejects_broken_lines_instead_of_skipping_them() {
        // 16자리 hex가 아닌 체크섬·필드 수 부족·역슬래시·저장소 밖 경로는 모두 실패다.
        for bad in [
            "not-a-hash  golden/wz/base.bin",
            "0123456789abcdef",
            "0123456789abcdef  golden\\wz\\base.bin",
            "0123456789abcdef  crates/wcr-wz/src/lib.rs",
            "0123456789abcdef  golden/../Cargo.toml",
        ] {
            let errors = parse_entries(bad).expect_err("깨진 줄은 통과하면 안 된다");
            assert_eq!(errors.len(), 1, "{bad}");
        }
    }

    #[test]
    fn joins_paths_with_forward_slashes() {
        let joined = join_components(Path::new("wz").join("nested").join("x.bin").as_path());
        assert_eq!(joined, "wz/nested/x.bin");
    }
}
