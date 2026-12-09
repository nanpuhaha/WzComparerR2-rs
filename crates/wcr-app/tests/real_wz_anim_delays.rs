//! 캔버스 애니메이션 `delay` 분포 스캐너(로컬 전용 연구 도구).
//!
//! 원본 클라이언트가 프레임 지연을 어떻게 다루는지(이슈 #36, ANI-01)를 영상 녹화·정적 분석으로
//! 검증하려면 **검증할 애니메이션**부터 골라야 한다. 이 도구는 WZ 전체를 훑어
//! `delay`가 30·10이 아니거나 프레임마다 다르거나 0·음수·누락인 애니메이션을 찾아 낸다.
//!
//! ```text
//! WCR_REAL_WZ_DIR=/path/to/Effect  cargo test -p wcr-app --test real_wz_anim_delays -- --ignored --nocapture
//! WCR_REAL_WZ_DIR=/path/to/Mob     WCR_ANIM_REPORT_DIR=./anim-report  cargo test ... (같은 명령)
//! ```
//!
//! * `WCR_REAL_WZ_DIR` — 열 WZ 파일/폴더/MS(여러 번 돌려도 된다: `Effect`, `Mob`, `Skill`, `Map` …).
//! * `WCR_ANIM_REPORT_DIR` — CSV를 쓸 폴더(기본: 시스템 임시 폴더의 `wcr-anim-delays`).
//! * `WCR_ANIM_MAX_IMAGES` — 훑을 이미지 수 상한(기본 무제한).
//!
//! 읽기 전용이다. 게임 자산은 저장소에 없다.
//!
//! 애니메이션 노드의 정의: 자식 `0`,`1`,…이 **연속**으로 2개 이상 있고 그 자식이 캔버스(또는 UOL,
//! 또는 `canvas` 자식을 가진 디렉터리 — `media_export`와 같은 두 모양)인 노드.
//! (`stand/0`,`stand/1` … 모양. 캔버스 하나뿐인 정지 그림은 제외한다.)

#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::print_stdout
)]

use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::path::PathBuf;

use wcr_app::Document;
use wcr_wz::{WzNode, WzValue};

/// 애니메이션 하나의 지연 기록.
#[derive(Debug, Clone, PartialEq)]
struct Anim {
    frames: usize,
    /// 프레임별 `delay`(없으면 `None`).
    delays: Vec<Option<i64>>,
    /// `delay`가 정수가 아닌 값(실수·문자열)인 프레임이 있다.
    odd_type: bool,
    /// `a0`/`a1`(알파 보간)을 가진 프레임 수.
    alpha_frames: usize,
    /// UOL 프레임 수(지연을 가리키는 쪽에서 읽어야 한다).
    uol_frames: usize,
}

/// 지연 분포의 분류. 하나의 애니메이션이 여러 분류에 걸릴 수 있어 이름 목록으로 돌려준다.
fn classes(anim: &Anim) -> Vec<&'static str> {
    let mut out = Vec::new();
    let known: Vec<i64> = anim.delays.iter().flatten().copied().collect();
    let missing = anim.delays.iter().filter(|d| d.is_none()).count();
    if missing > 0 {
        out.push("missing");
    }
    if known.iter().any(|d| *d <= 0) {
        out.push("zero_or_negative");
    }
    if known.iter().any(|d| (1..30).contains(d)) {
        out.push("below_30");
    }
    if anim.odd_type {
        out.push("odd_type");
    }
    if anim.alpha_frames > 0 {
        out.push("alpha_timeline");
    }
    if anim.uol_frames > 0 {
        out.push("uol_frame");
    }
    if missing == 0 {
        match (known.iter().min(), known.iter().max()) {
            (Some(min), Some(max)) if min == max => out.push(match *min {
                30 => "uniform_30",
                10 => "uniform_10",
                100 => "uniform_100",
                _ => "uniform_other",
            }),
            (Some(_), Some(_)) => out.push("non_uniform"),
            _ => {}
        }
    }
    out
}

fn int_of(node: &WzNode) -> (Option<i64>, bool) {
    match &node.value {
        WzValue::Int(v) => (Some(i64::from(*v)), false),
        WzValue::Short(v) => (Some(i64::from(*v)), false),
        WzValue::UInt(v) => (Some(i64::from(*v)), false),
        WzValue::Long(v) => (Some(*v), false),
        _ => (None, true),
    }
}

