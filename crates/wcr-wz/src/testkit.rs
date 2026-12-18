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
/// 호출할 때마다 새로 만든다. 페이로드는 함수 안의 지역 값으로 두고 `Spec<'_>`가 빌려 간다
/// (예전에는 `&'static`을 받으려고 `Box::leak`을 썼다).
#[must_use]
pub fn sample_wz_bytes() -> Vec<u8> {
    let mob = build_mob_image();
    let item = build_item_image();
    let broken: &'static [u8] = b"this is not an img";

    let entries = vec![
        Spec::Image {
            name: "Mob.img",
            utf16_name: false,
            name_by_offset: false,
            payload: &mob,
        },
        Spec::Image {
            name: "Item.img",
            utf16_name: false,
            name_by_offset: true,
            payload: &item,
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
    let item = build_item_image();
    let entries: Vec<Spec<'_>> = (0..count)
        .map(|_| Spec::Image {
            name: "dup.img",
            utf16_name: false,
            name_by_offset: false,
            payload: &item,
        })
        .collect();
    build_pkg1(Some(95), KeyKind::Kms, &entries, WZ_COPYRIGHT)
}

/// 애니메이션 캡처(EXP-03) 테스트용 합성 WZ — `stand/0`, `stand/1` 두 프레임.
///
/// 각 프레임은 캔버스 + `origin`·`delay` 자식이다(실제 몹·NPC 동작 애니메이션 모양).
/// 프레임마다 픽셀이 다르고 지연은 100ms·250ms다.
#[must_use]
pub fn sample_animation_wz_bytes() -> Vec<u8> {
    const FRAME_0: [u8; 2 * 2 * 4] = [255, 0, 0, 255, 255, 0, 0, 255, 0, 0, 0, 0, 0, 0, 0, 0];
    const FRAME_1: [u8; 2 * 2 * 4] = [0, 0, 255, 255, 0, 0, 255, 255, 0, 0, 0, 0, 0, 0, 0, 0];
    let mut builder = ImgBuilder::new(KeyKind::Kms);
    builder.property(&[(
        "stand",
        ImgValue::Object(vec![
            (
                "0",
                ImgValue::Object(vec![
                    ("origin", ImgValue::Vector(1, 2)),
                    ("delay", ImgValue::Int(100)),
                    (
                        "canvas",
                        ImgValue::Canvas {
                            width: 2,
                            height: 2,
                            format: 2,
                            scale: 0,
                            pages: 0,
                            pixels: &FRAME_0,
                        },
                    ),
                ]),
            ),
            (
                "1",
                ImgValue::Object(vec![
                    ("origin", ImgValue::Vector(1, 2)),
                    ("delay", ImgValue::Int(250)),
                    (
                        "canvas",
                        ImgValue::Canvas {
                            width: 2,
                            height: 2,
                            format: 2,
                            scale: 0,
                            pages: 0,
                            pixels: &FRAME_1,
                        },
                    ),
                ]),
            ),
        ]),
    )]);
    let image = builder.finish();
    let entries = vec![Spec::Image {
        name: "0100100.img",
        utf16_name: false,
        name_by_offset: false,
        payload: &image,
    }];
    build_pkg1(Some(95), KeyKind::Kms, &entries, WZ_COPYRIGHT)
}

/// `Uol` 프레임과 `_inlink` 자리표시자 프레임이 섞인 애니메이션(EXP-03 검증용).
///
/// * `stand/0` — 2×2 캔버스(빨간색), delay 100.
/// * `stand/1` — `Uol "../stand/0"`, delay 250(같은 그림을 다시 보여 준다).
/// * `stand/2` — 1×1 자리표시자 + `_inlink "stand/0/canvas"`, delay 120.
#[must_use]
pub fn sample_uol_animation_wz_bytes() -> Vec<u8> {
    const FRAME_0: [u8; 2 * 2 * 4] = [255, 0, 0, 255, 255, 0, 0, 255, 0, 0, 0, 0, 0, 0, 0, 0];
    const PLACEHOLDER: [u8; 4] = [255, 0, 255, 255];
    let mut builder = ImgBuilder::new(KeyKind::Kms);
    builder.property(&[(
        "stand",
        ImgValue::Object(vec![
            (
                "0",
                ImgValue::Object(vec![
                    ("origin", ImgValue::Vector(1, 2)),
                    ("delay", ImgValue::Int(100)),
                    (
                        "canvas",
                        ImgValue::Canvas {
                            width: 2,
                            height: 2,
                            format: 2,
                            scale: 0,
                            pages: 0,
                            pixels: &FRAME_0,
                        },
                    ),
                ]),
            ),
            // 실제 WZ처럼 **프레임 노드 자체**가 UOL이다(이전 프레임을 다시 보여 준다).
            ("1", ImgValue::Uol("../stand/0")),
            (
                "2",
                ImgValue::Object(vec![
                    ("origin", ImgValue::Vector(1, 2)),
                    ("delay", ImgValue::Int(120)),
                    (
                        "canvas",
                        ImgValue::Canvas {
                            width: 1,
                            height: 1,
                            format: 2,
                            scale: 0,
                            pages: 0,
                            pixels: &PLACEHOLDER,
                        },
                    ),
                    ("_inlink", ImgValue::String("stand/0/canvas")),
                ]),
            ),
        ]),
    )]);
    let image = builder.finish();
    let entries = vec![Spec::Image {
        name: "0100100.img",
        utf16_name: false,
        name_by_offset: false,
        payload: &image,
    }];
    build_pkg1(Some(95), KeyKind::Kms, &entries, WZ_COPYRIGHT)
}

/// ANI-01/02/04 테스트용 합성 WZ — 프레임 애니메이션 두 벌과 멀티프레임 한 벌.
///
/// `ani.img`
/// * `base/0`(100ms, 빨강 2×2, origin (1,1)), `base/1`(200ms, 파랑 2×2, origin (1,1))
/// * `add/0`(100ms, 초록 1×1), `add/1`(100ms, 노랑 1×1)
/// * `ring/0`(delay 80: `nw` 2×1, `c` 1×1), `ring/1`(delay 40: `nw`, `c`) — 멀티프레임
#[must_use]
pub fn sample_animation_layers_wz_bytes() -> Vec<u8> {
    // ARGB8888은 실제로 BGRA 바이트 순서다(`texture::decode` 머리말).
    const RED: [u8; 2 * 2 * 4] = [0, 0, 255, 255, 0, 0, 255, 255, 0, 0, 0, 0, 0, 0, 0, 0];
    const BLUE: [u8; 2 * 2 * 4] = [255, 0, 0, 255, 255, 0, 0, 255, 0, 0, 0, 0, 0, 0, 0, 0];
    const GREEN: [u8; 4] = [0, 255, 0, 255];
    const YELLOW: [u8; 4] = [255, 255, 0, 255];
    const NW: [u8; 2 * 4] = [255, 0, 0, 255, 0, 255, 0, 255];
    const C: [u8; 4] = [0, 0, 255, 255];

    let frame = |delay: i32, pixels: &'static [u8], width: i32, height: i32, origin: (i32, i32)| {
        ImgValue::Object(vec![
            ("origin", ImgValue::Vector(origin.0, origin.1)),
            ("delay", ImgValue::Int(delay)),
            (
                "canvas",
                ImgValue::Canvas {
                    width,
                    height,
                    format: 2,
                    scale: 0,
                    pages: 0,
                    pixels,
                },
            ),
        ])
    };

    let mut builder = ImgBuilder::new(KeyKind::Kms);
    builder.property(&[
        (
            "base",
            ImgValue::Object(vec![
                ("0", frame(100, &RED, 2, 2, (1, 1))),
                ("1", frame(200, &BLUE, 2, 2, (1, 1))),
            ]),
        ),
        (
            "add",
            ImgValue::Object(vec![
                ("0", frame(100, &GREEN, 1, 1, (0, 0))),
                ("1", frame(100, &YELLOW, 1, 1, (0, 0))),
            ]),
        ),
        (
            "ring",
            ImgValue::Object(vec![
                (
                    "0",
                    ImgValue::Object(vec![
                        ("delay", ImgValue::Int(80)),
                        ("nw", frame(0, &NW, 2, 1, (0, 0))),
                        ("c", frame(0, &C, 1, 1, (0, 0))),
                    ]),
                ),
                (
                    "1",
                    ImgValue::Object(vec![
                        ("delay", ImgValue::Int(40)),
                        ("nw", frame(0, &NW, 2, 1, (0, 0))),
                        ("c", frame(0, &C, 1, 1, (0, 0))),
                    ]),
                ),
            ]),
        ),
    ]);
    let image = builder.finish();
    let entries = vec![Spec::Image {
        name: "ani.img",
        utf16_name: false,
        name_by_offset: false,
        payload: &image,
    }];
    build_pkg1(Some(95), KeyKind::Kms, &entries, WZ_COPYRIGHT)
}

/// 링크가 실제 그림으로 바뀐 두 벌 `(신버전, 구버전)` — CMP-02 링크 해석 검증용.
///
/// 두 벌 모두 `0100.img/info/iconRaw`와 `0101.img/info/iconRaw`가 **같은 픽셀**을 든다.
/// * 신버전: `0100.img/info/icon`은 1×1 자리표시자 + `_outlink = "0101.img/info/iconRaw"`.
/// * 구버전: `0100.img/info/icon`은 그 그림을 **직접** 든 2×2 캔버스(링크가 그림으로 바뀐 상태).
///
/// 원본 `WzFileComparer`는 링크를 따라가 실제 그림을 비교하므로 두 벌의 `info/icon`은
/// 차이가 아니다(링크 유무만 다르다).
#[must_use]
pub fn sample_outlink_vs_canvas_pair_bytes() -> (Vec<u8>, Vec<u8>) {
    const ICON: [u8; 2 * 2 * 4] = [
        255, 0, 0, 255, 0, 255, 0, 255, 0, 0, 255, 255, 255, 255, 255, 255,
    ];
    let canvas = |width: i32, pixels: &'static [u8; 16]| ImgValue::Canvas {
        width,
        height: 2,
        format: 2,
        scale: 0,
        pages: 0,
        pixels,
    };

    let link_target = {
        let mut builder = ImgBuilder::new(KeyKind::Kms);
        builder.property(&[(
            "info",
            ImgValue::Object(vec![("iconRaw", canvas(2, &ICON))]),
        )]);
        builder.finish()
    };
    let linked = {
        let mut builder = ImgBuilder::new(KeyKind::Kms);
        builder.property(&[(
            "info",
            ImgValue::Object(vec![
                ("iconRaw", canvas(2, &ICON)),
                (
                    "icon",
                    ImgValue::CanvasWithChildren {
                        width: 1,
                        height: 1,
                        format: 2,
                        scale: 0,
                        pages: 0,
                        pixels: &PLACEHOLDER_PIXELS,
                        children: vec![("_outlink", ImgValue::String("0101.img/info/iconRaw"))],
                    },
                ),
            ]),
        )]);
        builder.finish()
    };
    let inline = {
        let mut builder = ImgBuilder::new(KeyKind::Kms);
        builder.property(&[(
            "info",
            ImgValue::Object(vec![
                ("iconRaw", canvas(2, &ICON)),
                ("icon", canvas(2, &ICON)),
            ]),
        )]);
        builder.finish()
    };

    let new_entries = vec![
        Spec::Image {
            name: "0100.img",
            utf16_name: false,
            name_by_offset: false,
            payload: &linked,
        },
        Spec::Image {
            name: "0101.img",
            utf16_name: false,
            name_by_offset: false,
            payload: &link_target,
        },
    ];
    let old_entries = vec![
        Spec::Image {
            name: "0100.img",
            utf16_name: false,
            name_by_offset: false,
            payload: &inline,
        },
        Spec::Image {
            name: "0101.img",
            utf16_name: false,
            name_by_offset: false,
            payload: &link_target,
        },
    ];
    (
        build_pkg1(Some(95), KeyKind::Kms, &new_entries, WZ_COPYRIGHT),
        build_pkg1(Some(95), KeyKind::Kms, &old_entries, WZ_COPYRIGHT),
    )
}

/// 비교(CMP-01~03) 테스트용 두 벌 `(신버전, 구버전)`.
///
/// 같은 뼈대에 다음 차이를 심는다.
/// * `Mob.img` — 값 변경(`info/level` 3→4), 문자열 변경, **중복 이름**(`dup`)이 하나 늘어남.
/// * `Icon.img` — 같은 크기·같은 데이터 길이지만 **픽셀이 다른** 캔버스(Pixel 모드에서만 잡힌다).
/// * 신버전에만 `Added.img`(추가), 구버전에만 `Removed.img`(제거).
#[must_use]
pub fn sample_compare_pair_bytes() -> (Vec<u8>, Vec<u8>) {
    const ICON_OLD: [u8; 2 * 2 * 4] = [1, 2, 3, 255, 4, 5, 6, 255, 7, 8, 9, 255, 10, 11, 12, 255];
    const ICON_NEW: [u8; 2 * 2 * 4] = [9, 2, 3, 255, 4, 5, 6, 255, 7, 8, 9, 255, 10, 11, 12, 255];

    let build_mob = |level: i32, name: &str, extra_dup: bool| {
        let mut builder = ImgBuilder::new(KeyKind::Kms);
        let mut properties = vec![
            ("dup", ImgValue::Int(1)),
            ("name", ImgValue::String(name)),
            (
                "info",
                ImgValue::Object(vec![("level", ImgValue::Int(level))]),
            ),
        ];
        if extra_dup {
            properties.push(("dup", ImgValue::Int(2)));
        }
        builder.property(&properties);
        builder.finish()
    };
    let build_icon = |pixels: &'static [u8; 16]| {
        let mut builder = ImgBuilder::new(KeyKind::Kms);
        builder.property(&[(
            "icon",
            ImgValue::Canvas {
                width: 2,
                height: 2,
                format: 2,
                scale: 0,
                pages: 0,
                pixels,
            },
        )]);
        builder.finish()
    };
    let added = {
        let mut builder = ImgBuilder::new(KeyKind::Kms);
        builder.property(&[("value", ImgValue::Int(7))]);
        builder.finish()
    };
    let removed = {
        let mut builder = ImgBuilder::new(KeyKind::Kms);
        builder.property(&[("value", ImgValue::Int(8))]);
        builder.finish()
    };

    let mob_new = build_mob(4, "달팽이(신)", true);
    let mob_old = build_mob(3, "달팽이(구)", false);
    let icon_new = build_icon(&ICON_NEW);
    let icon_old = build_icon(&ICON_OLD);

    let new_entries = vec![
        Spec::Image {
            name: "Mob.img",
            utf16_name: false,
            name_by_offset: false,
            payload: &mob_new,
        },
        Spec::Image {
            name: "Icon.img",
            utf16_name: false,
            name_by_offset: false,
            payload: &icon_new,
        },
        Spec::Image {
            name: "Added.img",
            utf16_name: false,
            name_by_offset: false,
            payload: &added,
        },
    ];
    let old_entries = vec![
        Spec::Image {
            name: "Mob.img",
            utf16_name: false,
            name_by_offset: false,
            payload: &mob_old,
        },
        Spec::Image {
            name: "Icon.img",
            utf16_name: false,
            name_by_offset: false,
            payload: &icon_old,
        },
        Spec::Image {
            name: "Removed.img",
            utf16_name: false,
            name_by_offset: false,
            payload: &removed,
        },
    ];
    (
        build_pkg1(Some(95), KeyKind::Kms, &new_entries, WZ_COPYRIGHT),
        build_pkg1(Some(95), KeyKind::Kms, &old_entries, WZ_COPYRIGHT),
    )
}

