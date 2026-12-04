//! 통합 테스트용 합성 컨테이너(feature `fixtures`).
//!
//! `wcr-app`의 `egui_kittest` 테스트는 **파일에서 열리는 실제 경로**를 검증해야 하므로
//! 합성 WZ/MS 바이트가 필요하다. 게임 자산은 커밋할 수 없고(`AGENTS.md` §2.5),
//! 테스트 전용 빌더(`fixture*`)는 크레이트 밖에서 보이지 않는다. 그래서 이 모듈이
//! 그 빌더들을 감싸 **완성된 컨테이너 바이트**만 공개한다.
//!
//! ```text
//! String.wz (PKG1, KMS)
//!   Mob.img      이미지 — 중복 이름(dup), 한글 문자열, Canvas, Sound(PCM), UOL(내부/다른 이미지/트리 밖)
//!   Item.img     이미지 — UOL이 가리키는 대상
//!   Broken.img   이미지가 아닌 페이로드 — 항목 단위 오류 표시 검증용
//!   dup          Int 1   ┐ 컨테이너 수준 중복 이름
//!   dup          Int 2   ┘
//!   Empty        빈 디렉터리
//!
//! Mob_00000.ms (MS v2)
//!   Mob/0100000.img  Canvas, UOL(다른 이미지), 중복 이름
//!   Mob/0100001.img  UOL 대상
//! ```
//!
//! 이 바이트는 **합성 데이터**다(원본 게임 파일을 읽지 않는다). 각 함수는 호출마다
//! 새 `Vec<u8>`을 만든다.

use crate::crypto::KeyKind;
use crate::fixture::{Spec, build_pkg1};
use crate::fixture_img::{ImgBuilder, ImgValue};
use crate::fixture_ms::{MsFixtureEntry, build_ms};
use crate::ms::MsVersion;

/// 합성 WZ의 파일 이름(루트 노드 이름이 된다).
pub const WZ_FILE_NAME: &str = "String.wz";
/// 합성 MS의 파일 이름(키 유도에 쓰이므로 `MsFile::open`의 파일 이름과 같아야 한다).
pub const MS_FILE_NAME: &str = "Mob_00000.ms";
/// 합성 WZ를 만들 때 쓰는 `copyright` 문자열.
const WZ_COPYRIGHT: &str = "synthetic test fixture (not game data)";

/// `Mob.img`의 픽셀(8x8 ARGB8888, 위→아래 그라데이션 + 알파 감소).
const MOB_ICON_PIXELS: [u8; 8 * 8 * 4] = make_icon_pixels();
/// `Item.img` 안 캔버스 픽셀(2x2).
const ITEM_ICON_PIXELS: [u8; 2 * 2 * 4] = [
    10, 20, 30, 255, 40, 50, 60, 128, 70, 80, 90, 0, 0, 0, 0, 255,
];
/// `_outlink` 자리표시자(1×1, 보라색) — 실제 아이콘과 색이 다르다.
const PLACEHOLDER_PIXELS: [u8; 4] = [255, 0, 255, 255];
/// `Mob.img/sfx`의 PCM 샘플(8kHz 8비트 모노 480,000샘플 = 60초).
///
/// 앱의 재생 상태 테스트는 `egui_kittest`가 여러 프레임을 돌린 뒤에도 "재생 중"이어야 한다.
/// 짧은 소리는 첫 프레임들에서 끝나 버려 상태를 관찰할 수 없다.
static MOB_SAMPLES: [u8; 480_000] = make_samples();

/// 컴파일 시점에 8x8 아이콘 픽셀을 만든다.
const fn make_icon_pixels() -> [u8; 8 * 8 * 4] {
    let mut pixels = [0_u8; 8 * 8 * 4];
    let mut y = 0;
    while y < 8 {
        let mut x = 0;
        while x < 8 {
            let index = (y * 8 + x) * 4;
            pixels[index] = (x as u8) * 30;
            pixels[index + 1] = (y as u8) * 30;
            pixels[index + 2] = 128;
            pixels[index + 3] = 255 - (y as u8) * 20;
            x += 1;
        }
        y += 1;
    }
    pixels
}

/// 컴파일 시점에 PCM 샘플을 만든다(톱니 파형).
const fn make_samples() -> [u8; 480_000] {
    let mut samples = [0_u8; 480_000];
    let mut index = 0;
    while index < 480_000 {
        samples[index] = (index as u8).wrapping_mul(7);
        index += 1;
    }
    samples
}