/// 노드가 애니메이션이면(연속 `0..n`, n ≥ 2, 캔버스/UOL) 기록을 만든다.
fn analyze(node: &WzNode) -> Option<Anim> {
    let mut anim = Anim {
        frames: 0,
        delays: Vec::new(),
        odd_type: false,
        alpha_frames: 0,
        uol_frames: 0,
    };
    while let Some(frame) = node.find(&anim.frames.to_string()) {
        match &frame.value {
            WzValue::Canvas(_) => {}
            WzValue::Uol(_) => anim.uol_frames += 1,
            // 합성 픽스처 모양: 프레임 노드가 디렉터리이고 `canvas` 자식이 그림을 가진다.
            _ if matches!(
                frame.find("canvas").map(|c| &c.value),
                Some(WzValue::Canvas(_))
            ) => {}
            _ => break,
        }
        match frame.find("delay") {
            Some(delay) => {
                let (value, odd) = int_of(delay);
                anim.odd_type |= odd;
                anim.delays.push(value);
            }
            None => anim.delays.push(None),
        }
        if frame.find("a0").is_some() || frame.find("a1").is_some() {
            anim.alpha_frames += 1;
        }
        anim.frames += 1;
    }
    (anim.frames >= 2).then_some(anim)
}

/// 이미지 안을 전위 순회해 애니메이션을 모은다. 애니메이션 안쪽은 다시 훑지 않는다.
fn scan_image(root: &WzNode, image_path: &str, out: &mut Vec<(String, Anim)>) {
    let mut stack = vec![(root, String::new())];
    while let Some((node, rel)) = stack.pop() {
        if let Some(anim) = analyze(node) {
            let path = if rel.is_empty() {
                image_path.to_owned()
            } else {
                format!("{image_path}/{rel}")
            };
            out.push((path, anim));
            continue;
        }
        for child in node.children.iter().rev() {
            let next = if rel.is_empty() {
                child.name.clone()
            } else {
                format!("{rel}/{}", child.name)
            };
            stack.push((child, next));
        }
    }
}

/// 문서의 모든 이미지를 열어 애니메이션을 모은다. `(애니메이션, 이미지 수, 열기 실패 수)`.
fn scan_document(document: &Document, max_images: usize) -> (Vec<(String, Anim)>, usize, usize) {
    // 이미지 경로 수집(컨테이너 디렉터리만 내려간다).
    let mut images: Vec<String> = Vec::new();
    let mut stack = vec![(document.root(), String::new())];
    while let Some((node, path)) = stack.pop() {
        for child in &node.children {
            let child_path = if path.is_empty() {
                child.name.clone()
            } else {
                format!("{path}/{}", child.name)
            };
            if matches!(child.value, WzValue::Image(_) | WzValue::MsImage(_)) {
                images.push(child_path);
            } else {
                stack.push((child, child_path));
            }
        }
    }
    images.sort();

    let mut all: Vec<(String, Anim)> = Vec::new();
    let mut failed = 0_usize;
    for (done, path) in images.iter().take(max_images).enumerate() {
        match document.open_image_by_path(path) {
            Ok(image) => scan_image(&image.root, path, &mut all),
            Err(_) => failed += 1,
        }
        if (done + 1) % 500 == 0 {
            println!("  … {}개 훑음, 애니메이션 {}개", done + 1, all.len());
        }
    }
    (all, images.len(), failed)
}

/// 가설별 한 사이클 길이 예측(ms). 누락·0 이하 지연이 있으면 `None`(별도 분류로 본다).
#[derive(Debug, Clone, Copy, PartialEq)]
struct Cycle {
    raw: f64,
    floor10: f64,
    floor30: f64,
    /// 각 지연을 60Hz 틱(16.667ms)의 배수로 올림.
    tick60: f64,
}