/// CharaSim UI 테스트용 합성 장비 WZ(PKG1/KMS) 바이트.
///
/// `01002000.img` 하나에 `info`(요구치·스탯·tuc)와 `iconRaw` 캔버스가 있다. 옆에
/// [`sample_string_eqp_wz_bytes`]를 `String.wz`로 두면 이름이 "빨간 모자"로 나온다.
#[must_use]
pub fn sample_gear_wz_bytes() -> Vec<u8> {
    let image = build_gear_image();
    let icon_only = build_gear_icon_only_image();
    let outlink = build_gear_outlink_image();
    let inlink = build_gear_inlink_image();
    let entries = vec![
        Spec::Image {
            name: "01002000.img",
            utf16_name: false,
            name_by_offset: false,
            payload: &image,
        },
        Spec::Image {
            name: "01002001.img",
            utf16_name: false,
            name_by_offset: false,
            payload: &icon_only,
        },
        Spec::Image {
            name: "01002002.img",
            utf16_name: false,
            name_by_offset: false,
            payload: &outlink,
        },
        Spec::Image {
            name: "01002003.img",
            utf16_name: false,
            name_by_offset: false,
            payload: &inlink,
        },
    ];
    build_pkg1(Some(95), KeyKind::Kms, &entries, WZ_COPYRIGHT)
}