/// UI 테스트용 합성 WZ(PKG1/KMS) 바이트.
///
/// 호출할 때마다 새로 만든다(빌더가 이미지 페이로드를 정적 슬라이스로 받으므로 내부에서
/// `Box::leak`으로 고정한다 — 테스트 프로세스 한 번 사는 비용이다).
#[must_use]
pub fn sample_wz_bytes() -> Vec<u8> {
    let mob = leak(build_mob_image());
    let item = leak(build_item_image());
    let broken: &'static [u8] = b"this is not an img";

    let entries = vec![
        Spec::Image {
            name: "Mob.img",
            utf16_name: false,
            name_by_offset: false,
            payload: mob,
        },
        Spec::Image {
            name: "Item.img",
            utf16_name: false,
            name_by_offset: true,
            payload: item,
        },
        Spec::Image {
            name: "Broken.img",
            utf16_name: false,
            name_by_offset: false,
            payload: broken,
        },
        Spec::Dir {
            name: "Empty",
            children: Vec::new(),
        },
    ];

    build_pkg1(Some(95), KeyKind::Kms, &entries, WZ_COPYRIGHT)
}

/// 이미지가 많은 합성 WZ(PKG1/KMS) 바이트 — `QuestData.wz` 같은 "이미지 수천 개" 파일을 흉내 낸다.
///
/// 모든 이미지는 이름과 내용이 같다(중복 이름 허용). `모두 펼치기`가 이미지를 **열지 않는지**
/// (한 프레임에 수천 이미지를 열지 않는지) `wcr-app` 회귀 테스트가 검사한다.
#[must_use]
pub fn many_images_wz_bytes(count: usize) -> Vec<u8> {
    let item = leak(build_item_image());
    let entries: Vec<Spec> = (0..count)
        .map(|_| Spec::Image {
            name: "dup.img",
            utf16_name: false,
            name_by_offset: false,
            payload: item,
        })
        .collect();
    build_pkg1(Some(95), KeyKind::Kms, &entries, WZ_COPYRIGHT)
}

/// CharaSim UI 테스트용 합성 장비 WZ(PKG1/KMS) 바이트.
///
/// `01002000.img` 하나에 `info`(요구치·스탯·tuc)와 `iconRaw` 캔버스가 있다. 옆에
/// [`sample_string_eqp_wz_bytes`]를 `String.wz`로 두면 이름이 "빨간 모자"로 나온다.
#[must_use]
pub fn sample_gear_wz_bytes() -> Vec<u8> {
    let image = leak(build_gear_image());
    let icon_only = leak(build_gear_icon_only_image());
    let outlink = leak(build_gear_outlink_image());
    let inlink = leak(build_gear_inlink_image());
    let entries = vec![
        Spec::Image {
            name: "01002000.img",
            utf16_name: false,
            name_by_offset: false,
            payload: image,
        },
        Spec::Image {
            name: "01002001.img",
            utf16_name: false,
            name_by_offset: false,
            payload: icon_only,
        },
        Spec::Image {
            name: "01002002.img",
            utf16_name: false,
            name_by_offset: false,
            payload: outlink,
        },
        Spec::Image {
            name: "01002003.img",
            utf16_name: false,
            name_by_offset: false,
            payload: inlink,
        },
    ];
    build_pkg1(Some(95), KeyKind::Kms, &entries, WZ_COPYRIGHT)
}

/// CharaSim UI 테스트용 합성 `String.wz`(Eqp.img) 바이트.
#[must_use]
pub fn sample_string_eqp_wz_bytes() -> Vec<u8> {
    let image = leak(build_eqp_string_image());
    let entries = vec![Spec::Image {
        name: "Eqp.img",
        utf16_name: false,
        name_by_offset: false,
        payload: image,
    }];
    build_pkg1(Some(95), KeyKind::Kms, &entries, WZ_COPYRIGHT)
}

fn build_gear_image() -> Vec<u8> {
    let mut builder = ImgBuilder::new(KeyKind::Kms);
    builder.property(&[
        (
            "info",
            ImgValue::Object(vec![
                ("reqLevel", ImgValue::Int(10)),
                ("reqSTR", ImgValue::Int(20)),
                ("incSTR", ImgValue::Int(3)),
                ("incPAD", ImgValue::Int(7)),
                ("tuc", ImgValue::Int(7)),
                (
                    "iconRaw",
                    ImgValue::Canvas {
                        width: 2,
                        height: 2,
                        format: 2,
                        scale: 0,
                        pages: 0,
                        pixels: &ITEM_ICON_PIXELS,
                    },
                ),
            ]),
        ),
        ("sample", ImgValue::Int(1)),
    ]);
    builder.finish()
}