impl Cycle {
    /// 가설 사이의 최대 차이 ÷ 원값. 클수록 녹화로 가설을 가르기 쉽다.
    fn spread(&self) -> f64 {
        let all = [self.raw, self.floor10, self.floor30, self.tick60];
        let max = all.iter().copied().fold(f64::MIN, f64::max);
        let min = all.iter().copied().fold(f64::MAX, f64::min);
        if self.raw > 0.0 {
            (max - min) / self.raw
        } else {
            0.0
        }
    }
}

fn cycle(anim: &Anim) -> Option<Cycle> {
    let mut total = Cycle {
        raw: 0.0,
        floor10: 0.0,
        floor30: 0.0,
        tick60: 0.0,
    };
    for delay in &anim.delays {
        let d = *delay.as_ref().filter(|d| **d > 0)? as f64;
        total.raw += d;
        total.floor10 += d.max(10.0);
        total.floor30 += d.max(30.0);
        total.tick60 += (d / (1000.0 / 60.0)).ceil() * (1000.0 / 60.0);
    }
    Some(total)
}

/// 맨눈으로 관찰하기 쉬운 곳(배경·오브젝트·NPC는 맵에 가만히 있어도 반복 재생된다).
fn easy_to_observe(path: &str) -> bool {
    path.contains("/Obj/")
        || path.contains("/Back/")
        || path.starts_with("Obj/")
        || path.starts_with("Back/")
        || path.starts_with("Npc/")
        || path.contains("/Npc/")
}

fn csv_line(path: &str, anim: &Anim) -> String {
    let known: Vec<i64> = anim.delays.iter().flatten().copied().collect();
    let delays = anim
        .delays
        .iter()
        .map(|d| d.map_or_else(|| "-".to_owned(), |v| v.to_string()))
        .collect::<Vec<_>>()
        .join(";");
    let (f10, f30, t60, spread) = cycle(anim).map_or_else(
        || (String::new(), String::new(), String::new(), String::new()),
        |c| {
            (
                format!("{:.1}", c.floor10),
                format!("{:.1}", c.floor30),
                format!("{:.1}", c.tick60),
                format!("{:.1}", c.spread() * 100.0),
            )
        },
    );
    format!(
        "\"{}\",{},{},{},{},{},{},{f10},{f30},{t60},{spread},{},\"{}\"",
        path.replace('"', "\"\""),
        anim.frames,
        known.iter().sum::<i64>(),
        known.iter().min().map_or_else(String::new, i64::to_string),
        known.iter().max().map_or_else(String::new, i64::to_string),
        anim.alpha_frames,
        anim.uol_frames,
        u8::from(easy_to_observe(path)),
        delays
    )
}