/// CharaSim UI 테스트용 합성 `String.wz`(Eqp.img) 바이트.
#[must_use]
pub fn sample_string_eqp_wz_bytes() -> Vec<u8> {
    let image = build_eqp_string_image();
    let entries = vec![Spec::Image {
        name: "Eqp.img",
        utf16_name: false,
        name_by_offset: false,
        payload: &image,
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

/// EasyComparer 테스트용 **두 버전** 장비 WZ — 같은 분류의 장비 두 개.
///
/// * `01002000.img` — `incSTR 3`, `incPAD 7`, `tuc 7`
/// * `01002010.img` — `incSTR 5`, `incPAD 9`, `tuc 6` (같은 ID 대역·다른 수치)
///
/// 한 문서 안에서 A/B를 골라 차이를 만들 수 있다(EasyComparer UI 테스트).
#[must_use]
pub fn sample_gear_pair_wz_bytes() -> Vec<u8> {
    let old = build_gear_stats_image(3, 7, 7);
    let new = build_gear_stats_image(5, 9, 6);
    let entries = vec![
        Spec::Image {
            name: "01002000.img",
            utf16_name: false,
            name_by_offset: false,
            payload: &old,
        },
        Spec::Image {
            name: "01002010.img",
            utf16_name: false,
            name_by_offset: false,
            payload: &new,
        },
    ];
    build_pkg1(Some(95), KeyKind::Kms, &entries, WZ_COPYRIGHT)
}

fn build_gear_stats_image(inc_str: i32, inc_pad: i32, tuc: i32) -> Vec<u8> {
    let mut builder = ImgBuilder::new(KeyKind::Kms);
    builder.property(&[
        (
            "info",
            ImgValue::Object(vec![
                ("reqLevel", ImgValue::Int(10)),
                ("reqSTR", ImgValue::Int(20)),
                ("incSTR", ImgValue::Int(inc_str)),
                ("incPAD", ImgValue::Int(inc_pad)),
                ("tuc", ImgValue::Int(tuc)),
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

/// `Canvas#Video` 노드가 든 WZ(WZ-09).
///
/// ```text
/// Video.wz
///   Effect.img
///     clip    Canvas#Video — VP90 64×48, 알파 + 프레임별 지연 3프레임(120/80/100ms)
///     broken  Canvas#Video — 서명이 `MCV0`이 아닌 블록(헤더 오류 표시 검증용)
/// ```
#[must_use]
pub fn sample_video_wz_bytes() -> Vec<u8> {
    let mcv = crate::fixture_video::sample_mcv_bytes();
    let mut broken = mcv.clone();
    broken[..4].copy_from_slice(b"XCV0");
    let mut builder = ImgBuilder::new(KeyKind::Kms);
    builder.property(&[
        ("clip", ImgValue::Video(&mcv)),
        ("broken", ImgValue::Video(&broken)),
    ]);
    let image = builder.finish();
    let entries = vec![Spec::Image {
        name: "Effect.img",
        utf16_name: false,
        name_by_offset: false,
        payload: &image,
    }];
    build_pkg1(Some(95), KeyKind::Kms, &entries, WZ_COPYRIGHT)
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

/// 같은 이미지 안 `info/iconRaw`를 `_inlink`로 가리키는 장비 이미지.
///
/// `_inlink`는 `_outlink`와 달리 **이미지 안 경로**다(원본 `Wz_NodeExtension2`).
fn build_gear_inlink_image() -> Vec<u8> {
    let mut builder = ImgBuilder::new(KeyKind::Kms);
    builder.property(&[(
        "info",
        ImgValue::Object(vec![
            ("reqLevel", ImgValue::Int(10)),
            (
                "icon",
                ImgValue::CanvasWithChildren {
                    width: 1,
                    height: 1,
                    format: 2,
                    scale: 0,
                    pages: 0,
                    pixels: &PLACEHOLDER_PIXELS,
                    children: vec![("_inlink", ImgValue::String("info/iconRaw"))],
                },
            ),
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
    let image = builder.finish();
    let entries = vec![Spec::Image {
        name: "01002002.img",
        utf16_name: false,
        name_by_offset: false,
        payload: &image,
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
    let image = build_category_item_image();
    let entries = vec![Spec::Image {
        name: "0200.img",
        utf16_name: false,
        name_by_offset: false,
        payload: &image,
    }];
    build_pkg1(Some(95), KeyKind::Kms, &entries, WZ_COPYRIGHT)
}

/// CharaSim UI 테스트용 합성 `String.wz`(Consume.img) 바이트.
#[must_use]
pub fn sample_string_item_wz_bytes() -> Vec<u8> {
    let image = build_consume_string_image();
    let entries = vec![Spec::Image {
        name: "Consume.img",
        utf16_name: false,
        name_by_offset: false,
        payload: &image,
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
    let names: Vec<String> = (0..entries)
        .map(|index| (100_000 + index).to_string())
        .collect();
    let mut children: Vec<(&str, ImgValue<'_>)> = Vec::with_capacity(entries);
    for name in &names {
        children.push((
            name.as_str(),
            ImgValue::Object(vec![
                ("name", ImgValue::String("달팽이")),
                ("desc", ImgValue::String("작은 달팽이")),
            ]),
        ));
    }
    builder.property(&children);
    let image = builder.finish();
    let eqp = build_eqp_string_image();
    let entries = vec![
        Spec::Image {
            name: "Mob.img",
            utf16_name: false,
            name_by_offset: false,
            payload: &image,
        },
        Spec::Image {
            name: "Eqp.img",
            utf16_name: false,
            name_by_offset: false,
            payload: &eqp,
        },
    ];
    build_pkg1(Some(95), KeyKind::Kms, &entries, WZ_COPYRIGHT)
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
    let image = build_mob_tooltip_image();
    let entries = vec![Spec::Image {
        name: "0100100.img",
        utf16_name: false,
        name_by_offset: false,
        payload: &image,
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

/// `info/link`가 있는 몹 픽스처 — 그림은 **연결된 몹**에만 있다.
///
/// * `0100100.img` — `info/level 10`, `info/link 0100200`, 그림 없음
/// * `0100200.img` — `info/level 12`, `stand/0` 캔버스
///
/// 원본 `Mob.CreateFromNode`는 `link`의 그림을 쓰므로 카드에 그림이 나와야 한다.
#[must_use]
pub fn sample_mob_link_wz_bytes() -> Vec<u8> {
    let link_only = build_mob_link_only_image();
    let target = build_mob_tooltip_image();
    let entries = vec![
        Spec::Image {
            name: "0100100.img",
            utf16_name: false,
            name_by_offset: false,
            payload: &link_only,
        },
        Spec::Image {
            name: "0100200.img",
            utf16_name: false,
            name_by_offset: false,
            payload: &target,
        },
    ];
    build_pkg1(Some(95), KeyKind::Kms, &entries, WZ_COPYRIGHT)
}

fn build_mob_link_only_image() -> Vec<u8> {
    let mut builder = ImgBuilder::new(KeyKind::Kms);
    builder.property(&[(
        "info",
        ImgValue::Object(vec![
            ("level", ImgValue::Int(10)),
            ("maxHP", ImgValue::Int(100)),
            ("link", ImgValue::Int(100200)),
        ]),
    )]);
    builder.finish()
}

/// CharaSim Slice 2 NPC WZ — 실제 `Npc.wz` 모양(`Npc/0200000.img`)이다.
#[must_use]
pub fn sample_npc_wz_bytes() -> Vec<u8> {
    let image = build_npc_tooltip_image();
    let entries = vec![Spec::Image {
        name: "0200000.img",
        utf16_name: false,
        name_by_offset: false,
        payload: &image,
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
    let image = build_skill_tooltip_image();
    let entries = vec![Spec::Image {
        name: "100.img",
        utf16_name: false,
        name_by_offset: false,
        payload: &image,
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

/// 교차 스킬 참조(`#[스킬ID]속성`) 픽스처 — `Skill/100.img`에 두 스킬.
///
/// * `1001002` — `common/x = 5` (참조 대상)
/// * `1001003` — 참조하는 스킬(문자열 요약문이 `#[1001002]x`를 쓴다)
#[must_use]
pub fn sample_skill_cross_wz_bytes() -> Vec<u8> {
    let mut builder = ImgBuilder::new(KeyKind::Kms);
    builder.property(&[
        (
            "skill",
            ImgValue::Object(vec![
                (
                    "1001002",
                    ImgValue::Object(vec![
                        (
                            "common",
                            ImgValue::Object(vec![
                                ("maxLevel", ImgValue::Int(10)),
                                ("x", ImgValue::Int(5)),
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
                ),
                (
                    "1001003",
                    ImgValue::Object(vec![
                        (
                            "common",
                            ImgValue::Object(vec![("maxLevel", ImgValue::Int(10))]),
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
                ),
            ]),
        ),
        ("type", ImgValue::Int(1)),
    ]);
    let image = builder.finish();
    let entries = vec![Spec::Image {
        name: "100.img",
        utf16_name: false,
        name_by_offset: false,
        payload: &image,
    }];
    build_pkg1(Some(95), KeyKind::Kms, &entries, WZ_COPYRIGHT)
}

/// 교차 스킬 참조의 **레벨 의미** 픽스처 — `Skill/100.img`에 두 스킬.
///
/// * `1001002` — `common/x = 5`, `level/10/x = 32` (참조 대상)
/// * `1001003` — `common/x = 2`, `level/10/x = 7`, 요약문이 `#[1001002]x`(남)와
///   `#[1001003]x`(자기 참조)를 쓴다
///
/// 원본 `SkillPropertyResolver.TryResolve`는 **다른 스킬** 참조를 그 스킬의 마스터 레벨
/// (`target.GetCommon(target.MaxLevel)`)로 계산하고, **자기** 참조만 지금 레벨을 쓴다.
/// 이 픽스처는 두 값이 갈리도록(참조 대상 레벨 1 = 5 vs 마스터 32) 만들었다.
#[must_use]
pub fn sample_skill_cross_levels_wz_bytes() -> Vec<u8> {
    let mut builder = ImgBuilder::new(KeyKind::Kms);
    builder.property(&[
        (
            "skill",
            ImgValue::Object(vec![
                (
                    "1001002",
                    ImgValue::Object(vec![
                        (
                            "common",
                            ImgValue::Object(vec![
                                ("maxLevel", ImgValue::Int(10)),
                                ("x", ImgValue::Int(5)),
                            ]),
                        ),
                        (
                            "level",
                            ImgValue::Object(vec![
                                ("1", ImgValue::Object(vec![("x", ImgValue::Int(5))])),
                                ("2", ImgValue::Object(vec![("x", ImgValue::Int(5))])),
                                ("3", ImgValue::Object(vec![("x", ImgValue::Int(5))])),
                                ("4", ImgValue::Object(vec![("x", ImgValue::Int(5))])),
                                ("5", ImgValue::Object(vec![("x", ImgValue::Int(5))])),
                                ("6", ImgValue::Object(vec![("x", ImgValue::Int(5))])),
                                ("7", ImgValue::Object(vec![("x", ImgValue::Int(5))])),
                                ("8", ImgValue::Object(vec![("x", ImgValue::Int(5))])),
                                ("9", ImgValue::Object(vec![("x", ImgValue::Int(5))])),
                                ("10", ImgValue::Object(vec![("x", ImgValue::Int(32))])),
                            ]),
                        ),
                    ]),
                ),
                (
                    "1001003",
                    ImgValue::Object(vec![
                        (
                            "common",
                            ImgValue::Object(vec![
                                ("maxLevel", ImgValue::Int(10)),
                                ("x", ImgValue::Int(2)),
                            ]),
                        ),
                        (
                            "level",
                            ImgValue::Object(vec![
                                ("1", ImgValue::Object(vec![("x", ImgValue::Int(2))])),
                                ("2", ImgValue::Object(vec![("x", ImgValue::Int(2))])),
                                ("3", ImgValue::Object(vec![("x", ImgValue::Int(2))])),
                                ("4", ImgValue::Object(vec![("x", ImgValue::Int(2))])),
                                ("5", ImgValue::Object(vec![("x", ImgValue::Int(2))])),
                                ("6", ImgValue::Object(vec![("x", ImgValue::Int(2))])),
                                ("7", ImgValue::Object(vec![("x", ImgValue::Int(2))])),
                                ("8", ImgValue::Object(vec![("x", ImgValue::Int(2))])),
                                ("9", ImgValue::Object(vec![("x", ImgValue::Int(2))])),
                                ("10", ImgValue::Object(vec![("x", ImgValue::Int(7))])),
                            ]),
                        ),
                    ]),
                ),
            ]),
        ),
        ("type", ImgValue::Int(1)),
    ]);
    let image = builder.finish();
    let entries = vec![Spec::Image {
        name: "100.img",
        utf16_name: false,
        name_by_offset: false,
        payload: &image,
    }];
    build_pkg1(Some(95), KeyKind::Kms, &entries, WZ_COPYRIGHT)
}

/// [`sample_skill_cross_levels_wz_bytes`]의 `String.wz` — `Skill.img` 두 항목.
#[must_use]
pub fn sample_string_skill_cross_levels_wz_bytes() -> Vec<u8> {
    let mut builder = ImgBuilder::new(KeyKind::Kms);
    builder.property(&[
        (
            "1001002",
            ImgValue::Object(vec![("name", ImgValue::String("기준 스킬"))]),
        ),
        (
            "1001003",
            ImgValue::Object(vec![
                ("name", ImgValue::String("참조 스킬")),
                (
                    "h",
                    ImgValue::String("남 #[1001002]x / 자기 #[1001003]x 증가"),
                ),
            ]),
        ),
    ]);
    let image = builder.finish();
    let entries = vec![Spec::Image {
        name: "Skill.img",
        utf16_name: false,
        name_by_offset: false,
        payload: &image,
    }];
    build_pkg1(Some(95), KeyKind::Kms, &entries, WZ_COPYRIGHT)
}

/// [`sample_skill_cross_wz_bytes`]의 `String.wz` — `Skill.img` 두 항목.
#[must_use]
pub fn sample_string_skill_cross_wz_bytes() -> Vec<u8> {
    let mut builder = ImgBuilder::new(KeyKind::Kms);
    builder.property(&[
        (
            "1001002",
            ImgValue::Object(vec![
                ("name", ImgValue::String("기준 스킬")),
                ("h", ImgValue::String("값 #x")),
            ]),
        ),
        (
            "1001003",
            ImgValue::Object(vec![
                ("name", ImgValue::String("참조 스킬")),
                ("h", ImgValue::String("공격력 #[1001002]x 증가")),
            ]),
        ),
    ]);
    let image = builder.finish();
    let entries = vec![Spec::Image {
        name: "Skill.img",
        utf16_name: false,
        name_by_offset: false,
        payload: &image,
    }];
    build_pkg1(Some(95), KeyKind::Kms, &entries, WZ_COPYRIGHT)
}

/// CharaSim Slice 2 세트 WZ — 실제 모양(`Etc.wz`의 `SetItemInfo.img`)이다.
#[must_use]
pub fn sample_setitem_wz_bytes() -> Vec<u8> {
    let image = build_setitem_image();
    let entries = vec![Spec::Image {
        name: "SetItemInfo.img",
        utf16_name: false,
        name_by_offset: false,
        payload: &image,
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
    let mob = build_mob_string_image();
    let npc = build_npc_string_image();
    let skill = build_skill_string_image();
    let entries = vec![
        Spec::Image {
            name: "Mob.img",
            utf16_name: false,
            name_by_offset: false,
            payload: &mob,
        },
        Spec::Image {
            name: "Npc.img",
            utf16_name: false,
            name_by_offset: false,
            payload: &npc,
        },
        Spec::Image {
            name: "Skill.img",
            utf16_name: false,
            name_by_offset: false,
            payload: &skill,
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
    let image = builder.finish();
    let entries = vec![Spec::Image {
        name: "ItemOption.img",
        utf16_name: false,
        name_by_offset: false,
        payload: &image,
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

// ---------------------------------------------------------------------------
// MapRender(MAP-02/03) 픽스처 — 맵 이미지 + 배경/타일/오브젝트/미니맵 캔버스
// ---------------------------------------------------------------------------

/// 맵 픽스처의 배경 캔버스(16×12, 불투명 파랑).
const MAP_BACK_PIXELS: [u8; 16 * 12 * 4] = solid_16x12([32, 64, 200, 255]);
/// 맵 픽스처의 타일 0 캔버스(10×10, 초록).
const MAP_TILE_0_PIXELS: [u8; 10 * 10 * 4] = solid_10x10([40, 200, 60, 255]);
/// 맵 픽스처의 타일 1 캔버스(10×10, 밝은 초록).
const MAP_TILE_1_PIXELS: [u8; 10 * 10 * 4] = solid_10x10([140, 240, 90, 255]);
/// 맵 픽스처의 오브젝트 캔버스(6×6, 노랑).
const MAP_OBJ_PIXELS: [u8; 6 * 6 * 4] = solid_6x6([250, 210, 40, 255]);
/// 맵 픽스처의 미니맵 캔버스(24×12, 자주).
const MAP_MINIMAP_PIXELS: [u8; 24 * 12 * 4] = solid_24x12([160, 40, 180, 255]);
/// `_outlink` 자리표식(1×1, 투명).
const MAP_PLACEHOLDER_PIXELS: [u8; 4] = [0, 0, 0, 0];

/// 컴파일 시점에 16×12 단색 픽셀을 만든다.
const fn solid_16x12(rgba: [u8; 4]) -> [u8; 16 * 12 * 4] {
    let mut pixels = [0_u8; 16 * 12 * 4];
    let mut index = 0;
    while index < 16 * 12 {
        // WZ `ARGB8888`(format 2)은 파일에 **BGRA** 순서로 저장한다.
        pixels[index * 4] = rgba[2];
        pixels[index * 4 + 1] = rgba[1];
        pixels[index * 4 + 2] = rgba[0];
        pixels[index * 4 + 3] = rgba[3];
        index += 1;
    }
    pixels
}

/// 컴파일 시점에 10×10 단색 픽셀을 만든다.
const fn solid_10x10(rgba: [u8; 4]) -> [u8; 10 * 10 * 4] {
    let mut pixels = [0_u8; 10 * 10 * 4];
    let mut index = 0;
    while index < 10 * 10 {
        // WZ `ARGB8888`(format 2)은 파일에 **BGRA** 순서로 저장한다.
        pixels[index * 4] = rgba[2];
        pixels[index * 4 + 1] = rgba[1];
        pixels[index * 4 + 2] = rgba[0];
        pixels[index * 4 + 3] = rgba[3];
        index += 1;
    }
    pixels
}

/// 컴파일 시점에 6×6 단색 픽셀을 만든다.
const fn solid_6x6(rgba: [u8; 4]) -> [u8; 6 * 6 * 4] {
    let mut pixels = [0_u8; 6 * 6 * 4];
    let mut index = 0;
    while index < 6 * 6 {
        // WZ `ARGB8888`(format 2)은 파일에 **BGRA** 순서로 저장한다.
        pixels[index * 4] = rgba[2];
        pixels[index * 4 + 1] = rgba[1];
        pixels[index * 4 + 2] = rgba[0];
        pixels[index * 4 + 3] = rgba[3];
        index += 1;
    }
    pixels
}

/// 컴파일 시점에 24×12 단색 픽셀을 만든다.
const fn solid_24x12(rgba: [u8; 4]) -> [u8; 24 * 12 * 4] {
    let mut pixels = [0_u8; 24 * 12 * 4];
    let mut index = 0;
    while index < 24 * 12 {
        // WZ `ARGB8888`(format 2)은 파일에 **BGRA** 순서로 저장한다.
        pixels[index * 4] = rgba[2];
        pixels[index * 4 + 1] = rgba[1];
        pixels[index * 4 + 2] = rgba[0];
        pixels[index * 4 + 3] = rgba[3];
        index += 1;
    }
    pixels
}

/// MapRender UI 테스트용 합성 `Map.wz`(PKG1/KMS) 바이트.
///
/// 실제 배포본과 같은 모양이다:
///
/// ```text
/// Map/Map1/100000000.img        info · miniMap · back · 0(tile/obj) · 7 · foothold · life · portal · ladderRope
/// Map/Map1/_Canvas/100000000.img  miniMap/canvas (24×12)
/// Back/bgA.img/back/0           1×1 자리표식 + _outlink
/// Back/_Canvas/bgA.img/back/0   16×12 실제 캔버스
/// Tile/tsA.img/bsc/0,1          10×10 초록
/// Obj/objA.img/a/b/c            6×6 노랑
/// ```
#[must_use]
pub fn sample_map_wz_bytes() -> Vec<u8> {
    let map = build_map_image();
    let map_canvas = build_map_canvas_image();
    let back = build_map_back_image();
    let back_canvas = build_map_back_canvas_image();
    let tile = build_map_tile_image();
    let obj = build_map_obj_image();

    let entries = vec![
        Spec::Dir {
            name: "Map",
            children: vec![Spec::Dir {
                name: "Map1",
                children: vec![
                    Spec::Image {
                        name: "100000000.img",
                        utf16_name: false,
                        name_by_offset: false,
                        payload: &map,
                    },
                    Spec::Dir {
                        name: "_Canvas",
                        children: vec![Spec::Image {
                            name: "100000000.img",
                            utf16_name: false,
                            name_by_offset: false,
                            payload: &map_canvas,
                        }],
                    },
                ],
            }],
        },
        Spec::Dir {
            name: "Back",
            children: vec![
                Spec::Image {
                    name: "bgA.img",
                    utf16_name: false,
                    name_by_offset: false,
                    payload: &back,
                },
                Spec::Dir {
                    name: "_Canvas",
                    children: vec![Spec::Image {
                        name: "bgA.img",
                        utf16_name: false,
                        name_by_offset: false,
                        payload: &back_canvas,
                    }],
                },
            ],
        },
        Spec::Dir {
            name: "Tile",
            children: vec![Spec::Image {
                name: "tsA.img",
                utf16_name: false,
                name_by_offset: false,
                payload: &tile,
            }],
        },
        Spec::Dir {
            name: "Obj",
            children: vec![Spec::Image {
                name: "objA.img",
                utf16_name: false,
                name_by_offset: false,
                payload: &obj,
            }],
        },
    ];
    build_pkg1(Some(95), KeyKind::Kms, &entries, WZ_COPYRIGHT)
}

/// 맵 그룹 폴더(`DATA/Map/Map/Map1`)를 연 것과 같은 모양의 합성 WZ 바이트.
///
/// 루트에 맵 이미지가 바로 있고, 그중 하나가 `info/link`로 다른 맵을 가리킨다. 문서를 깊은
/// 폴더로 열었을 때 링크를 찾아가는지(`MapData::linked_image_candidates`)를 검증한다.
///
/// ```text
/// 100020501.img   info/link = 100020500 (껍데기)
/// 100020500.img   info(VR) · foothold · portal (진짜 맵)
/// ```
#[must_use]
pub fn sample_link_map_group_bytes() -> Vec<u8> {
    let shell = build_link_shell_image();
    let target = build_link_target_image();
    let entries = vec![
        Spec::Image {
            name: "100020501.img",
            utf16_name: false,
            name_by_offset: false,
            payload: &shell,
        },
        Spec::Image {
            name: "100020500.img",
            utf16_name: false,
            name_by_offset: false,
            payload: &target,
        },
    ];
    build_pkg1(Some(95), KeyKind::Kms, &entries, WZ_COPYRIGHT)
}

fn build_link_shell_image() -> Vec<u8> {
    let mut builder = ImgBuilder::new(KeyKind::Kms);
    builder.property(&[(
        "info",
        ImgValue::Object(vec![("link", ImgValue::Int(100_020_500))]),
    )]);
    builder.finish()
}

fn build_link_target_image() -> Vec<u8> {
    let mut builder = ImgBuilder::new(KeyKind::Kms);
    builder.property(&[
        (
            "info",
            ImgValue::Object(vec![
                ("VRLeft", ImgValue::Int(0)),
                ("VRTop", ImgValue::Int(0)),
                ("VRRight", ImgValue::Int(40)),
                ("VRBottom", ImgValue::Int(30)),
            ]),
        ),
        // 미니맵 canvas는 같은 이미지 안 `_inlink`다 — 링크 대상을 그릴 때 기준 이미지가
        // 링크 맵으로 바뀌지 않으면 해석에 실패한다.
        (
            "miniMap",
            ImgValue::Object(vec![
                ("width", ImgValue::Int(40)),
                ("height", ImgValue::Int(30)),
                ("centerX", ImgValue::Int(0)),
                ("centerY", ImgValue::Int(0)),
                ("mag", ImgValue::Int(1)),
                (
                    "canvas",
                    ImgValue::CanvasWithChildren {
                        width: 1,
                        height: 1,
                        format: 2,
                        scale: 0,
                        pages: 0,
                        pixels: &MAP_PLACEHOLDER_PIXELS,
                        children: vec![("_inlink", ImgValue::String("miniMap/canvasData"))],
                    },
                ),
                (
                    "canvasData",
                    ImgValue::Canvas {
                        width: 24,
                        height: 12,
                        format: 2,
                        scale: 0,
                        pages: 0,
                        pixels: &MAP_MINIMAP_PIXELS,
                    },
                ),
            ]),
        ),
        (
            "foothold",
            ImgValue::Object(vec![(
                "0",
                ImgValue::Object(vec![(
                    "0",
                    ImgValue::Object(vec![(
                        "1",
                        ImgValue::Object(vec![
                            ("x1", ImgValue::Int(0)),
                            ("y1", ImgValue::Int(20)),
                            ("x2", ImgValue::Int(40)),
                            ("y2", ImgValue::Int(20)),
                        ]),
                    )]),
                )]),
            )]),
        ),
        (
            "portal",
            ImgValue::Object(vec![(
                "0",
                ImgValue::Object(vec![
                    ("pn", ImgValue::String("sp")),
                    ("pt", ImgValue::Int(0)),
                    ("x", ImgValue::Int(5)),
                    ("y", ImgValue::Int(5)),
                ]),
            )]),
        ),
    ]);
    builder.finish()
}

fn build_map_image() -> Vec<u8> {
    let mut builder = ImgBuilder::new(KeyKind::Kms);
    builder.property(&[
        (
            "info",
            ImgValue::Object(vec![
                ("VRLeft", ImgValue::Int(0)),
                ("VRTop", ImgValue::Int(0)),
                ("VRRight", ImgValue::Int(80)),
                ("VRBottom", ImgValue::Int(60)),
                ("bgm", ImgValue::String("Bgm00/GoPicnic")),
                ("town", ImgValue::Int(1)),
                ("mapMark", ImgValue::String("henesys")),
                ("fieldLimit", ImgValue::Int(0)),
            ]),
        ),
        (
            "miniMap",
            ImgValue::Object(vec![
                ("width", ImgValue::Int(24)),
                ("height", ImgValue::Int(12)),
                ("centerX", ImgValue::Int(0)),
                ("centerY", ImgValue::Int(0)),
                ("mag", ImgValue::Int(2)),
                (
                    "canvas",
                    ImgValue::CanvasWithChildren {
                        width: 1,
                        height: 1,
                        format: 2,
                        scale: 0,
                        pages: 0,
                        pixels: &MAP_PLACEHOLDER_PIXELS,
                        children: vec![(
                            "_outlink",
                            ImgValue::String("Map/Map/Map1/_Canvas/100000000.img/miniMap/canvas"),
                        )],
                    },
                ),
            ]),
        ),
        (
            "back",
            ImgValue::Object(vec![(
                "0",
                ImgValue::Object(vec![
                    ("bS", ImgValue::String("bgA")),
                    ("no", ImgValue::Int(0)),
                    ("ani", ImgValue::Int(0)),
                    ("x", ImgValue::Int(0)),
                    ("y", ImgValue::Int(0)),
                    ("rx", ImgValue::Int(-100)),
                    ("ry", ImgValue::Int(-100)),
                    ("cx", ImgValue::Int(0)),
                    ("cy", ImgValue::Int(0)),
                    ("type", ImgValue::Int(0)),
                    ("a", ImgValue::Int(255)),
                    ("front", ImgValue::Int(0)),
                ]),
            )]),
        ),
        (
            "0",
            ImgValue::Object(vec![
                (
                    "info",
                    ImgValue::Object(vec![("tS", ImgValue::String("tsA"))]),
                ),
                (
                    "tile",
                    ImgValue::Object(vec![
                        (
                            "0",
                            ImgValue::Object(vec![
                                ("x", ImgValue::Int(0)),
                                ("y", ImgValue::Int(0)),
                                ("u", ImgValue::String("bsc")),
                                ("no", ImgValue::Int(0)),
                            ]),
                        ),
                        (
                            "1",
                            ImgValue::Object(vec![
                                ("x", ImgValue::Int(20)),
                                ("y", ImgValue::Int(0)),
                                ("u", ImgValue::String("bsc")),
                                ("no", ImgValue::Int(1)),
                            ]),
                        ),
                    ]),
                ),
                (
                    "obj",
                    ImgValue::Object(vec![(
                        "0",
                        ImgValue::Object(vec![
                            ("oS", ImgValue::String("objA")),
                            ("l0", ImgValue::String("a")),
                            ("l1", ImgValue::String("b")),
                            ("l2", ImgValue::String("c")),
                            ("x", ImgValue::Int(10)),
                            ("y", ImgValue::Int(10)),
                            ("z", ImgValue::Int(1)),
                            ("f", ImgValue::Int(0)),
                        ]),
                    )]),
                ),
            ]),
        ),
        (
            "7",
            ImgValue::Object(vec![(
                "info",
                ImgValue::Object(vec![("tS", ImgValue::String("tsA"))]),
            )]),
        ),
        (
            "foothold",
            ImgValue::Object(vec![(
                "0",
                ImgValue::Object(vec![(
                    "0",
                    ImgValue::Object(vec![(
                        "1",
                        ImgValue::Object(vec![
                            ("x1", ImgValue::Int(0)),
                            ("y1", ImgValue::Int(50)),
                            ("x2", ImgValue::Int(100)),
                            ("y2", ImgValue::Int(50)),
                            ("prev", ImgValue::Int(0)),
                            ("next", ImgValue::Int(0)),
                        ]),
                    )]),
                )]),
            )]),
        ),
        (
            "life",
            ImgValue::Object(vec![(
                "0",
                ImgValue::Object(vec![
                    ("type", ImgValue::String("n")),
                    ("id", ImgValue::String("9010000")),
                    ("x", ImgValue::Int(30)),
                    ("y", ImgValue::Int(40)),
                    ("fh", ImgValue::Int(1)),
                ]),
            )]),
        ),
        (
            "portal",
            ImgValue::Object(vec![(
                "0",
                ImgValue::Object(vec![
                    ("pn", ImgValue::String("sp")),
                    ("pt", ImgValue::Int(0)),
                    ("x", ImgValue::Int(50)),
                    ("y", ImgValue::Int(40)),
                    ("tm", ImgValue::Int(100_000_000)),
                ]),
            )]),
        ),
        (
            "ladderRope",
            ImgValue::Object(vec![(
                "0",
                ImgValue::Object(vec![
                    ("x", ImgValue::Int(70)),
                    ("y1", ImgValue::Int(0)),
                    ("y2", ImgValue::Int(40)),
                    ("l", ImgValue::Int(1)),
                ]),
            )]),
        ),
    ]);
    builder.finish()
}

fn build_map_canvas_image() -> Vec<u8> {
    let mut builder = ImgBuilder::new(KeyKind::Kms);
    builder.property(&[(
        "miniMap",
        ImgValue::Object(vec![(
            "canvas",
            ImgValue::Canvas {
                width: 24,
                height: 12,
                format: 2,
                scale: 0,
                pages: 0,
                pixels: &MAP_MINIMAP_PIXELS,
            },
        )]),
    )]);
    builder.finish()
}

fn build_map_back_image() -> Vec<u8> {
    let mut builder = ImgBuilder::new(KeyKind::Kms);
    builder.property(&[(
        "back",
        ImgValue::Object(vec![(
            "0",
            ImgValue::CanvasWithChildren {
                width: 1,
                height: 1,
                format: 2,
                scale: 0,
                pages: 0,
                pixels: &MAP_PLACEHOLDER_PIXELS,
                children: vec![
                    ("origin", ImgValue::Vector(0, 12)),
                    ("z", ImgValue::Int(0)),
                    ("_outlink", ImgValue::String("Back/_Canvas/bgA.img/back/0")),
                ],
            },
        )]),
    )]);
    builder.finish()
}

fn build_map_back_canvas_image() -> Vec<u8> {
    let mut builder = ImgBuilder::new(KeyKind::Kms);
    builder.property(&[(
        "back",
        ImgValue::Object(vec![(
            "0",
            ImgValue::Canvas {
                width: 16,
                height: 12,
                format: 2,
                scale: 0,
                pages: 0,
                pixels: &MAP_BACK_PIXELS,
            },
        )]),
    )]);
    builder.finish()
}

fn build_map_tile_image() -> Vec<u8> {
    let mut builder = ImgBuilder::new(KeyKind::Kms);
    builder.property(&[(
        "bsc",
        ImgValue::Object(vec![
            (
                "0",
                ImgValue::Canvas {
                    width: 10,
                    height: 10,
                    format: 2,
                    scale: 0,
                    pages: 0,
                    pixels: &MAP_TILE_0_PIXELS,
                },
            ),
            (
                "1",
                ImgValue::Canvas {
                    width: 10,
                    height: 10,
                    format: 2,
                    scale: 0,
                    pages: 0,
                    pixels: &MAP_TILE_1_PIXELS,
                },
            ),
        ]),
    )]);
    builder.finish()
}

fn build_map_obj_image() -> Vec<u8> {
    let mut builder = ImgBuilder::new(KeyKind::Kms);
    builder.property(&[(
        "a",
        ImgValue::Object(vec![(
            "b",
            ImgValue::Object(vec![(
                "c",
                ImgValue::CanvasWithChildren {
                    width: 6,
                    height: 6,
                    format: 2,
                    scale: 0,
                    pages: 0,
                    pixels: &MAP_OBJ_PIXELS,
                    children: vec![("origin", ImgValue::Vector(0, 6))],
                },
            )]),
        )]),
    )]);
    builder.finish()
}

// ---------------------------------------------------------------------------
// MapRender Slice 2 픽스처 — 애니메이션·몹/NPC·리액터·파티클/조명·미니맵·포탈 안내
// ---------------------------------------------------------------------------

/// Slice 2 픽스처의 애니메이션 첫 프레임(8×8, 빨강).
const MAP_ANI_FRAME_0: [u8; 8 * 8 * 4] = solid_8x8([220, 40, 40, 255]);
/// Slice 2 픽스처의 애니메이션 둘째 프레임(8×8, 파랑).
const MAP_ANI_FRAME_1: [u8; 8 * 8 * 4] = solid_8x8([40, 80, 220, 255]);
/// Slice 2 픽스처의 몹(6×6, 주황).
const MAP_MOB_PIXELS: [u8; 6 * 6 * 4] = solid_6x6([240, 140, 40, 255]);
/// Slice 2 픽스처의 NPC(6×6, 하늘).
const MAP_NPC_PIXELS: [u8; 6 * 6 * 4] = solid_6x6([40, 210, 210, 255]);
/// Slice 2 픽스처의 리액터(8×8, 초록).
const MAP_REACTOR_PIXELS: [u8; 8 * 8 * 4] = solid_8x8([60, 200, 90, 255]);
/// Slice 2 픽스처의 화면 모드 배경(8×8, 회색).
const MAP_SCREEN_PIXELS: [u8; 8 * 8 * 4] = solid_8x8([90, 90, 96, 255]);
/// Slice 2 픽스처의 오브젝트 첫 프레임(4×4, 노랑).
const MAP_MOVING_OBJ_0: [u8; 4 * 4 * 4] = solid_4x4([250, 210, 40, 255]);
/// Slice 2 픽스처의 오브젝트 둘째 프레임(4×4, 주황).
const MAP_MOVING_OBJ_1: [u8; 4 * 4 * 4] = solid_4x4([250, 120, 40, 255]);

/// 컴파일 시점에 8×8 단색 픽셀을 만든다(WZ `ARGB8888`은 BGRA 순서).
const fn solid_8x8(rgba: [u8; 4]) -> [u8; 8 * 8 * 4] {
    solid(rgba, 8 * 8)
}

/// 컴파일 시점에 4×4 단색 픽셀을 만든다.
const fn solid_4x4(rgba: [u8; 4]) -> [u8; 4 * 4 * 4] {
    solid(rgba, 4 * 4)
}

/// 컴파일 시점에 `count` 픽셀 단색 버퍼를 만든다(상수 배열 크기 전용).
const fn solid<const N: usize>(rgba: [u8; 4], count: usize) -> [u8; N] {
    let mut pixels = [0_u8; N];
    let mut index = 0;
    while index < count && index * 4 + 3 < N {
        pixels[index * 4] = rgba[2];
        pixels[index * 4 + 1] = rgba[1];
        pixels[index * 4 + 2] = rgba[0];
        pixels[index * 4 + 3] = rgba[3];
        index += 1;
    }
    pixels
}

/// MapRender **Slice 2** UI/골든 테스트용 합성 `Map.wz`(PKG1/KMS) 바이트.
///
/// 실제 배포본과 같은 모양이되, Slice 2가 다루는 것만 담는다:
///
/// ```text
/// Map/Map1/100000001.img          info · miniMap · back(애니·화면모드) · 0(tile/obj) · foothold
///                                 · life(몹/NPC) · reactor · particle · light · portal(2)
/// Map/Map1/_Canvas/100000001.img  miniMap/canvas (24×12)
/// Map/Graph.img                   01/100000001/portal/0 → targetMap 100000002
/// Map/AreaCode.img                100 → 헤네시스
/// String/Map.img                  100/100000000 → mapName 헤네시스 (실제와 같은 2단계)
/// Back/aniA.img/ani/0/0,1         프레임 2장(delay 100/200, 첫 장 a0=0→a1=255)
/// Back/wide.img/back/0            8×8 회색(screenMode 2는 맵 노드에 있다)
/// Obj/objB.img/m/a/b/0,1          0에 moveType 3(원)·moveW 6·moveP 1000
/// Mob/0100100.img/stand/0,1        몹 그림(1은 `Uol("../0")`)
/// Npc/9010000.img/stand/0         NPC 그림(`_inlink` `stand\real`)
/// Reactor/2210000.img/0/0         리액터 그림
/// Tile/tsA.img/bsc/0              10×10 초록
/// ```
#[must_use]
pub fn sample_maprender_slice2_bytes() -> Vec<u8> {
    let map = build_map_slice2_image();
    let map_canvas = build_map_slice2_canvas();
    let ani = build_map_slice2_animated_back();
    let wide = build_map_slice2_screen_back();
    let obj = build_map_slice2_moving_obj();
    let mob = build_map_slice2_animated_mob();
    let npc = build_map_slice2_inlinked_npc();
    let reactor = build_map_slice2_reactor();
    let tile = build_map_tile_image();
    let graph = build_map_slice2_graph();
    let area = build_map_slice2_area_code();
    let strings = build_map_slice2_strings();

    let entries = vec![
        Spec::Dir {
            name: "Map",
            children: vec![
                Spec::Dir {
                    name: "Map1",
                    children: vec![
                        Spec::Image {
                            name: "100000001.img",
                            utf16_name: false,
                            name_by_offset: false,
                            payload: &map,
                        },
                        Spec::Dir {
                            name: "_Canvas",
                            children: vec![Spec::Image {
                                name: "100000001.img",
                                utf16_name: false,
                                name_by_offset: false,
                                payload: &map_canvas,
                            }],
                        },
                    ],
                },
                Spec::Image {
                    name: "Graph.img",
                    utf16_name: false,
                    name_by_offset: false,
                    payload: &graph,
                },
                Spec::Image {
                    name: "AreaCode.img",
                    utf16_name: false,
                    name_by_offset: false,
                    payload: &area,
                },
            ],
        },
        Spec::Dir {
            name: "String",
            children: vec![Spec::Image {
                name: "Map.img",
                utf16_name: false,
                name_by_offset: false,
                payload: &strings,
            }],
        },
        Spec::Dir {
            name: "Back",
            children: vec![
                Spec::Image {
                    name: "aniA.img",
                    utf16_name: false,
                    name_by_offset: false,
                    payload: &ani,
                },
                Spec::Image {
                    name: "wide.img",
                    utf16_name: false,
                    name_by_offset: false,
                    payload: &wide,
                },
            ],
        },
        Spec::Dir {
            name: "Obj",
            children: vec![Spec::Image {
                name: "objB.img",
                utf16_name: false,
                name_by_offset: false,
                payload: &obj,
            }],
        },
        Spec::Dir {
            name: "Mob",
            children: vec![Spec::Image {
                name: "0100100.img",
                utf16_name: false,
                name_by_offset: false,
                payload: &mob,
            }],
        },
        Spec::Dir {
            name: "Npc",
            children: vec![Spec::Image {
                name: "9010000.img",
                utf16_name: false,
                name_by_offset: false,
                payload: &npc,
            }],
        },
        Spec::Dir {
            name: "Reactor",
            children: vec![Spec::Image {
                name: "2210000.img",
                utf16_name: false,
                name_by_offset: false,
                payload: &reactor,
            }],
        },
        Spec::Dir {
            name: "Tile",
            children: vec![Spec::Image {
                name: "tsA.img",
                utf16_name: false,
                name_by_offset: false,
                payload: &tile,
            }],
        },
    ];
    build_pkg1(Some(95), KeyKind::Kms, &entries, WZ_COPYRIGHT)
}

fn build_map_slice2_image() -> Vec<u8> {
    let mut builder = ImgBuilder::new(KeyKind::Kms);
    builder.property(&[
        (
            "info",
            ImgValue::Object(vec![
                ("VRLeft", ImgValue::Int(0)),
                ("VRTop", ImgValue::Int(0)),
                ("VRRight", ImgValue::Int(60)),
                ("VRBottom", ImgValue::Int(40)),
                ("town", ImgValue::Int(1)),
            ]),
        ),
        (
            "miniMap",
            ImgValue::Object(vec![
                ("width", ImgValue::Int(60)),
                ("height", ImgValue::Int(40)),
                ("centerX", ImgValue::Int(0)),
                ("centerY", ImgValue::Int(0)),
                ("mag", ImgValue::Int(1)),
                (
                    "canvas",
                    ImgValue::CanvasWithChildren {
                        width: 1,
                        height: 1,
                        format: 2,
                        scale: 0,
                        pages: 0,
                        pixels: &MAP_PLACEHOLDER_PIXELS,
                        children: vec![(
                            "_outlink",
                            ImgValue::String("Map/Map1/_Canvas/100000001.img/miniMap/canvas"),
                        )],
                    },
                ),
            ]),
        ),
        (
            "back",
            ImgValue::Object(vec![
                (
                    "0",
                    ImgValue::Object(vec![
                        ("bS", ImgValue::String("aniA")),
                        ("no", ImgValue::Int(0)),
                        ("ani", ImgValue::Int(1)),
                        ("x", ImgValue::Int(0)),
                        ("y", ImgValue::Int(0)),
                        ("rx", ImgValue::Int(-100)),
                        ("ry", ImgValue::Int(-100)),
                        ("type", ImgValue::Int(0)),
                    ]),
                ),
                (
                    "1",
                    ImgValue::Object(vec![
                        ("bS", ImgValue::String("wide")),
                        ("no", ImgValue::Int(0)),
                        ("ani", ImgValue::Int(0)),
                        ("x", ImgValue::Int(0)),
                        ("y", ImgValue::Int(0)),
                        ("rx", ImgValue::Int(-100)),
                        ("ry", ImgValue::Int(-100)),
                        ("type", ImgValue::Int(0)),
                        ("screenMode", ImgValue::Int(2)),
                    ]),
                ),
            ]),
        ),
        (
            "0",
            ImgValue::Object(vec![
                (
                    "info",
                    ImgValue::Object(vec![("tS", ImgValue::String("tsA"))]),
                ),
                (
                    "tile",
                    ImgValue::Object(vec![(
                        "0",
                        ImgValue::Object(vec![
                            ("x", ImgValue::Int(0)),
                            ("y", ImgValue::Int(0)),
                            ("u", ImgValue::String("bsc")),
                            ("no", ImgValue::Int(0)),
                        ]),
                    )]),
                ),
                (
                    "obj",
                    ImgValue::Object(vec![(
                        "0",
                        ImgValue::Object(vec![
                            ("oS", ImgValue::String("objB")),
                            ("l0", ImgValue::String("m")),
                            ("l1", ImgValue::String("a")),
                            ("l2", ImgValue::String("b")),
                            ("x", ImgValue::Int(20)),
                            ("y", ImgValue::Int(10)),
                            ("z", ImgValue::Int(0)),
                        ]),
                    )]),
                ),
            ]),
        ),
        (
            "7",
            ImgValue::Object(vec![(
                "info",
                ImgValue::Object(vec![("tS", ImgValue::String("tsA"))]),
            )]),
        ),
        (
            "foothold",
            ImgValue::Object(vec![(
                "0",
                ImgValue::Object(vec![(
                    "0",
                    ImgValue::Object(vec![(
                        "1",
                        ImgValue::Object(vec![
                            ("x1", ImgValue::Int(0)),
                            ("y1", ImgValue::Int(35)),
                            ("x2", ImgValue::Int(60)),
                            ("y2", ImgValue::Int(35)),
                        ]),
                    )]),
                )]),
            )]),
        ),
        (
            "life",
            ImgValue::Object(vec![
                (
                    "0",
                    ImgValue::Object(vec![
                        ("type", ImgValue::String("m")),
                        ("id", ImgValue::String("100100")),
                        ("x", ImgValue::Int(10)),
                        ("y", ImgValue::Int(20)),
                        ("fh", ImgValue::Int(1)),
                    ]),
                ),
                (
                    "1",
                    ImgValue::Object(vec![
                        ("type", ImgValue::String("n")),
                        ("id", ImgValue::String("9010000")),
                        ("x", ImgValue::Int(30)),
                        ("y", ImgValue::Int(20)),
                        ("f", ImgValue::Int(1)),
                    ]),
                ),
            ]),
        ),
        (
            "reactor",
            ImgValue::Object(vec![(
                "0",
                ImgValue::Object(vec![
                    ("id", ImgValue::Int(2210000)),
                    ("x", ImgValue::Int(40)),
                    ("y", ImgValue::Int(20)),
                ]),
            )]),
        ),
        (
            "particle",
            ImgValue::Object(vec![(
                "snow",
                ImgValue::Object(vec![
                    ("path", ImgValue::String("Effect/particle.img/snow")),
                    ("x", ImgValue::Int(5)),
                    ("y", ImgValue::Int(5)),
                    (
                        "0",
                        ImgValue::Object(vec![("x", ImgValue::Int(5)), ("y", ImgValue::Int(5))]),
                    ),
                    (
                        "1",
                        ImgValue::Object(vec![
                            ("x", ImgValue::Int(15)),
                            ("y", ImgValue::Int(5)),
                            ("startHidden", ImgValue::Int(1)),
                        ]),
                    ),
                ]),
            )]),
        ),
        (
            "light",
            ImgValue::Object(vec![
                ("mode", ImgValue::Int(1)),
                ("ambient_color", ImgValue::Int(0x8010_2030_u32 as i32)),
                ("luminance_limit", ImgValue::Float(0.75)),
                (
                    "0",
                    ImgValue::Object(vec![
                        ("type", ImgValue::Int(2)),
                        ("x", ImgValue::Int(25)),
                        ("y", ImgValue::Int(25)),
                        ("color", ImgValue::Int(0xFFFF_E000_u32 as i32)),
                        ("inner_radius", ImgValue::Int(10)),
                        ("outer_radius", ImgValue::Int(40)),
                    ]),
                ),
            ]),
        ),
        (
            "portal",
            ImgValue::Object(vec![
                (
                    "0",
                    ImgValue::Object(vec![
                        ("pn", ImgValue::String("sp")),
                        ("pt", ImgValue::Int(0)),
                        ("x", ImgValue::Int(5)),
                        ("y", ImgValue::Int(30)),
                        ("tm", ImgValue::Int(100_000_000)),
                    ]),
                ),
                (
                    "1",
                    ImgValue::Object(vec![
                        ("pn", ImgValue::String("pt0")),
                        ("pt", ImgValue::Int(2)),
                        ("x", ImgValue::Int(50)),
                        ("y", ImgValue::Int(30)),
                        ("tm", ImgValue::Int(100_000_001)),
                        ("tn", ImgValue::String("sp")),
                    ]),
                ),
            ]),
        ),
    ]);
    builder.finish()
}

fn build_map_slice2_canvas() -> Vec<u8> {
    let mut builder = ImgBuilder::new(KeyKind::Kms);
    builder.property(&[(
        "miniMap",
        ImgValue::Object(vec![(
            "canvas",
            ImgValue::Canvas {
                width: 24,
                height: 12,
                format: 2,
                scale: 0,
                pages: 0,
                pixels: &MAP_MINIMAP_PIXELS,
            },
        )]),
    )]);
    builder.finish()
}

fn build_map_slice2_animated_back() -> Vec<u8> {
    let mut builder = ImgBuilder::new(KeyKind::Kms);
    builder.property(&[(
        "ani",
        ImgValue::Object(vec![(
            "0",
            ImgValue::Object(vec![
                (
                    "0",
                    ImgValue::CanvasWithChildren {
                        width: 8,
                        height: 8,
                        format: 2,
                        scale: 0,
                        pages: 0,
                        pixels: &MAP_ANI_FRAME_0,
                        children: vec![
                            ("origin", ImgValue::Vector(4, 8)),
                            ("delay", ImgValue::Int(100)),
                            ("a0", ImgValue::Int(0)),
                            ("a1", ImgValue::Int(255)),
                        ],
                    },
                ),
                (
                    "1",
                    ImgValue::CanvasWithChildren {
                        width: 8,
                        height: 8,
                        format: 2,
                        scale: 0,
                        pages: 0,
                        pixels: &MAP_ANI_FRAME_1,
                        children: vec![
                            ("origin", ImgValue::Vector(4, 8)),
                            ("delay", ImgValue::Int(200)),
                            ("blend", ImgValue::Int(1)),
                        ],
                    },
                ),
            ]),
        )]),
    )]);
    builder.finish()
}

fn build_map_slice2_screen_back() -> Vec<u8> {
    let mut builder = ImgBuilder::new(KeyKind::Kms);
    builder.property(&[(
        "back",
        ImgValue::Object(vec![(
            "0",
            ImgValue::CanvasWithChildren {
                width: 8,
                height: 8,
                format: 2,
                scale: 0,
                pages: 0,
                pixels: &MAP_SCREEN_PIXELS,
                children: vec![("origin", ImgValue::Vector(0, 8))],
            },
        )]),
    )]);
    builder.finish()
}

fn build_map_slice2_moving_obj() -> Vec<u8> {
    let mut builder = ImgBuilder::new(KeyKind::Kms);
    builder.property(&[(
        "m",
        ImgValue::Object(vec![(
            "a",
            ImgValue::Object(vec![(
                "b",
                ImgValue::Object(vec![
                    (
                        "0",
                        ImgValue::CanvasWithChildren {
                            width: 4,
                            height: 4,
                            format: 2,
                            scale: 0,
                            pages: 0,
                            pixels: &MAP_MOVING_OBJ_0,
                            children: vec![
                                ("origin", ImgValue::Vector(2, 4)),
                                ("delay", ImgValue::Int(300)),
                                ("moveType", ImgValue::Int(3)),
                                ("moveW", ImgValue::Int(6)),
                                ("moveH", ImgValue::Int(0)),
                                ("moveP", ImgValue::Int(1000)),
                            ],
                        },
                    ),
                    (
                        "1",
                        ImgValue::CanvasWithChildren {
                            width: 4,
                            height: 4,
                            format: 2,
                            scale: 0,
                            pages: 0,
                            pixels: &MAP_MOVING_OBJ_1,
                            children: vec![
                                ("origin", ImgValue::Vector(2, 4)),
                                ("delay", ImgValue::Int(300)),
                            ],
                        },
                    ),
                ]),
            )]),
        )]),
    )]);
    builder.finish()
}

/// 몹 그림 — 둘째 프레임이 `Uol("../0")`이다(실데이터에서 흔한 반복 프레임).
///
/// UOL 프레임을 실패로 보면 애니메이션 전체가 `missing`이 되어 몹이 사라진다.
fn build_map_slice2_animated_mob() -> Vec<u8> {
    let mut builder = ImgBuilder::new(KeyKind::Kms);
    builder.property(&[(
        "stand",
        ImgValue::Object(vec![
            (
                "0",
                ImgValue::CanvasWithChildren {
                    width: 6,
                    height: 6,
                    format: 2,
                    scale: 0,
                    pages: 0,
                    pixels: &MAP_MOB_PIXELS,
                    children: vec![
                        ("origin", ImgValue::Vector(3, 6)),
                        ("delay", ImgValue::Int(180)),
                        ("z", ImgValue::Int(0)),
                    ],
                },
            ),
            ("1", ImgValue::Uol("../0")),
        ]),
    )]);
    builder.finish()
}

/// Npc/9010000.img/stand/0         NPC 그림(`_inlink` `stand\real`)
fn build_map_slice2_inlinked_npc() -> Vec<u8> {
    let mut builder = ImgBuilder::new(KeyKind::Kms);
    builder.property(&[(
        "stand",
        ImgValue::Object(vec![
            (
                "0",
                ImgValue::CanvasWithChildren {
                    width: 1,
                    height: 1,
                    format: 2,
                    scale: 0,
                    pages: 0,
                    pixels: &MAP_PLACEHOLDER_PIXELS,
                    children: vec![
                        ("_inlink", ImgValue::String("stand\\real")),
                        ("origin", ImgValue::Vector(3, 6)),
                        ("delay", ImgValue::Int(180)),
                    ],
                },
            ),
            (
                "real",
                ImgValue::Canvas {
                    width: 6,
                    height: 6,
                    format: 2,
                    scale: 0,
                    pages: 0,
                    pixels: &MAP_NPC_PIXELS,
                },
            ),
        ]),
    )]);
    builder.finish()
}

fn build_map_slice2_reactor() -> Vec<u8> {
    let mut builder = ImgBuilder::new(KeyKind::Kms);
    builder.property(&[(
        "0",
        ImgValue::Object(vec![(
            "0",
            ImgValue::CanvasWithChildren {
                width: 8,
                height: 8,
                format: 2,
                scale: 0,
                pages: 0,
                pixels: &MAP_REACTOR_PIXELS,
                children: vec![
                    ("origin", ImgValue::Vector(4, 8)),
                    ("delay", ImgValue::Int(120)),
                ],
            },
        )]),
    )]);
    builder.finish()
}

fn build_map_slice2_graph() -> Vec<u8> {
    let mut builder = ImgBuilder::new(KeyKind::Kms);
    builder.property(&[(
        "01",
        ImgValue::Object(vec![(
            "100000001",
            ImgValue::Object(vec![(
                "portal",
                ImgValue::Object(vec![
                    (
                        "0",
                        ImgValue::Object(vec![
                            ("portalNum", ImgValue::Int(1)),
                            ("targetMap", ImgValue::Int(100_000_002)),
                        ]),
                    ),
                    (
                        "1",
                        ImgValue::Object(vec![
                            ("portalNum", ImgValue::Int(1)),
                            ("targetMap", ImgValue::Int(100_000_003)),
                        ]),
                    ),
                ]),
            )]),
        )]),
    )]);
    builder.finish()
}

fn build_map_slice2_area_code() -> Vec<u8> {
    let mut builder = ImgBuilder::new(KeyKind::Kms);
    builder.property(&[("100", ImgValue::String("헤네시스"))]);
    builder.finish()
}

fn build_map_slice2_strings() -> Vec<u8> {
    let mut builder = ImgBuilder::new(KeyKind::Kms);
    // 실제 배포본과 같은 2단계 구조(`<지역그룹>/<맵ID>/mapName`).
    builder.property(&[(
        "100",
        ImgValue::Object(vec![(
            "100000000",
            ImgValue::Object(vec![
                ("mapName", ImgValue::String("헤네시스")),
                ("streetName", ImgValue::String("빅토리아 아일랜드")),
            ]),
        )]),
    )]);
    builder.finish()
}

// ---------------------------------------------------------------------------
// MapRender Slice 3 픽스처 — 이어진 발판·사다리·움직이는 몹·스킬 미리보기
// ---------------------------------------------------------------------------

/// Slice 3 몹의 `move` 프레임(6×6, 빨강).
const MAP_SLICE3_MOVE_PIXELS: [u8; 6 * 6 * 4] = solid_6x6([230, 60, 60, 255]);
/// Slice 3 몹의 `jump` 프레임(6×6, 파랑).
const MAP_SLICE3_JUMP_PIXELS: [u8; 6 * 6 * 4] = solid_6x6([60, 90, 230, 255]);
/// Slice 3 미리보기 스킬 그림(8×8, 초록).
const MAP_SLICE3_SKILL_PIXELS: [u8; 8 * 8 * 4] = solid_8x8([50, 210, 80, 255]);
/// Slice 3 스킬 미리보기의 큰 그림(40×40, 초록) — 기준점 아래 가운데, 끌기 히트 검사용.
const MAP_SLICE3_SKILL_BIG_PIXELS: [u8; 40 * 40 * 4] =
    solid::<{ 40 * 40 * 4 }>([50, 210, 80, 255], 40 * 40);

/// MapRender **Slice 3** UI·골든 테스트용 합성 `Map.wz`(PKG1/KMS) 바이트.
///
/// Slice 3가 다루는 것만 담는다:
///
/// ```text
/// Map/Map2/100000002.img   info(0,0,200,120) · 0(tile) · foothold 사슬 3개 + 벽 1
///                          · ladderRope(x=100, y=20..80) · life(몹 rx0/rx1, NPC)
/// Mob/0100100.img          stand/0 · move/0 · jump/0
/// Npc/9010000.img          stand/0 (_inlink)
/// Skill/50000.img          summon/0 — 미리보기용
/// Tile/tsA.img             bsc/0 (10×10)
/// ```
///
/// 발판: `1`(0,80)-(60,80) ↔ `2`(60,80)-(120,80) ↔ `3`(120,80)-(180,60), 벽 `4`(200,80)-(200,40).
#[must_use]
pub fn sample_maprender_slice3_bytes() -> Vec<u8> {
    let map = build_map_slice3_image();
    let mob = build_map_slice3_mob();
    let npc = build_map_slice2_inlinked_npc();
    let tile = build_map_tile_image();
    let skill = build_map_slice3_skill();

    let entries = vec![
        Spec::Dir {
            name: "Map",
            children: vec![Spec::Dir {
                name: "Map2",
                children: vec![Spec::Image {
                    name: "100000002.img",
                    utf16_name: false,
                    name_by_offset: false,
                    payload: &map,
                }],
            }],
        },
        Spec::Dir {
            name: "Mob",
            children: vec![Spec::Image {
                name: "0100100.img",
                utf16_name: false,
                name_by_offset: false,
                payload: &mob,
            }],
        },
        Spec::Dir {
            name: "Npc",
            children: vec![Spec::Image {
                name: "9010000.img",
                utf16_name: false,
                name_by_offset: false,
                payload: &npc,
            }],
        },
        Spec::Dir {
            name: "Skill",
            children: vec![Spec::Image {
                name: "50000.img",
                utf16_name: false,
                name_by_offset: false,
                payload: &skill,
            }],
        },
        Spec::Dir {
            name: "Tile",
            children: vec![Spec::Image {
                name: "tsA.img",
                utf16_name: false,
                name_by_offset: false,
                payload: &tile,
            }],
        },
    ];
    build_pkg1(Some(95), KeyKind::Kms, &entries, WZ_COPYRIGHT)
}

fn build_map_slice3_image() -> Vec<u8> {
    let foothold = |x1: i32, y1: i32, x2: i32, y2: i32, prev: i32, next: i32| {
        ImgValue::Object(vec![
            ("x1", ImgValue::Int(x1)),
            ("y1", ImgValue::Int(y1)),
            ("x2", ImgValue::Int(x2)),
            ("y2", ImgValue::Int(y2)),
            ("prev", ImgValue::Int(prev)),
            ("next", ImgValue::Int(next)),
        ])
    };
    let mut builder = ImgBuilder::new(KeyKind::Kms);
    builder.property(&[
        (
            "info",
            ImgValue::Object(vec![
                ("VRLeft", ImgValue::Int(0)),
                ("VRTop", ImgValue::Int(0)),
                ("VRRight", ImgValue::Int(200)),
                ("VRBottom", ImgValue::Int(120)),
            ]),
        ),
        (
            "0",
            ImgValue::Object(vec![
                (
                    "info",
                    ImgValue::Object(vec![("tS", ImgValue::String("tsA"))]),
                ),
                (
                    "tile",
                    ImgValue::Object(vec![(
                        "0",
                        ImgValue::Object(vec![
                            ("x", ImgValue::Int(0)),
                            ("y", ImgValue::Int(0)),
                            ("u", ImgValue::String("bsc")),
                            ("no", ImgValue::Int(0)),
                        ]),
                    )]),
                ),
            ]),
        ),
        (
            "foothold",
            ImgValue::Object(vec![
                (
                    "0",
                    ImgValue::Object(vec![(
                        "0",
                        ImgValue::Object(vec![
                            ("1", foothold(0, 80, 60, 80, 0, 2)),
                            ("2", foothold(60, 80, 120, 80, 1, 3)),
                            ("3", foothold(120, 80, 180, 60, 2, 0)),
                        ]),
                    )]),
                ),
                (
                    "1",
                    ImgValue::Object(vec![(
                        "0",
                        ImgValue::Object(vec![("4", foothold(200, 80, 200, 40, 0, 0))]),
                    )]),
                ),
            ]),
        ),
        (
            "ladderRope",
            ImgValue::Object(vec![(
                "0",
                ImgValue::Object(vec![
                    ("x", ImgValue::Int(100)),
                    ("y1", ImgValue::Int(20)),
                    ("y2", ImgValue::Int(80)),
                    ("l", ImgValue::Int(1)),
                    ("uf", ImgValue::Int(1)),
                    ("page", ImgValue::Int(0)),
                ]),
            )]),
        ),
        (
            "life",
            ImgValue::Object(vec![
                (
                    "0",
                    ImgValue::Object(vec![
                        ("type", ImgValue::String("m")),
                        ("id", ImgValue::String("100100")),
                        ("x", ImgValue::Int(30)),
                        ("y", ImgValue::Int(70)),
                        ("fh", ImgValue::Int(1)),
                        ("cy", ImgValue::Int(80)),
                        ("rx0", ImgValue::Int(10)),
                        ("rx1", ImgValue::Int(170)),
                    ]),
                ),
                (
                    "1",
                    ImgValue::Object(vec![
                        ("type", ImgValue::String("n")),
                        ("id", ImgValue::Int(9_010_000)),
                        ("x", ImgValue::Int(170)),
                        ("y", ImgValue::Int(60)),
                        ("fh", ImgValue::Int(3)),
                        ("cy", ImgValue::Int(60)),
                    ]),
                ),
            ]),
        ),
    ]);
    builder.finish()
}

fn build_map_slice3_mob() -> Vec<u8> {
    let mut builder = ImgBuilder::new(KeyKind::Kms);
    builder.property(&[
        (
            "stand",
            ImgValue::Object(vec![(
                "0",
                ImgValue::CanvasWithChildren {
                    width: 6,
                    height: 6,
                    format: 2,
                    scale: 0,
                    pages: 0,
                    pixels: &MAP_MOB_PIXELS,
                    children: vec![
                        ("origin", ImgValue::Vector(3, 6)),
                        ("delay", ImgValue::Int(180)),
                    ],
                },
            )]),
        ),
        (
            "move",
            ImgValue::Object(vec![(
                "0",
                ImgValue::CanvasWithChildren {
                    width: 6,
                    height: 6,
                    format: 2,
                    scale: 0,
                    pages: 0,
                    pixels: &MAP_SLICE3_MOVE_PIXELS,
                    children: vec![
                        ("origin", ImgValue::Vector(3, 6)),
                        ("delay", ImgValue::Int(120)),
                    ],
                },
            )]),
        ),
        (
            "jump",
            ImgValue::Object(vec![(
                "0",
                ImgValue::CanvasWithChildren {
                    width: 6,
                    height: 6,
                    format: 2,
                    scale: 0,
                    pages: 0,
                    pixels: &MAP_SLICE3_JUMP_PIXELS,
                    children: vec![
                        ("origin", ImgValue::Vector(3, 6)),
                        ("delay", ImgValue::Int(120)),
                    ],
                },
            )]),
        ),
    ]);
    builder.finish()
}

fn build_map_slice3_skill() -> Vec<u8> {
    let mut builder = ImgBuilder::new(KeyKind::Kms);
    builder.property(&[(
        "summon",
        ImgValue::Object(vec![(
            "0",
            ImgValue::CanvasWithChildren {
                width: 40,
                height: 40,
                format: 2,
                scale: 0,
                pages: 0,
                pixels: &MAP_SLICE3_SKILL_BIG_PIXELS,
                // 기준점을 아래 가운데로 두어 그림이 기준점 위로 퍼진다(끌기 히트가
                // 기준점 주변이 아니라 **보이는 부분**으로 판정되는지 검사하는 조건).
                children: vec![("origin", ImgValue::Vector(20, 40))],
            },
        )]),
    )]);
    builder.finish()
}

/// 전체 맵 캡처(블록 이어 붙이기) 테스트용 합성 `Map.wz` — 4200×120 맵 + 화면 고정 배경.
///
/// 배경은 `rx=0`, `type=0`(비반복)이라 카메라 중심을 기준으로 **한 번만** 놓여야 한다.
/// 전체 맵을 2048 블록으로 나누어 그리면(Rust 캡처) 블록마다 카메라 중심이 달라지는지,
/// 원본처럼 기준점을 고정했는지를 배경 픽셀 수로 확인한다.
#[must_use]
pub fn sample_maprender_wide_capture_bytes() -> Vec<u8> {
    let map = build_map_wide_capture_image();
    let back = build_map_wide_capture_back();
    let entries = vec![
        Spec::Dir {
            name: "Map",
            children: vec![Spec::Dir {
                name: "Map2",
                children: vec![Spec::Image {
                    name: "100000004.img",
                    utf16_name: false,
                    name_by_offset: false,
                    payload: &map,
                }],
            }],
        },
        Spec::Dir {
            name: "Back",
            children: vec![Spec::Image {
                name: "wideCap.img",
                utf16_name: false,
                name_by_offset: false,
                payload: &back,
            }],
        },
    ];
    build_pkg1(Some(95), KeyKind::Kms, &entries, WZ_COPYRIGHT)
}

fn build_map_wide_capture_image() -> Vec<u8> {
    let mut builder = ImgBuilder::new(KeyKind::Kms);
    builder.property(&[
        (
            "info",
            ImgValue::Object(vec![
                ("VRLeft", ImgValue::Int(0)),
                ("VRTop", ImgValue::Int(0)),
                ("VRRight", ImgValue::Int(4200)),
                ("VRBottom", ImgValue::Int(120)),
            ]),
        ),
        (
            "back",
            ImgValue::Object(vec![(
                "0",
                ImgValue::Object(vec![
                    ("bS", ImgValue::String("wideCap")),
                    ("no", ImgValue::Int(0)),
                    ("ani", ImgValue::Int(0)),
                    ("x", ImgValue::Int(0)),
                    ("y", ImgValue::Int(0)),
                    ("rx", ImgValue::Int(0)),
                    ("ry", ImgValue::Int(-100)),
                    ("cx", ImgValue::Int(0)),
                    ("cy", ImgValue::Int(0)),
                    ("type", ImgValue::Int(0)),
                    ("a", ImgValue::Int(255)),
                    ("front", ImgValue::Int(0)),
                ]),
            )]),
        ),
    ]);
    builder.finish()
}

fn build_map_wide_capture_back() -> Vec<u8> {
    let mut builder = ImgBuilder::new(KeyKind::Kms);
    builder.property(&[(
        "back",
        ImgValue::Object(vec![(
            "0",
            ImgValue::Canvas {
                width: 8,
                height: 8,
                format: 2,
                scale: 0,
                pages: 0,
                pixels: &MAP_SLICE3_SKILL_PIXELS,
            },
        )]),
    )]);
    builder.finish()
}

/// 축소 전체 맵 캡처(`zoom < 1.0`) 테스트용 합성 `Map.wz` — 8000×3000(24M 픽셀, 16M 초과).
///
/// 왼쪽 위(0,0)에 자홍, 오른쪽 아래(7980,2990)에 Qing록 타일을 놓아, 캡처가 **월드 전체**를
/// 담는지 본다. 카메라 중심을 출력 픽셀 크기로 계산하던 때는 오른쪽 아래 마커가 그림 밖으로
/// 나가고 두 마커가 모두 왼쪽 위로 밀렸다.
#[must_use]
pub fn sample_maprender_huge_capture_bytes() -> Vec<u8> {
    let map = build_map_huge_capture_image();
    let other = build_map_switch_target_image();
    let tile = build_map_huge_capture_tile();
    let entries = vec![
        Spec::Dir {
            name: "Map",
            children: vec![Spec::Dir {
                name: "Map3",
                children: vec![
                    Spec::Image {
                        name: "100000005.img",
                        utf16_name: false,
                        name_by_offset: false,
                        payload: &map,
                    },
                    // 같은 문서 안에서 맵을 바꾸는 경로(미리보기·시뮬레이션 초기화) 테스트용.
                    Spec::Image {
                        name: "100000006.img",
                        utf16_name: false,
                        name_by_offset: false,
                        payload: &other,
                    },
                ],
            }],
        },
        Spec::Dir {
            name: "Tile",
            children: vec![Spec::Image {
                name: "huge.img",
                utf16_name: false,
                name_by_offset: false,
                payload: &tile,
            }],
        },
    ];
    build_pkg1(Some(95), KeyKind::Kms, &entries, WZ_COPYRIGHT)
}

/// 맵 전환 테스트용 작은 맵(200×120, 타일 하나).
fn build_map_switch_target_image() -> Vec<u8> {
    let mut builder = ImgBuilder::new(KeyKind::Kms);
    builder.property(&[
        (
            "info",
            ImgValue::Object(vec![
                ("VRLeft", ImgValue::Int(0)),
                ("VRTop", ImgValue::Int(0)),
                ("VRRight", ImgValue::Int(200)),
                ("VRBottom", ImgValue::Int(120)),
            ]),
        ),
        (
            "0",
            ImgValue::Object(vec![
                (
                    "info",
                    ImgValue::Object(vec![("tS", ImgValue::String("huge"))]),
                ),
                (
                    "tile",
                    ImgValue::Object(vec![(
                        "0",
                        ImgValue::Object(vec![
                            ("x", ImgValue::Int(10)),
                            ("y", ImgValue::Int(10)),
                            ("u", ImgValue::String("bsc")),
                            ("no", ImgValue::Int(0)),
                        ]),
                    )]),
                ),
            ]),
        ),
    ]);
    builder.finish()
}

/// 왼쪽 위 마커(10×10, 자홍) — 다른 픽셀과 섞이지 않는 순색이어야 한다.
const MAP_HUGE_MARK_TL_PIXELS: [u8; 10 * 10 * 4] = solid_10x10([255, 0, 255, 255]);
/// 오른쪽 아래 마커(10×10, Qing록).
const MAP_HUGE_MARK_BR_PIXELS: [u8; 10 * 10 * 4] = solid_10x10([0, 255, 255, 255]);

fn build_map_huge_capture_image() -> Vec<u8> {
    let mut builder = ImgBuilder::new(KeyKind::Kms);
    builder.property(&[
        (
            "info",
            ImgValue::Object(vec![
                ("VRLeft", ImgValue::Int(0)),
                ("VRTop", ImgValue::Int(0)),
                ("VRRight", ImgValue::Int(8000)),
                ("VRBottom", ImgValue::Int(3000)),
            ]),
        ),
        (
            "0",
            ImgValue::Object(vec![
                (
                    "info",
                    ImgValue::Object(vec![("tS", ImgValue::String("huge"))]),
                ),
                (
                    "tile",
                    ImgValue::Object(vec![
                        (
                            "0",
                            ImgValue::Object(vec![
                                ("x", ImgValue::Int(0)),
                                ("y", ImgValue::Int(0)),
                                ("u", ImgValue::String("bsc")),
                                ("no", ImgValue::Int(0)),
                            ]),
                        ),
                        (
                            "1",
                            ImgValue::Object(vec![
                                ("x", ImgValue::Int(7980)),
                                ("y", ImgValue::Int(2990)),
                                ("u", ImgValue::String("bsc")),
                                ("no", ImgValue::Int(1)),
                            ]),
                        ),
                    ]),
                ),
            ]),
        ),
    ]);
    builder.finish()
}

fn build_map_huge_capture_tile() -> Vec<u8> {
    let mut builder = ImgBuilder::new(KeyKind::Kms);
    builder.property(&[(
        "bsc",
        ImgValue::Object(vec![
            (
                "0",
                ImgValue::Canvas {
                    width: 10,
                    height: 10,
                    format: 2,
                    scale: 0,
                    pages: 0,
                    pixels: &MAP_HUGE_MARK_TL_PIXELS,
                },
            ),
            (
                "1",
                ImgValue::Canvas {
                    width: 10,
                    height: 10,
                    format: 2,
                    scale: 0,
                    pages: 0,
                    pixels: &MAP_HUGE_MARK_BR_PIXELS,
                },
            ),
        ]),
    )]);
    builder.finish()
}

/// MapRender Slice 4 픽스처 — 파티클·스파인(JSON)·조명·월드맵.
///
/// 맵 `Map/Map1/100000000.img` 하나에 고전 파티클 배치(`leaf`), 스파인 배경(`spineA`,
/// `ani = 2`, `spineAni = "idle"`), 조명(`light`)을 넣고, 월드맵 `Map/WorldMap/WorldMap.img`의
/// 스팟이 `100000001.img`를 가리킨다. 스파인은 `.skel` 대신 **JSON**을 넣는다(픽스처 빌더가
/// RawData를 쓰지 않는다 — 바이너리는 실데이터 `real_wz_slice4`에서 확인한다).
pub fn sample_maprender_slice4_bytes() -> Vec<u8> {
    let map = build_map_slice4_map();
    let target = build_map_slice4_target();
    let particle = build_map_slice4_particle();
    let particle_canvas = build_map_slice4_particle_canvas();
    let spine = build_map_slice4_spine();
    let worldmap = build_map_slice4_worldmap();
    let background = build_map_slice4_background();
    let object_spine = build_map_slice4_object_spine();

    let entries = vec![
        Spec::Dir {
            name: "Map",
            children: vec![
                Spec::Dir {
                    name: "Map1",
                    children: vec![
                        Spec::Image {
                            name: "100000000.img",
                            utf16_name: false,
                            name_by_offset: false,
                            payload: &map,
                        },
                        Spec::Image {
                            name: "100000001.img",
                            utf16_name: false,
                            name_by_offset: false,
                            payload: &target,
                        },
                    ],
                },
                Spec::Dir {
                    name: "Particle",
                    children: vec![
                        Spec::Image {
                            name: "MapParticle.img",
                            utf16_name: false,
                            name_by_offset: false,
                            payload: &particle,
                        },
                        Spec::Dir {
                            name: "_Canvas",
                            children: vec![Spec::Image {
                                name: "MapParticle.img",
                                utf16_name: false,
                                name_by_offset: false,
                                payload: &particle_canvas,
                            }],
                        },
                    ],
                },
                Spec::Dir {
                    name: "WorldMap",
                    children: vec![Spec::Image {
                        name: "WorldMap.img",
                        utf16_name: false,
                        name_by_offset: false,
                        payload: &worldmap,
                    }],
                },
            ],
        },
        Spec::Dir {
            name: "Obj",
            children: vec![Spec::Image {
                name: "spineB.img",
                utf16_name: false,
                name_by_offset: false,
                payload: &object_spine,
            }],
        },
        Spec::Dir {
            name: "Back",
            children: vec![
                Spec::Image {
                    name: "spineA.img",
                    utf16_name: false,
                    name_by_offset: false,
                    payload: &spine,
                },
                Spec::Image {
                    name: "bgA.img",
                    utf16_name: false,
                    name_by_offset: false,
                    payload: &background,
                },
            ],
        },
    ];
    build_pkg1(Some(95), KeyKind::Kms, &entries, WZ_COPYRIGHT)
}

fn build_map_slice4_map() -> Vec<u8> {
    let mut builder = ImgBuilder::new(KeyKind::Kms);
    builder.property(&[
        (
            "info",
            ImgValue::Object(vec![
                ("VRLeft", ImgValue::Int(0)),
                ("VRTop", ImgValue::Int(0)),
                ("VRRight", ImgValue::Int(200)),
                ("VRBottom", ImgValue::Int(120)),
                ("town", ImgValue::Int(1)),
            ]),
        ),
        (
            "back",
            ImgValue::Object(vec![
                (
                    "0",
                    ImgValue::Object(vec![
                        ("bS", ImgValue::String("bgA")),
                        ("no", ImgValue::Int(0)),
                        ("ani", ImgValue::Int(0)),
                        ("x", ImgValue::Int(0)),
                        ("y", ImgValue::Int(0)),
                        ("rx", ImgValue::Int(-100)),
                        ("ry", ImgValue::Int(-100)),
                        ("type", ImgValue::Int(0)),
                    ]),
                ),
                (
                    "1",
                    ImgValue::Object(vec![
                        ("bS", ImgValue::String("spineA")),
                        ("no", ImgValue::Int(0)),
                        ("ani", ImgValue::Int(2)),
                        ("spineNo", ImgValue::Int(0)),
                        ("spineAni", ImgValue::String("idle")),
                        ("x", ImgValue::Int(100)),
                        ("y", ImgValue::Int(80)),
                        ("rx", ImgValue::Int(-100)),
                        ("ry", ImgValue::Int(-100)),
                        ("type", ImgValue::Int(0)),
                    ]),
                ),
            ]),
        ),
        (
            "0",
            ImgValue::Object(vec![(
                "obj",
                ImgValue::Object(vec![(
                    "0",
                    ImgValue::Object(vec![
                        ("oS", ImgValue::String("spineB")),
                        ("l0", ImgValue::Int(0)),
                        ("l1", ImgValue::Int(0)),
                        ("l2", ImgValue::Int(0)),
                        ("x", ImgValue::Int(150)),
                        ("y", ImgValue::Int(100)),
                        ("z", ImgValue::Int(0)),
                        ("spineAni", ImgValue::String("idle")),
                    ]),
                )]),
            )]),
        ),
        (
            "particle",
            ImgValue::Object(vec![(
                "leaf",
                ImgValue::Object(vec![
                    ("path", ImgValue::String("Map/Particle/MapParticle.img")),
                    (
                        "0",
                        ImgValue::Object(vec![("x", ImgValue::Int(100)), ("y", ImgValue::Int(60))]),
                    ),
                ]),
            )]),
        ),
        (
            "light",
            ImgValue::Object(vec![
                ("mode", ImgValue::Int(0)),
                ("back_color", ImgValue::UInt(0xFF30_3030)),
                ("ambient_color", ImgValue::UInt(0xFFFF_FFFF)),
                ("directional_light_color", ImgValue::UInt(0xFFFF_FFFF)),
                ("luminance_limit", ImgValue::Float(1.0)),
                (
                    "0",
                    ImgValue::Object(vec![
                        ("type", ImgValue::Int(0)),
                        ("x", ImgValue::Int(100)),
                        ("y", ImgValue::Int(60)),
                        ("color", ImgValue::UInt(0xFFFF_FFFF)),
                        ("inner_radius", ImgValue::Float(20.0)),
                        ("outer_radius", ImgValue::Float(80.0)),
                        ("inner_angle", ImgValue::Float(0.0)),
                        ("outer_angle", ImgValue::Float(0.0)),
                        ("direction_angle", ImgValue::Float(0.0)),
                    ]),
                ),
            ]),
        ),
    ]);
    builder.finish()
}

fn build_map_slice4_target() -> Vec<u8> {
    let mut builder = ImgBuilder::new(KeyKind::Kms);
    builder.property(&[(
        "info",
        ImgValue::Object(vec![
            ("VRLeft", ImgValue::Int(0)),
            ("VRTop", ImgValue::Int(0)),
            ("VRRight", ImgValue::Int(40)),
            ("VRBottom", ImgValue::Int(30)),
        ]),
    )]);
    builder.finish()
}

fn build_map_slice4_particle() -> Vec<u8> {
    let mut builder = ImgBuilder::new(KeyKind::Kms);
    builder.property(&[(
        "leaf",
        ImgValue::Object(vec![
            ("totalParticle", ImgValue::Int(8)),
            ("angle", ImgValue::Float(90.0)),
            ("angleVar", ImgValue::Float(30.0)),
            ("duration", ImgValue::Float(-1.0)),
            ("blendFuncSrc", ImgValue::Int(5)),
            ("blendFuncDst", ImgValue::Int(2)),
            ("startColor", ImgValue::UInt(0xFFFF_FFFF)),
            ("endColor", ImgValue::UInt(0x80FF_FFFF)),
            ("life", ImgValue::Float(1.0)),
            ("lifeVar", ImgValue::Float(0.0)),
            ("startSize", ImgValue::Float(4.0)),
            ("endSize", ImgValue::Float(8.0)),
            ("posX", ImgValue::Float(0.0)),
            ("posY", ImgValue::Float(0.0)),
            (
                "GRAVITY",
                ImgValue::Object(vec![
                    ("x", ImgValue::Float(0.0)),
                    ("y", ImgValue::Float(50.0)),
                    ("speed", ImgValue::Float(10.0)),
                ]),
            ),
            (
                "texture",
                ImgValue::CanvasWithChildren {
                    width: 16,
                    height: 16,
                    format: 2,
                    scale: 0,
                    pages: 0,
                    pixels: &SLICE4_PARTICLE_PIXELS,
                    children: vec![(
                        "_outlink",
                        ImgValue::String("Map/Particle/_Canvas/MapParticle.img/leaf/texture"),
                    )],
                },
            ),
        ]),
    )]);
    builder.finish()
}

fn build_map_slice4_particle_canvas() -> Vec<u8> {
    let mut builder = ImgBuilder::new(KeyKind::Kms);
    builder.property(&[(
        "leaf",
        ImgValue::Object(vec![(
            "texture",
            ImgValue::Canvas {
                width: 16,
                height: 16,
                format: 2,
                scale: 0,
                pages: 0,
                pixels: &SLICE4_PARTICLE_PIXELS,
            },
        )]),
    )]);
    builder.finish()
}

const SLICE4_SPINE_ATLAS: &str = "page.png\nsize:32,16\npma:false\nimg\nbounds:0,0,32,16\n";
const SLICE4_SPINE_JSON: &str = r#"{
  "skeleton": {"spine": "4.1.24", "width": 32, "height": 16},
  "bones": [{"name": "root"}],
  "slots": [{"name": "slot", "bone": "root", "attachment": "img"}],
  "skins": {"default": {"attachments": {"slot": {"img": {
    "width": 32, "height": 16, "x": 0, "y": 0
  }}}}},
  "animations": {"idle": {"bones": {"root": {
    "rotate": [{"time": 0, "angle": 0}, {"time": 1, "angle": 30}]
  }}, "duration": 1}}
}"#;

fn build_map_slice4_spine() -> Vec<u8> {
    let mut builder = ImgBuilder::new(KeyKind::Kms);
    builder.property(&[(
        "spine0",
        ImgValue::Object(vec![(
            "0",
            ImgValue::Object(vec![
                ("spine", ImgValue::String("skelA")),
                ("skelA.atlas", ImgValue::String(SLICE4_SPINE_ATLAS)),
                ("skelA.json", ImgValue::String(SLICE4_SPINE_JSON)),
                (
                    "page.png",
                    ImgValue::Canvas {
                        width: 32,
                        height: 16,
                        format: 2,
                        scale: 0,
                        pages: 0,
                        pixels: &SLICE4_SPINE_PIXELS,
                    },
                ),
            ]),
        )]),
    )]);
    builder.finish()
}

fn build_map_slice4_object_spine() -> Vec<u8> {
    let mut builder = ImgBuilder::new(KeyKind::Kms);
    builder.property(&[(
        "0",
        ImgValue::Object(vec![(
            "0",
            ImgValue::Object(vec![(
                "0",
                ImgValue::Object(vec![
                    ("spine", ImgValue::String("skelB")),
                    ("skelB.atlas", ImgValue::String(SLICE4_SPINE_ATLAS)),
                    ("skelB.json", ImgValue::String(SLICE4_SPINE_JSON)),
                    (
                        "page.png",
                        ImgValue::Canvas {
                            width: 32,
                            height: 16,
                            format: 2,
                            scale: 0,
                            pages: 0,
                            pixels: &SLICE4_SPINE_PIXELS,
                        },
                    ),
                ]),
            )]),
        )]),
    )]);
    builder.finish()
}

fn build_map_slice4_background() -> Vec<u8> {
    let mut builder = ImgBuilder::new(KeyKind::Kms);
    builder.property(&[(
        "back",
        ImgValue::Object(vec![(
            "0",
            ImgValue::Canvas {
                width: 200,
                height: 120,
                format: 2,
                scale: 0,
                pages: 0,
                pixels: &SLICE4_BACKGROUND_PIXELS,
            },
        )]),
    )]);
    builder.finish()
}

fn build_map_slice4_worldmap() -> Vec<u8> {
    let mut builder = ImgBuilder::new(KeyKind::Kms);
    builder.property(&[
        (
            "info",
            ImgValue::Object(vec![("WorldMap", ImgValue::String("WorldMap"))]),
        ),
        (
            "BaseImg",
            ImgValue::Object(vec![(
                "0",
                ImgValue::CanvasWithChildren {
                    width: 64,
                    height: 48,
                    format: 2,
                    scale: 0,
                    pages: 0,
                    pixels: &SLICE4_WORLDMAP_PIXELS,
                    children: vec![("origin", ImgValue::Vector(32, 24))],
                },
            )]),
        ),
        (
            "MapList",
            ImgValue::Object(vec![(
                "0",
                ImgValue::Object(vec![
                    ("spot", ImgValue::Vector(0, 0)),
                    ("type", ImgValue::Int(0)),
                    ("title", ImgValue::String("테스트 마을")),
                    (
                        "mapNo",
                        ImgValue::Object(vec![("0", ImgValue::Int(100000001))]),
                    ),
                ]),
            )]),
        ),
    ]);
    builder.finish()
}

static SLICE4_PARTICLE_PIXELS: [u8; 16 * 16 * 4] = [220; 16 * 16 * 4];
static SLICE4_BACKGROUND_PIXELS: [u8; 200 * 120 * 4] = [120; 200 * 120 * 4];
static SLICE4_SPINE_PIXELS: [u8; 32 * 16 * 4] = [180; 32 * 16 * 4];
static SLICE4_WORLDMAP_PIXELS: [u8; 64 * 48 * 4] = [90; 64 * 48 * 4];

/// CHR-06 모프 WZ — `Morph/0001.img`(`info` + `stand/0` 그림).
#[must_use]
pub fn sample_morph_wz_bytes() -> Vec<u8> {
    let image = build_morph_image();
    let entries = vec![Spec::Image {
        name: "0001.img",
        utf16_name: false,
        name_by_offset: false,
        payload: &image,
    }];
    build_pkg1(Some(95), KeyKind::Kms, &entries, WZ_COPYRIGHT)
}

fn build_morph_image() -> Vec<u8> {
    let mut builder = ImgBuilder::new(KeyKind::Kms);
    builder.property(&[
        (
            "info",
            ImgValue::Object(vec![
                ("speed", ImgValue::Int(80)),
                ("jump", ImgValue::Int(100)),
                ("noCancelDamage", ImgValue::Int(1)),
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

/// CHR-06 리액터 WZ — `Reactor/1000.img`(`info/viewName`·`action`·클립 `0`).
#[must_use]
pub fn sample_reactor_wz_bytes() -> Vec<u8> {
    let image = build_reactor_image();
    let entries = vec![Spec::Image {
        name: "1000.img",
        utf16_name: false,
        name_by_offset: false,
        payload: &image,
    }];
    build_pkg1(Some(95), KeyKind::Kms, &entries, WZ_COPYRIGHT)
}

fn build_reactor_image() -> Vec<u8> {
    let mut builder = ImgBuilder::new(KeyKind::Kms);
    builder.property(&[
        (
            "info",
            ImgValue::Object(vec![("viewName", ImgValue::String("나무 상자"))]),
        ),
        ("action", ImgValue::String("hit")),
        (
            "0",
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

/// CHR-06 업적 WZ — `AchievementData/1234.img`(`info`·`mission`).
#[must_use]
pub fn sample_achievement_wz_bytes() -> Vec<u8> {
    let image = build_achievement_image();
    let entries = vec![Spec::Image {
        name: "1234.img",
        utf16_name: false,
        name_by_offset: false,
        payload: &image,
    }];
    build_pkg1(Some(95), KeyKind::Kms, &entries, WZ_COPYRIGHT)
}

fn build_achievement_image() -> Vec<u8> {
    let mut builder = ImgBuilder::new(KeyKind::Kms);
    builder.property(&[
        (
            "info",
            ImgValue::Object(vec![
                ("score", ImgValue::Int(30)),
                ("mainCategory", ImgValue::String("growth")),
                (
                    "uiType",
                    ImgValue::Object(vec![("uiForm", ImgValue::String("all"))]),
                ),
            ]),
        ),
        (
            "mission",
            ImgValue::Object(vec![(
                "0",
                ImgValue::Object(vec![("name", ImgValue::String("레벨 200 달성"))]),
            )]),
        ),
    ]);
    builder.finish()
}

/// CHR-06 퀘스트 WZ — `QuestData/1000.img`(`QuestInfo`·`Check/0`·`Act/1`).
#[must_use]
pub fn sample_quest_data_wz_bytes() -> Vec<u8> {
    let image = build_quest_image();
    let entries = vec![Spec::Image {
        name: "1000.img",
        utf16_name: false,
        name_by_offset: false,
        payload: &image,
    }];
    build_pkg1(Some(95), KeyKind::Kms, &entries, WZ_COPYRIGHT)
}

fn build_quest_image() -> Vec<u8> {
    let mut builder = ImgBuilder::new(KeyKind::Kms);
    builder.property(&[
        (
            "QuestInfo",
            ImgValue::Object(vec![
                ("name", ImgValue::String("첫 퀘스트")),
                ("0", ImgValue::String("세라를 만나자")),
                ("summary", ImgValue::String("요약")),
            ]),
        ),
        (
            "Check",
            ImgValue::Object(vec![(
                "0",
                ImgValue::Object(vec![
                    ("npc", ImgValue::Int(2_000_000)),
                    ("lvmin", ImgValue::Int(10)),
                ]),
            )]),
        ),
        (
            "Act",
            ImgValue::Object(vec![(
                "1",
                ImgValue::Object(vec![
                    ("exp", ImgValue::Int(500)),
                    ("money", ImgValue::Int(1000)),
                ]),
            )]),
        ),
    ]);
    builder.finish()
}

/// CHR-06 링크 맵 WZ — 실제 배포본의 `info/link` 껍데기 맵과 그 연결 맵.
///
/// ```text
/// 100020501.img   info/link = 100020500 (껍데기 — life·portal·miniMap이 없다)
/// 100020500.img   info/bgm · miniMap(40x30) · life(mob 문자열 id) · portal
/// ```
///
/// 원본 `Map.CreateFromNode`은 `findNode`로 연결 맵 이미지를 찾아 `miniMap`·`life`·`portal`을
/// 그쪽에서 읽는다. 앱이 그 자리를 채우지 않으면 껍데기 맵 카드에 아무 내용도 남지 않는다.
#[must_use]
pub fn sample_link_map_wz_bytes() -> Vec<u8> {
    let shell = build_link_map_shell();
    let target = build_link_map_target();
    let entries = vec![
        Spec::Image {
            name: "100020501.img",
            utf16_name: false,
            name_by_offset: false,
            payload: &shell,
        },
        Spec::Image {
            name: "100020500.img",
            utf16_name: false,
            name_by_offset: false,
            payload: &target,
        },
    ];
    build_pkg1(Some(95), KeyKind::Kms, &entries, WZ_COPYRIGHT)
}

fn build_link_map_shell() -> Vec<u8> {
    let mut builder = ImgBuilder::new(KeyKind::Kms);
    builder.property(&[(
        "info",
        ImgValue::Object(vec![("link", ImgValue::Int(100_020_500))]),
    )]);
    builder.finish()
}

fn build_link_map_target() -> Vec<u8> {
    let mut builder = ImgBuilder::new(KeyKind::Kms);
    builder.property(&[
        (
            "info",
            ImgValue::Object(vec![
                ("bgm", ImgValue::String("Bgm00/GoPicnic")),
                ("mapMark", ImgValue::String("henesys")),
            ]),
        ),
        (
            "miniMap",
            ImgValue::Object(vec![
                ("width", ImgValue::Int(40)),
                ("height", ImgValue::Int(30)),
                ("centerX", ImgValue::Int(0)),
                ("centerY", ImgValue::Int(0)),
                (
                    "canvas",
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
            "life",
            ImgValue::Object(vec![(
                "0",
                ImgValue::Object(vec![
                    ("type", ImgValue::String("m")),
                    ("id", ImgValue::String("0100100")),
                    ("x", ImgValue::Int(12)),
                    ("cy", ImgValue::Int(7)),
                ]),
            )]),
        ),
        (
            "portal",
            ImgValue::Object(vec![(
                "0",
                ImgValue::Object(vec![
                    ("pt", ImgValue::Int(0)),
                    ("x", ImgValue::Int(3)),
                    ("y", ImgValue::Int(4)),
                ]),
            )]),
        ),
    ]);
    builder.finish()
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