/// 실제 `Character.wz`처럼 아이콘을 `_Canvas` 세트로 넘긴(`_outlink`) 장비 이미지.
///
/// `info/iconRaw`는 1×1 자리표시자 + `_outlink = "Character/Cap/_Canvas/01002002.img/info/iconRaw"`.
/// 실제 2×2 픽셀은 [`sample_canvas_wz_bytes`]에 있다.
fn build_gear_outlink_image() -> Vec<u8> {
    let mut builder = ImgBuilder::new(KeyKind::Kms);
    builder.property(&[(
        "info",
        ImgValue::Object(vec![
            ("reqLevel", ImgValue::Int(10)),
            ("tuc", ImgValue::Int(3)),
            (
                "iconRaw",
                ImgValue::CanvasWithChildren {
                    width: 1,
                    height: 1,
                    format: 2,
                    scale: 0,
                    pages: 0,
                    pixels: &PLACEHOLDER_PIXELS,
                    children: vec![(
                        "_outlink",
                        ImgValue::String("Character/Cap/_Canvas/01002002.img/info/iconRaw"),
                    )],
                },
            ),
        ]),
    )]);
    builder.finish()
}

/// 같은 이미지 안 `info/icon`을 `info/iconRaw`가 `_inlink`로 가리키는 장비 이미지.
///
/// `_inlink`는 `_outlink`와 달리 **이미지 안 경로**다(원본 `Wz_NodeExtension2`).
/// `CharaSimState::icon`은 `info/iconRaw`를 먼저 보므로, `iconRaw`에 1×1 자리표시자와
/// `_inlink = "info/icon"`을 두어 실제 `_inlink` 경로가 실행되도록 한다.
fn build_gear_inlink_image() -> Vec<u8> {
    let mut builder = ImgBuilder::new(KeyKind::Kms);
    builder.property(&[(
        "info",
        ImgValue::Object(vec![
            ("reqLevel", ImgValue::Int(10)),
            ("fixedGrade", ImgValue::Int(5)),
            (
                "iconRaw",
                ImgValue::CanvasWithChildren {
                    width: 1,
                    height: 1,
                    format: 2,
                    scale: 0,
                    pages: 0,
                    pixels: &PLACEHOLDER_PIXELS,
                    children: vec![("_inlink", ImgValue::String("info/icon"))],
                },
            ),
            (
                "icon",
                ImgValue::Canvas {
                    width: 2,
                    height: 2,
                    format: 2,
                    scale: 0,
                    pages: 0,
                    pixels: &ITEM_ICON_PIXELS,
                },
            ),
        ]),
    )]);
    builder.finish()
}

/// `_Canvas` 세트(옆 폴더 `_Canvas/_Canvas.wz`) — 실제 2×2 아이콘 픽셀.
#[must_use]
pub fn sample_canvas_wz_bytes() -> Vec<u8> {
    let mut builder = ImgBuilder::new(KeyKind::Kms);
    builder.property(&[(
        "info",
        ImgValue::Object(vec![(
            "iconRaw",
            ImgValue::Canvas {
                width: 2,
                height: 2,
                format: 2,
                scale: 0,
                pages: 0,
                pixels: &ITEM_ICON_PIXELS,
            },
        )]),
    )]);
    let image = leak(builder.finish());
    let entries = vec![Spec::Image {
        name: "01002002.img",
        utf16_name: false,
        name_by_offset: false,
        payload: image,
    }];
    build_pkg1(Some(95), KeyKind::Kms, &entries, WZ_COPYRIGHT)
}

fn build_gear_icon_only_image() -> Vec<u8> {
    let mut builder = ImgBuilder::new(KeyKind::Kms);
    builder.property(&[(
        "info",
        ImgValue::Object(vec![
            ("reqLevel", ImgValue::Int(10)),
            ("tuc", ImgValue::Int(0)),
            (
                "icon",
                ImgValue::Canvas {
                    width: 2,
                    height: 2,
                    format: 2,
                    scale: 0,
                    pages: 0,
                    pixels: &ITEM_ICON_PIXELS,
                },
            ),
        ]),
    )]);
    builder.finish()
}

/// CharaSim UI 테스트용 합성 아이템 WZ(PKG1/KMS) 바이트 — **실제 `Item.wz`와 같은 모양**이다.
///
/// 분류 이미지 `0200.img` 안에 아이템 노드가 들어 있다(`0200.img/02000000`).
/// * `02000000` — `info`(price·tradeBlock·`iconRaw`) + `spec`(cosmetic)
/// * `02000001` — `info/icon`만 있고 `iconRaw`가 없다(아이콘 대체 경로 검증)
#[must_use]
pub fn sample_item_wz_bytes() -> Vec<u8> {
    let image = leak(build_category_item_image());
    let entries = vec![Spec::Image {
        name: "0200.img",
        utf16_name: false,
        name_by_offset: false,
        payload: image,
    }];
    build_pkg1(Some(95), KeyKind::Kms, &entries, WZ_COPYRIGHT)
}