/// CSV와 콘솔 요약·검증 후보를 낸다.
fn write_report(
    all: &[(String, Anim)],
    image_count: usize,
    max_images: usize,
    failed: usize,
    report_dir: &std::path::Path,
) {
    // CSV.
    let mut csv = String::from(
        "path,frames,total_ms,min,max,alpha_frames,uol_frames,sum_floor10,sum_floor30,sum_tick60,spread_pct,easy,delays\n",
    );
    for (path, anim) in all {
        writeln!(csv, "{}", csv_line(path, anim)).unwrap();
    }
    let csv_path = report_dir.join("animations.csv");
    std::fs::write(&csv_path, csv).unwrap();

    // 분류별 개수와 지연 값 히스토그램.
    let mut by_class: BTreeMap<&str, usize> = BTreeMap::new();
    let mut histogram: BTreeMap<i64, usize> = BTreeMap::new();
    for (_, anim) in all {
        for class in classes(anim) {
            *by_class.entry(class).or_default() += 1;
        }
        for delay in anim.delays.iter().flatten() {
            *histogram.entry(*delay).or_default() += 1;
        }
    }
    println!(
        "\n애니메이션 {}개(이미지 {}개 중 열기 실패 {failed}) — CSV: {}",
        all.len(),
        image_count.min(max_images),
        csv_path.display()
    );
    println!("\n[분류별 애니메이션 수 — 한 애니메이션이 여러 분류에 걸린다]");
    for (class, count) in &by_class {
        println!("  {class:<18} {count}");
    }
    let mut top: Vec<_> = histogram.iter().collect();
    top.sort_by(|a, b| b.1.cmp(a.1).then(a.0.cmp(b.0)));
    println!("\n[프레임 delay 값 상위 25 — 값: 프레임 수]");
    for (delay, count) in top.into_iter().take(25) {
        println!("  {delay:>6}ms : {count}");
    }

    // 가설 분리력: 한 사이클 길이 예측이 가설마다 가장 크게 갈리는 애니메이션.
    // 화면 녹화로 개별 프레임(10ms 대)을 재기는 어렵지만, 사이클을 수십~수백 번 돌려 평균 주기를 재면 된다.
    println!(
        "\n[가설 분리력 상위 — 사이클 예측(ms) raw / 하한10 / 하한30 / 60Hz틱, 프레임 3~12, 알파 없음]"
    );
    for easy_only in [true, false] {
        let mut ranked: Vec<(&String, &Anim, Cycle)> = all
            .iter()
            .filter(|(path, a)| {
                (3..=12).contains(&a.frames)
                    && a.alpha_frames == 0
                    && a.uol_frames == 0
                    && easy_to_observe(path) == easy_only
            })
            .filter_map(|(path, a)| cycle(a).map(|c| (path, a, c)))
            .filter(|(_, _, c)| c.spread() > 0.0)
            .collect();
        ranked.sort_by(|a, b| b.2.spread().total_cmp(&a.2.spread()).then(a.0.cmp(b.0)));
        println!(
            "\n  <{}>  (후보 {}개)",
            if easy_only {
                "관찰 쉬움: Obj·Back·Npc"
            } else {
                "그 외"
            },
            ranked.len()
        );
        for (path, anim, c) in ranked.into_iter().take(10) {
            println!(
                "    {path}  {:.0} / {:.0} / {:.0} / {:.0}  (분리 {:.0}%)  delays={:?}",
                c.raw,
                c.floor10,
                c.floor30,
                c.tick60,
                c.spread() * 100.0,
                anim.delays
            );
        }
    }

    // 검증 후보: 분류마다 프레임 4~12개인 것 중 짧은 순 5개. 대조군(uniform_30/10/100)도 포함.
    println!(
        "\n[검증 후보 — 영상 녹화로 클라이언트와 비교할 만한 것(프레임 4~12, 총 길이 짧은 순)]"
    );
    for class in [
        "non_uniform",
        "below_30",
        "zero_or_negative",
        "missing",
        "alpha_timeline",
        "uniform_other",
        "uniform_30",
        "uniform_10",
        "uniform_100",
    ] {
        let mut picks: Vec<&(String, Anim)> = all
            .iter()
            .filter(|(_, a)| (4..=12).contains(&a.frames) && classes(a).contains(&class))
            .collect();
        picks.sort_by_key(|(path, a)| (a.delays.iter().flatten().sum::<i64>(), path.clone()));
        println!("\n  <{class}>  (후보 {}개)", picks.len());
        for (path, anim) in picks.into_iter().take(5) {
            println!("    {path}  delays={:?}", anim.delays);
        }
    }
}

#[test]
fn analyze_finds_frame_lists_and_classifies_delays() {
    use wcr_wz::WzCanvas;
    let canvas = || WzCanvas {
        width: 1,
        height: 1,
        format: 2,
        scale: 0,
        pages: 0,
        unknown1: 0,
        data_offset: 0,
        data_length: 0,
    };
    let frame = |index: usize, delay: Option<i32>, alpha: bool| {
        let mut node = WzNode::new(index.to_string(), WzValue::Canvas(canvas()));
        if let Some(delay) = delay {
            node.push(WzNode::int("delay", delay));
        }
        if alpha {
            node.push(WzNode::int("a0", 255));
        }
        node
    };
    let build = |frames: &[(Option<i32>, bool)]| {
        let mut root = WzNode::directory("stand");
        for (index, (delay, alpha)) in frames.iter().enumerate() {
            root.push(frame(index, *delay, *alpha));
        }
        root
    };

    let uniform_30 = analyze(&build(&[(Some(30), false); 4])).unwrap();
    assert_eq!(classes(&uniform_30), ["uniform_30"]);

    let uniform_10 = analyze(&build(&[(Some(10), false); 3])).unwrap();
    assert_eq!(classes(&uniform_10), ["below_30", "uniform_10"]);

    let mixed = analyze(&build(&[
        (Some(30), false),
        (Some(120), true),
        (Some(0), false),
    ]))
    .unwrap();
    assert_eq!(
        classes(&mixed),
        ["zero_or_negative", "alpha_timeline", "non_uniform"]
    );

    // 누락이 있으면 균일 판정을 하지 않는다.
    let missing = analyze(&build(&[(Some(30), false), (None, false)])).unwrap();
    assert_eq!(classes(&missing), ["missing"]);

    // 프레임 하나뿐이거나 번호가 끊기면 애니메이션이 아니다.
    assert!(analyze(&build(&[(Some(30), false)])).is_none());
    let mut gap = build(&[(Some(30), false), (Some(30), false)]);
    gap.push(frame(3, Some(30), false));
    assert_eq!(analyze(&gap).unwrap().frames, 2);
}