/// CharaSim UI 테스트용 합성 `String.wz`(Consume.img) 바이트.
#[must_use]
pub fn sample_string_item_wz_bytes() -> Vec<u8> {
    let image = leak(build_consume_string_image());
    let entries = vec![Spec::Image {
        name: "Consume.img",
        utf16_name: false,
        name_by_offset: false,
        payload: image,
    }];
    build_pkg1(Some(95), KeyKind::Kms, &entries, WZ_COPYRIGHT)
}

fn build_category_item_image() -> Vec<u8> {
    let mut builder = ImgBuilder::new(KeyKind::Kms);
    builder.property(&[
        (
            "02000000",
            ImgValue::Object(vec![
                (
                    "info",
                    ImgValue::Object(vec![
                        ("price", ImgValue::Int(100)),
                        ("tradeBlock", ImgValue::Int(1)),
                        (
                            "iconRaw",
                            ImgValue::Canvas {
                                width: 2,
                                height: 2,
                                format: 2,
                                scale: 0,
                                pages: 0,
                                pixels: &ITEM_ICON_PIXELS,
                            },
                        ),
                    ]),
                ),
                (
                    "spec",
                    ImgValue::Object(vec![("cosmetic", ImgValue::Int(1))]),
                ),
            ]),
        ),
        (
            "02000001",
            ImgValue::Object(vec![(
                "info",
                ImgValue::Object(vec![
                    ("price", ImgValue::Int(250)),
                    (
                        "icon",
                        ImgValue::Canvas {
                            width: 2,
                            height: 2,
                            format: 2,
                            scale: 0,
                            pages: 0,
                            pixels: &ITEM_ICON_PIXELS,
                        },
                    ),
                ]),
            )]),
        ),
        (
            "02000002",
            ImgValue::Object(vec![(
                "info",
                ImgValue::Object(vec![("price", ImgValue::Int(999))]),
            )]),
        ),
    ]);
    builder.finish()
}

/// CharaSim 테스트용 합성 `String.wz`(큰 Mob.img) 바이트.
///
/// 실제 `String.wz`처럼 표가 크면 파싱에 시간이 걸린다. 문자열 사전을 **UI 스레드에서**
/// 읽는지(프레임이 멈추는지)를 재는 회귀 테스트가 쓴다.
#[must_use]
pub fn sample_large_string_wz_bytes(entries: usize) -> Vec<u8> {
    let mut builder = ImgBuilder::new(KeyKind::Kms);
    let mut children: Vec<(&'static str, ImgValue<'static>)> = Vec::with_capacity(entries);
    for index in 0..entries {
        let id = 100_000 + index;
        children.push((
            leak_str(format!("{id}")),
            ImgValue::Object(vec![
                ("name", ImgValue::String("달팽이")),
                ("desc", ImgValue::String("작은 달팽이")),
            ]),
        ));
    }
    builder.property(&children);
    let image = leak(builder.finish());
    let eqp = leak(build_eqp_string_image());
    let entries = vec![
        Spec::Image {
            name: "Mob.img",
            utf16_name: false,
            name_by_offset: false,
            payload: image,
        },
        Spec::Image {
            name: "Eqp.img",
            utf16_name: false,
            name_by_offset: false,
            payload: eqp,
        },
    ];
    build_pkg1(Some(95), KeyKind::Kms, &entries, WZ_COPYRIGHT)
}

fn leak_str(text: String) -> &'static str {
    Box::leak(text.into_boxed_str())
}

fn build_consume_string_image() -> Vec<u8> {
    let mut builder = ImgBuilder::new(KeyKind::Kms);
    builder.property(&[
        (
            "02000000",
            ImgValue::Object(vec![
                ("name", ImgValue::String("빨간 포션")),
                ("desc", ImgValue::String("HP를 50 회복한다.")),
            ]),
        ),
        (
            "02000001",
            ImgValue::Object(vec![("name", ImgValue::String("주황 포션"))]),
        ),
        (
            "02000002",
            ImgValue::Object(vec![("name", ImgValue::String("빨간 포션"))]),
        ),
    ]);
    builder.finish()
}

fn build_eqp_string_image() -> Vec<u8> {
    let mut builder = ImgBuilder::new(KeyKind::Kms);
    builder.property(&[(
        "Eqp",
        ImgValue::Object(vec![(
            "Cap",
            ImgValue::Object(vec![
                (
                    "1002000",
                    ImgValue::Object(vec![("name", ImgValue::String("빨간 모자"))]),
                ),
                (
                    "1002001",
                    ImgValue::Object(vec![("name", ImgValue::String("파란 모자"))]),
                ),
            ]),
        )]),
    )]);
    builder.finish()
}

/// UI 테스트용 합성 MS(v2) 바이트.
#[must_use]
pub fn sample_ms_bytes() -> Vec<u8> {
    let entries = vec![
        MsFixtureEntry {
            name: "Mob/0100000.img",
            payload: build_ms_mob_image(),
        },
        MsFixtureEntry {
            name: "Mob/0100001.img",
            payload: build_ms_target_image(),
        },
    ];
    build_ms(MS_FILE_NAME, MsVersion::V2, &entries)
}

/// `Mob.img` 안의 캔버스 노드 이름.
pub const WZ_CANVAS_NODE: &str = "icon";
/// `Mob.img` 안의 UOL 노드 이름(이미지 안 중복 이름 `dup`을 가리킨다).
pub const WZ_UOL_INNER: &str = "link";
/// `Mob.img` 안의 UOL 노드 이름(다른 이미지 `Item.img`를 가리킨다).
pub const WZ_UOL_CROSS_IMAGE: &str = "toItem";
/// `Mob.img` 안의 UOL 노드 이름(트리 밖을 가리킨다).
pub const WZ_UOL_ESCAPED: &str = "out";

fn leak(bytes: Vec<u8>) -> &'static [u8] {
    Box::leak(bytes.into_boxed_slice())
}

fn build_mob_image() -> Vec<u8> {
    let mut builder = ImgBuilder::new(KeyKind::Kms);
    builder.property(&[
        ("dup", ImgValue::Int(1)),
        ("name", ImgValue::String("달팽이")),
        ("info", ImgValue::Object(vec![("level", ImgValue::Int(3))])),
        ("dup", ImgValue::Int(2)),
        (
            WZ_CANVAS_NODE,
            ImgValue::Canvas {
                width: 8,
                height: 8,
                format: 2,
                scale: 0,
                pages: 0,
                pixels: &MOB_ICON_PIXELS,
            },
        ),
        (
            "sfx",
            ImgValue::Sound {
                duration_ms: 60_000,
                samples: &MOB_SAMPLES,
            },
        ),
        (WZ_UOL_INNER, ImgValue::Uol("dup")),
        (WZ_UOL_CROSS_IMAGE, ImgValue::Uol("../Item.img/dup")),
        (WZ_UOL_ESCAPED, ImgValue::Uol("../../../outside")),
    ]);
    builder.finish()
}

fn build_item_image() -> Vec<u8> {
    let mut builder = ImgBuilder::new(KeyKind::Kms);
    builder.property(&[
        ("dup", ImgValue::Int(9)),
        (
            "itemIcon",
            ImgValue::Canvas {
                width: 2,
                height: 2,
                format: 2,
                scale: 0,
                pages: 0,
                pixels: &ITEM_ICON_PIXELS,
            },
        ),
    ]);
    builder.finish()
}

fn build_ms_mob_image() -> Vec<u8> {
    let mut builder = ImgBuilder::new(KeyKind::Bms);
    builder.property(&[
        ("id", ImgValue::Int(1_000_000)),
        ("name", ImgValue::String("합성 몹")),
        ("dup", ImgValue::Int(1)),
        ("dup", ImgValue::Int(2)),
        (
            "icon",
            ImgValue::Canvas {
                width: 4,
                height: 4,
                format: 2,
                scale: 0,
                pages: 0,
                pixels: &[7_u8; 4 * 4 * 4],
            },
        ),
        ("link", ImgValue::Uol("../0100001.img/id")),
        ("out", ImgValue::Uol("../../outside")),
    ]);
    builder.finish()
}

fn build_ms_target_image() -> Vec<u8> {
    let mut builder = ImgBuilder::new(KeyKind::Bms);
    builder.property(&[
        ("id", ImgValue::Int(1_000_001)),
        ("level", ImgValue::Short(7)),
    ]);
    builder.finish()
}

// ---------------------------------------------------------------------------
// Slice 2 — 스킬·몹·NPC·세트·잠재 옵션 픽스처
// ---------------------------------------------------------------------------