#[test]
fn scan_image_does_not_descend_into_animations() {
    use wcr_wz::WzCanvas;
    let canvas = WzCanvas {
        width: 1,
        height: 1,
        format: 2,
        scale: 0,
        pages: 0,
        unknown1: 0,
        data_offset: 0,
        data_length: 0,
    };
    let mut stand = WzNode::directory("stand");
    for index in 0..2 {
        let mut frame = WzNode::new(index.to_string(), WzValue::Canvas(canvas.clone()));
        frame.push(WzNode::int("delay", 90));
        stand.push(frame);
    }
    let mut root = WzNode::directory("root");
    root.push(stand);
    let mut found = Vec::new();
    scan_image(&root, "Mob/100.img", &mut found);
    assert_eq!(found.len(), 1);
    assert_eq!(found[0].0, "Mob/100.img/stand");
    assert_eq!(
        csv_line(&found[0].0, &found[0].1),
        "\"Mob/100.img/stand\",2,180,90,90,0,0,180.0,180.0,200.0,11.1,0,\"90;90\""
    );
}

#[test]
fn scans_a_synthetic_wz_end_to_end() {
    let dir = std::env::temp_dir().join(format!("wcr-anim-scan-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let file = dir.join(wcr_wz::testkit::WZ_FILE_NAME);
    std::fs::write(&file, wcr_wz::testkit::sample_animation_wz_bytes()).unwrap();
    let document = Document::open(&file).expect("합성 WZ 열기");
    let (found, images, failed) = scan_document(&document, usize::MAX);
    std::fs::remove_dir_all(&dir).ok();
    assert_eq!(failed, 0);
    assert!(images >= 1, "이미지를 찾지 못했다");
    assert!(
        !found.is_empty(),
        "합성 애니메이션 WZ에서 애니메이션을 찾지 못했다"
    );
    let report_dir = std::env::temp_dir().join(format!("wcr-anim-report-{}", std::process::id()));
    std::fs::create_dir_all(&report_dir).unwrap();
    write_report(&found, images, usize::MAX, failed, &report_dir);
    let csv = std::fs::read_to_string(report_dir.join("animations.csv")).unwrap();
    std::fs::remove_dir_all(&report_dir).ok();
    assert!(csv.starts_with("path,frames,total_ms"));
    assert!(csv.contains("0100100.img/stand"), "{csv}");
}

#[test]
#[ignore = "실데이터 필요(WCR_REAL_WZ_DIR)"]
fn scan_real_wz_animation_delays() {
    let Some(dir) = std::env::var("WCR_REAL_WZ_DIR").ok().map(PathBuf::from) else {
        return;
    };
    if !dir.exists() {
        return;
    }
    let max_images = std::env::var("WCR_ANIM_MAX_IMAGES")
        .ok()
        .and_then(|v| v.parse::<usize>().ok())
        .unwrap_or(usize::MAX);
    let report_dir = std::env::var("WCR_ANIM_REPORT_DIR")
        .map(PathBuf::from)
        .unwrap_or_else(|_| std::env::temp_dir().join("wcr-anim-delays"));
    std::fs::create_dir_all(&report_dir).unwrap();

    let document = Document::open(&dir).expect("문서 열기");
    let (all, image_count, failed) = scan_document(&document, max_images);
    println!("이미지 {image_count}개 발견");

    write_report(&all, image_count, max_images, failed, &report_dir);
}