/// CharaSim Slice 2 몹 WZ — 실제 `Mob.wz` 모양(`Mob/0100100.img`)이다.
#[must_use]
pub fn sample_mob_wz_bytes() -> Vec<u8> {
    let image = leak(build_mob_tooltip_image());
    let entries = vec![Spec::Image {
        name: "0100100.img",
        utf16_name: false,
        name_by_offset: false,
        payload: image,
    }];
    build_pkg1(Some(95), KeyKind::Kms, &entries, WZ_COPYRIGHT)
}

fn build_mob_tooltip_image() -> Vec<u8> {
    let mut builder = ImgBuilder::new(KeyKind::Kms);
    builder.property(&[
        (
            "info",
            ImgValue::Object(vec![
                ("level", ImgValue::Int(10)),
                ("maxHP", ImgValue::Int(1_250)),
                ("maxMP", ImgValue::Int(30)),
                ("PADamage", ImgValue::Int(30)),
                ("MADamage", ImgValue::Int(12)),
                ("PDDamage", ImgValue::Int(5)),
                ("PDRate", ImgValue::Int(10)),
                ("acc", ImgValue::Int(40)),
                ("eva", ImgValue::Int(2)),
                ("pushed", ImgValue::Int(1_500)),
                ("exp", ImgValue::Int(12)),
                ("elemAttr", ImgValue::String("F1P2")),
                ("boss", ImgValue::Int(1)),
            ]),
        ),
        (
            "stand",
            ImgValue::Object(vec![(
                "0",
                ImgValue::Canvas {
                    width: 2,
                    height: 2,
                    format: 2,
                    scale: 0,
                    pages: 0,
                    pixels: &ITEM_ICON_PIXELS,
                },
            )]),
        ),
    ]);
    builder.finish()
}

/// CharaSim Slice 2 NPC WZ — 실제 `Npc.wz` 모양(`Npc/0200000.img`)이다.
#[must_use]
pub fn sample_npc_wz_bytes() -> Vec<u8> {
    let image = leak(build_npc_tooltip_image());
    let entries = vec![Spec::Image {
        name: "0200000.img",
        utf16_name: false,
        name_by_offset: false,
        payload: image,
    }];
    build_pkg1(Some(95), KeyKind::Kms, &entries, WZ_COPYRIGHT)
}

fn build_npc_tooltip_image() -> Vec<u8> {
    let mut builder = ImgBuilder::new(KeyKind::Kms);
    builder.property(&[(
        "info",
        ImgValue::Object(vec![
            ("shop", ImgValue::Int(1)),
            (
                "default",
                ImgValue::Canvas {
                    width: 2,
                    height: 2,
                    format: 2,
                    scale: 0,
                    pages: 0,
                    pixels: &ITEM_ICON_PIXELS,
                },
            ),
        ]),
    )]);
    builder.finish()
}

/// CharaSim Slice 2 스킬 WZ — 실제 모양(`Skill/100.img` 안 `skill/1001002`)이다.
#[must_use]
pub fn sample_skill_wz_bytes() -> Vec<u8> {
    let image = leak(build_skill_tooltip_image());
    let entries = vec![Spec::Image {
        name: "100.img",
        utf16_name: false,
        name_by_offset: false,
        payload: image,
    }];
    build_pkg1(Some(95), KeyKind::Kms, &entries, WZ_COPYRIGHT)
}

fn build_skill_tooltip_image() -> Vec<u8> {
    let mut builder = ImgBuilder::new(KeyKind::Kms);
    builder.property(&[
        (
            "skill",
            ImgValue::Object(vec![(
                "1001002",
                ImgValue::Object(vec![
                    (
                        "common",
                        ImgValue::Object(vec![
                            ("maxLevel", ImgValue::Int(20)),
                            ("x", ImgValue::String("x * 2")),
                        ]),
                    ),
                    (
                        "level",
                        ImgValue::Object(vec![
                            ("1", ImgValue::Object(vec![("x", ImgValue::Int(2))])),
                            ("2", ImgValue::Object(vec![("x", ImgValue::Int(4))])),
                        ]),
                    ),
                    (
                        "icon",
                        ImgValue::Canvas {
                            width: 2,
                            height: 2,
                            format: 2,
                            scale: 0,
                            pages: 0,
                            pixels: &ITEM_ICON_PIXELS,
                        },
                    ),
                ]),
            )]),
        ),
        ("type", ImgValue::Int(1)),
    ]);
    builder.finish()
}

/// CharaSim Slice 2 세트 WZ — 실제 모양(`Etc.wz`의 `SetItemInfo.img`)이다.
#[must_use]
pub fn sample_setitem_wz_bytes() -> Vec<u8> {
    let image = leak(build_setitem_image());
    let entries = vec![Spec::Image {
        name: "SetItemInfo.img",
        utf16_name: false,
        name_by_offset: false,
        payload: image,
    }];
    build_pkg1(Some(95), KeyKind::Kms, &entries, WZ_COPYRIGHT)
}

fn build_setitem_image() -> Vec<u8> {
    let mut builder = ImgBuilder::new(KeyKind::Kms);
    builder.property(&[(
        "1000",
        ImgValue::Object(vec![
            ("setItemName", ImgValue::String("빨간 세트")),
            ("completeCount", ImgValue::Int(3)),
            (
                "ItemID",
                ImgValue::Object(vec![
                    ("0", ImgValue::Int(1_002_000)),
                    (
                        "1",
                        ImgValue::Object(vec![
                            ("representName", ImgValue::String("빨간 모자")),
                            ("typeName", ImgValue::String("모자")),
                            ("0", ImgValue::Int(1_002_000)),
                        ]),
                    ),
                ]),
            ),
            (
                "Effect",
                ImgValue::Object(vec![(
                    "3",
                    ImgValue::Object(vec![
                        ("incSTR", ImgValue::Int(5)),
                        (
                            "Option",
                            ImgValue::Object(vec![(
                                "0",
                                ImgValue::Object(vec![
                                    ("option", ImgValue::Int(4_030_000)),
                                    ("level", ImgValue::Int(3)),
                                ]),
                            )]),
                        ),
                    ]),
                )]),
            ),
        ]),
    )]);
    builder.finish()
}

/// `String.wz`(Mob/Npc/Skill.img) — Slice 2 카드의 이름·설명·요약문.
#[must_use]
pub fn sample_string_chara_wz_bytes() -> Vec<u8> {
    let mob = leak(build_mob_string_image());
    let npc = leak(build_npc_string_image());
    let skill = leak(build_skill_string_image());
    let entries = vec![
        Spec::Image {
            name: "Mob.img",
            utf16_name: false,
            name_by_offset: false,
            payload: mob,
        },
        Spec::Image {
            name: "Npc.img",
            utf16_name: false,
            name_by_offset: false,
            payload: npc,
        },
        Spec::Image {
            name: "Skill.img",
            utf16_name: false,
            name_by_offset: false,
            payload: skill,
        },
    ];
    build_pkg1(Some(95), KeyKind::Kms, &entries, WZ_COPYRIGHT)
}

fn build_mob_string_image() -> Vec<u8> {
    let mut builder = ImgBuilder::new(KeyKind::Kms);
    builder.property(&[(
        "100100",
        ImgValue::Object(vec![("name", ImgValue::String("달팽이"))]),
    )]);
    builder.finish()
}

fn build_npc_string_image() -> Vec<u8> {
    let mut builder = ImgBuilder::new(KeyKind::Kms);
    builder.property(&[(
        "200000",
        ImgValue::Object(vec![
            ("name", ImgValue::String("로저")),
            ("func", ImgValue::String("아이템 상점")),
        ]),
    )]);
    builder.finish()
}

fn build_skill_string_image() -> Vec<u8> {
    let mut builder = ImgBuilder::new(KeyKind::Kms);
    builder.property(&[(
        "1001002",
        ImgValue::Object(vec![
            ("name", ImgValue::String("슬래시 블러스트")),
            ("desc", ImgValue::String("전방을 공격한다.")),
            ("h", ImgValue::String("공격력 #x 증가")),
            ("h1", ImgValue::String("공격력 2 증가")),
        ]),
    )]);
    builder.finish()
}

/// `Item/ItemOption.img` — 잠재 옵션 픽스처(코드 4030000, 레벨 3).
#[must_use]
pub fn sample_item_option_wz_bytes() -> Vec<u8> {
    let mut builder = ImgBuilder::new(KeyKind::Kms);
    builder.property(&[(
        "4030000",
        ImgValue::Object(vec![
            (
                "info",
                ImgValue::Object(vec![
                    ("string", ImgValue::String("STR : +#incSTR")),
                    ("optionType", ImgValue::Int(0)),
                ]),
            ),
            (
                "level",
                ImgValue::Object(vec![(
                    "3",
                    ImgValue::Object(vec![("incSTR", ImgValue::Int(12))]),
                )]),
            ),
        ]),
    )]);
    let image = leak(builder.finish());
    let entries = vec![Spec::Image {
        name: "ItemOption.img",
        utf16_name: false,
        name_by_offset: false,
        payload: image,
    }];
    build_pkg1(Some(95), KeyKind::Kms, &entries, WZ_COPYRIGHT)
}

/// Slice 2 — `Packs/Mob_*.ms` 모양의 몹 MS(v2). 루트 `Mob/` 폴더 아래 진짜 몹 이미지가 있다.
#[must_use]
pub fn sample_mob_ms_bytes() -> Vec<u8> {
    let entries = vec![MsFixtureEntry {
        name: "Mob/0100100.img",
        payload: build_mob_tooltip_image(),
    }];
    build_ms("Mob_00001.ms", MsVersion::V2, &entries)
}

#[cfg(test)]
mod tests {
    use super::{MS_FILE_NAME, WZ_FILE_NAME, sample_ms_bytes, sample_wz_bytes};
    use crate::container::WzPackage;
    use crate::ms::MsFile;
    use crate::node::WzValue;

    fn write_temp(name: &str, bytes: &[u8]) -> std::path::PathBuf {
        use std::sync::atomic::{AtomicU64, Ordering};
        static COUNTER: AtomicU64 = AtomicU64::new(0);
        let sequence = COUNTER.fetch_add(1, Ordering::Relaxed);
        let dir = std::env::temp_dir().join(format!(
            "wcr-testkit-{}-{sequence}-{name}",
            std::process::id()
        ));
        std::fs::create_dir_all(&dir).expect("temp dir");
        let path = dir.join(name);
        std::fs::write(&path, bytes).expect("write fixture");
        path
    }

    #[test]
    fn sample_wz_opens_and_contains_expected_nodes() {
        let path = write_temp(WZ_FILE_NAME, &sample_wz_bytes());
        let package = WzPackage::open(&path).expect("합성 WZ 열기");

        let mob = package.root.find_path("Mob.img").expect("Mob.img");
        let image = package.open_image(mob).expect("Mob.img 열기");
        assert_eq!(image.root.child_at(0).map(|n| n.name.as_str()), Some("dup"));
        assert_eq!(image.root.indices_of("dup").len(), 2);
        assert_eq!(
            image.root.find_path("name").map(|n| n.value.clone()),
            Some(WzValue::String("달팽이".to_owned()))
        );
        assert!(matches!(
            image.root.find_path("icon").map(|n| n.value.clone()),
            Some(WzValue::Canvas(_))
        ));
        assert!(matches!(
            image.root.find_path("sfx").map(|n| n.value.clone()),
            Some(WzValue::Sound(_))
        ));

        let broken = package.root.find_path("Broken.img").expect("Broken.img");
        assert!(package.open_image(broken).is_err());

        let duplicate_names: Vec<_> = package
            .root
            .children
            .iter()
            .filter(|node| node.name == "dup")
            .collect();
        assert!(
            duplicate_names.is_empty(),
            "컨테이너 중복은 이미지 안에서만 쓴다"
        );

        std::fs::remove_dir_all(path.parent().expect("parent")).ok();
    }

    #[test]
    fn sample_wz_uols_resolve_inside_across_and_outside() {
        let path = write_temp(WZ_FILE_NAME, &sample_wz_bytes());
        let package = WzPackage::open(&path).expect("합성 WZ 열기");

        let inside = package.resolve_uol("Mob.img/link", 16).expect("내부 UOL");
        assert_eq!(
            inside,
            crate::node::UolResolution::Found("Mob.img/dup".to_owned())
        );

        let cross = package
            .resolve_uol("Mob.img/toItem", 16)
            .expect("다른 이미지 UOL");
        assert!(
            matches!(cross, crate::node::UolResolution::Found(ref target) if target.ends_with("Item.img/dup"))
        );

        let escaped = package.resolve_uol("Mob.img/out", 16).expect("트리 밖 UOL");
        assert_eq!(escaped, crate::node::UolResolution::Escaped);

        std::fs::remove_dir_all(path.parent().expect("parent")).ok();
    }

    #[test]
    fn sample_ms_opens_and_contains_two_images() {
        let path = write_temp(MS_FILE_NAME, &sample_ms_bytes());
        let file = MsFile::open(&path).expect("합성 MS 열기");
        assert_eq!(file.header.version, crate::ms::MsVersion::V2);

        let first = file
            .root
            .find_path("Mob/0100000.img")
            .expect("0100000.img 노드");
        let image = file.open_image(first).expect("MS 이미지 열기");
        assert!(matches!(
            image.root.find_path("icon").map(|n| n.value.clone()),
            Some(WzValue::Canvas(_))
        ));

        std::fs::remove_dir_all(path.parent().expect("parent")).ok();
    }
}
