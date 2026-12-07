//! WZ-05 단위 테스트: 합성 `.img` 바이트로 태그·값·해제 경로를 고정한다.

use crate::crypto::{DirCipher, KeyKind};
use crate::error::WzError;
use crate::fixture_img::{ImgBuilder, ImgValue, NameMode, zlib_stored};
use crate::image::{WzImage, checksum_of};
use crate::node::{WzSoundType, WzValue};

fn build(key: KeyKind, fill: impl FnOnce(&mut ImgBuilder)) -> Vec<u8> {
    let mut builder = ImgBuilder::new(key);
    fill(&mut builder);
    builder.finish()
}

fn parse(name: &str, bytes: Vec<u8>, key: KeyKind) -> crate::Result<WzImage> {
    WzImage::parse(name, 0, None, bytes, key)
}

#[test]
fn parses_scalar_property_values() {
    let bytes = build(KeyKind::Kms, |builder| {
        builder.property(&[
            ("int", ImgValue::Int(-7)),
            ("short", ImgValue::Short(300)),
            ("bool", ImgValue::Bool(true)),
            ("float", ImgValue::Float(1.5)),
            ("double", ImgValue::Double(-2.25)),
            ("string", ImgValue::String("달팽이")),
            ("uint", ImgValue::UInt(4_000_000_000)),
            ("long", ImgValue::Long(i64::from(i32::MAX) + 5)),
            ("null", ImgValue::Null),
        ]);
    });
    let image = parse("Etc.img", bytes, KeyKind::Kms).expect("parse");

    assert_eq!(
        image.root.find("int").map(|node| &node.value),
        Some(&WzValue::Int(-7))
    );
    assert_eq!(
        image.root.find("short").map(|node| &node.value),
        Some(&WzValue::Short(300))
    );
    assert_eq!(
        image.root.find("bool").map(|node| &node.value),
        Some(&WzValue::Bool(true))
    );
    assert_eq!(
        image.root.find("float").map(|node| &node.value),
        Some(&WzValue::Float(1.5))
    );
    assert_eq!(
        image.root.find("double").map(|node| &node.value),
        Some(&WzValue::Double(-2.25))
    );
    assert_eq!(
        image.root.find("string").map(|node| &node.value),
        Some(&WzValue::String("달팽이".to_owned()))
    );
    assert_eq!(
        image.root.find("uint").map(|node| &node.value),
        Some(&WzValue::UInt(4_000_000_000))
    );
    assert_eq!(
        image.root.find("long").map(|node| &node.value),
        Some(&WzValue::Long(i64::from(i32::MAX) + 5))
    );
    assert_eq!(
        image.root.find("null").map(|node| &node.value),
        Some(&WzValue::Null)
    );
    assert_eq!(image.node_count(), 10);
}

#[test]
fn parses_nested_object_with_vector() {
    let bytes = build(KeyKind::Kms, |builder| {
        builder.property(&[
            ("origin", ImgValue::Vector(12, -3)),
            (
                "info",
                ImgValue::Object(vec![
                    ("z", ImgValue::Int(5)),
                    ("name", ImgValue::String("a")),
                ]),
            ),
        ]);
    });
    let image = parse("Obj.img", bytes, KeyKind::Kms).expect("parse");

    assert_eq!(
        image.root.find("origin").map(|node| &node.value),
        Some(&WzValue::Vector { x: 12, y: -3 })
    );
    let info = image.root.find("info").expect("info");
    assert_eq!(
        info.find("z").map(|node| &node.value),
        Some(&WzValue::Int(5))
    );
    assert_eq!(
        info.find("name").map(|node| &node.value),
        Some(&WzValue::String("a".to_owned()))
    );
}

#[test]
fn canvas_pixels_are_inflated() {
    let pixels: Vec<u8> = (0..32).collect();
    let bytes = build(KeyKind::Gms, |builder| {
        builder.property(&[(
            "icon",
            ImgValue::Canvas {
                width: 4,
                height: 2,
                format: 2,
                scale: 0,
                pages: 0,
                pixels: &pixels,
            },
        )]);
    });
    let image = parse("Item.img", bytes, KeyKind::Gms).expect("parse");
    let WzValue::Canvas(canvas) = &image.root.find("icon").expect("icon").value else {
        panic!("캔버스가 아니다")
    };
    assert_eq!(canvas.actual_scale(), 1);
    assert_eq!(canvas.actual_pages(), 1);
    assert_eq!(canvas.width, 4);
    assert_eq!(canvas.height, 2);

    let raw = image.canvas_pixels(canvas).expect("inflate");
    assert_eq!(raw, pixels);
}

#[test]
fn canvas_pixel_size_mismatch_is_rejected() {
    // 4x2x4 = 32바이트가 필요한데 8바이트만 넣는다.
    let pixels = [0_u8; 8];
    let bytes = build(KeyKind::Kms, |builder| {
        builder.property(&[(
            "icon",
            ImgValue::Canvas {
                width: 4,
                height: 2,
                format: 2,
                scale: 0,
                pages: 0,
                pixels: &pixels,
            },
        )]);
    });
    let image = parse("Item.img", bytes, KeyKind::Kms).expect("parse");
    let WzValue::Canvas(canvas) = &image.root.find("icon").expect("icon").value else {
        panic!("캔버스가 아니다")
    };
    let err = image.canvas_pixels(canvas).unwrap_err();
    assert!(matches!(err, WzError::Format(_)));
    assert!(format!("{err}").contains("크기가 다르다"));
}

#[test]
fn canvas_block_outside_image_is_rejected() {
    let pixels = [0_u8; 4];
    let bytes = build(KeyKind::Kms, |builder| {
        builder.property(&[(
            "icon",
            ImgValue::Canvas {
                width: 1,
                height: 1,
                format: 2,
                scale: 0,
                pages: 0,
                pixels: &pixels,
            },
        )]);
    });
    let image = parse("Item.img", bytes, KeyKind::Kms).expect("parse");
    let mut canvas = match &image.root.find("icon").expect("icon").value {
        WzValue::Canvas(canvas) => canvas.clone(),
        other => panic!("캔버스가 아니다: {}", other.type_name()),
    };
    canvas.data_length = 1_000_000;
    let err = image.canvas_pixels(&canvas).unwrap_err();
    assert!(format!("{err}").contains("벗어났다"));
}

#[test]
fn convex_and_uol_are_parsed() {
    let bytes = build(KeyKind::Kms, |builder| {
        builder.property(&[
            ("points", ImgValue::Convex(vec![(0, 0), (10, 0), (0, 10)])),
            ("link", ImgValue::Uol("../origin")),
        ]);
    });
    let image = parse("Map.img", bytes, KeyKind::Kms).expect("parse");

    assert_eq!(
        image.root.find("points").map(|node| &node.value),
        Some(&WzValue::Convex {
            points: vec![(0, 0), (10, 0), (0, 10)]
        })
    );
    assert_eq!(
        image.root.find("link").map(|node| &node.value),
        Some(&WzValue::Uol("../origin".to_owned()))
    );
}

#[test]
fn sound_metadata_and_pcm_type() {
    let samples: Vec<u8> = (0..16).collect();
    let bytes = build(KeyKind::Kms, |builder| {
        builder.property(&[(
            "sfx",
            ImgValue::Sound {
                duration_ms: 120,
                samples: &samples,
            },
        )]);
    });
    let image = parse("Sound.img", bytes, KeyKind::Kms).expect("parse");
    let WzValue::Sound(sound) = &image.root.find("sfx").expect("sfx").value else {
        panic!("소리가 아니다")
    };
    assert_eq!(sound.duration_ms, 120);
    assert_eq!(sound.sound_decl, 2);
    assert_eq!(sound.channels(), 1);
    assert_eq!(sound.frequency(), 8000);
    assert_eq!(sound.sound_type(), WzSoundType::Pcm);
    assert_eq!(image.sound_bytes(sound).expect("bytes"), samples);
}

#[test]
fn raw_data_bytes_are_sliced() {
    let data = b"raw payload";
    let bytes = build(KeyKind::Kms, |builder| {
        builder.property(&[("blob", ImgValue::RawData(data))]);
    });
    let image = parse("Etc.img", bytes, KeyKind::Kms).expect("parse");
    let WzValue::RawData(raw) = &image.root.find("blob").expect("blob").value else {
        panic!("RawData가 아니다")
    };
    assert_eq!(image.raw_data_bytes(raw).expect("bytes"), data);
}

#[test]
fn checksum_is_verified_when_expected() {
    let bytes = build(KeyKind::Kms, |builder| {
        builder.property(&[("a", ImgValue::Int(1))]);
    });
    let checksum = checksum_of(&bytes);
    assert!(WzImage::parse("A.img", 0, Some(checksum), bytes.clone(), KeyKind::Kms).is_ok());

    let err = WzImage::parse(
        "A.img",
        0,
        Some(checksum.wrapping_add(1)),
        bytes,
        KeyKind::Kms,
    )
    .unwrap_err();
    assert!(format!("{err}").contains("체크섬"));
}

#[test]
fn tag_and_name_by_offset_resolve() {
    // 최상위 태그는 0x1B(오프셋), 노드 이름도 0x01(오프셋)을 쓴다.
    let mut builder = ImgBuilder::new(KeyKind::Kms);
    builder.tag_by_offset("Property");
    builder.out_bytes_for_test(&[0, 0, 1]);
    builder.value("origin", NameMode::Ref, &ImgValue::Vector(1, 2));
    let image = WzImage::parse("Map.img", 0, None, builder.finish(), KeyKind::Kms).expect("parse");

    assert_eq!(
        image.root.find("origin").map(|node| &node.value),
        Some(&WzValue::Vector { x: 1, y: 2 })
    );
}

#[test]
fn empty_name_flag_is_tolerated() {
    // 이름 플래그 `0x04`(오프셋 없는 빈 이름)를 만나면 이름을 빈 문자열로 둔다.
    let mut builder = ImgBuilder::new(KeyKind::Kms);
    builder.property_with(&[
        ("", NameMode::Empty, ImgValue::Int(3)),
        ("after", NameMode::Direct, ImgValue::Int(4)),
    ]);
    let image = WzImage::parse("Map.img", 0, None, builder.finish(), KeyKind::Kms).expect("parse");
    assert_eq!(image.root.children[0].name, "");
    assert_eq!(image.root.children[0].value, WzValue::Int(3));
    assert_eq!(image.root.children[1].name, "after");
    assert_eq!(image.root.children[1].value, WzValue::Int(4));
}

#[test]
fn chunked_encrypted_canvas_is_decrypted() {
    // 원본 `ChunkedEncryptedInputStream` 폴백: [청크 길이][청크 데이터]... (청크마다 키 스트림 0부터).
    let pixels = [9_u8, 8, 7, 6];
    let mut stream = zlib_stored(&pixels);
    let mut cipher = DirCipher::for_kind(KeyKind::Kms).expect("cipher");
    cipher.decrypt(&mut stream).expect("encrypt");

    let mut block = Vec::new();
    block.push(0x00); // 캔버스 블록 첫 바이트
    block.extend_from_slice(&i32::try_from(stream.len()).expect("len").to_le_bytes());
    block.extend_from_slice(&stream);
    block.extend_from_slice(&0_i32.to_le_bytes());

    let mut builder = ImgBuilder::new(KeyKind::Kms);
    builder.canvas_block_for_test(1, 1, 2, &block);
    let image = WzImage::parse("Item.img", 0, None, builder.finish(), KeyKind::Kms).expect("parse");
    let WzValue::Canvas(canvas) = &image.root.value else {
        panic!("캔버스가 아니다")
    };
    assert_eq!(image.canvas_pixels(canvas).expect("pixels"), pixels);
}

#[test]
fn truncated_data_is_an_error_not_a_panic() {
    let bytes = build(KeyKind::Kms, |builder| {
        builder.property(&[
            ("a", ImgValue::Int(1)),
            ("b", ImgValue::String("hello")),
            ("c", ImgValue::Vector(3, 4)),
        ]);
    });
    for cut in 1..bytes.len() {
        let result = WzImage::parse("A.img", 0, None, bytes[..cut].to_vec(), KeyKind::Kms);
        assert!(result.is_err(), "cut={cut}에서 오류가 나야 한다");
    }
}

#[test]
fn unknown_tag_is_rejected() {
    let mut builder = ImgBuilder::new(KeyKind::Bms);
    builder.raw_tag_for_test("NotATag");
    let err = WzImage::parse("A.img", 0, None, builder.finish(), KeyKind::Bms).unwrap_err();
    assert!(format!("{err}").contains("알 수 없는 img 태그"));
}

#[test]
fn text_images_are_parsed_not_mistaken_for_binary() {
    // WZ-06: 텍스트 이미지는 이제 실제로 파싱된다(바이너리로 오인하면 쓰레기 트리가 나온다).
    let v1 = WzImage::parse(
        "A.img",
        0,
        None,
        b"#Property\r\nint=1\r\n".to_vec(),
        KeyKind::Bms,
    )
    .expect("v1");
    assert_eq!(
        v1.root.find("int").map(|node| node.value.clone()),
        Some(WzValue::Int(1))
    );

    let v2 = WzImage::parse(
        "B.img",
        0,
        None,
        b"Root <Property>\r\n\tvalue <I4>\t5\r\n".to_vec(),
        KeyKind::Bms,
    )
    .expect("v2");
    assert_eq!(
        v2.root.find("value").map(|node| node.value.clone()),
        Some(WzValue::Int(5))
    );

    let txt =
        WzImage::parse("C.txt", 0, None, b"hello\r\nworld".to_vec(), KeyKind::Bms).expect("txt");
    assert_eq!(
        txt.root.value,
        WzValue::Lua("hello\r\nworld\r\n".to_owned())
    );
}

#[test]
fn unsupported_text_node_types_are_errors() {
    let err = WzImage::parse(
        "D.img",
        0,
        None,
        b"Root <Property>\r\n\ticon <Canvas>\t\r\n".to_vec(),
        KeyKind::Bms,
    )
    .unwrap_err();
    assert!(matches!(err, WzError::Unsupported(_)), "{err}");
}

#[test]
fn lua_image_body_is_decrypted() {
    let code = "print('hi')";
    let mut body = code.as_bytes().to_vec();
    let mut cipher = DirCipher::for_kind(KeyKind::Kms).expect("cipher");
    cipher.decrypt(&mut body).expect("encrypt");

    let mut bytes = Vec::new();
    bytes.push(0x01);
    bytes.push(i8::try_from(body.len()).expect("len") as u8);
    bytes.extend_from_slice(&body);

    let image = WzImage::parse("Script.lua", 0, None, bytes, KeyKind::Kms).expect("parse");
    assert_eq!(image.root.value, WzValue::Lua(code.to_owned()));
}

#[test]
fn absurd_child_count_is_rejected() {
    let mut bytes = Vec::new();
    bytes.push(0x73);
    // "Property"를 BMS(마스크만)로 쓴다.
    let mut cipher = DirCipher::for_kind(KeyKind::Bms).expect("cipher");
    crate::fixture_img::write_wz_string(&mut bytes, "Property", false, &mut cipher);
    bytes.extend_from_slice(&[0, 0]);
    bytes.extend_from_slice(&[0x80, 0x00, 0x00, 0x40, 0x00]); // 0x400000개

    let err = WzImage::parse("A.img", 0, None, bytes, KeyKind::Bms).unwrap_err();
    assert!(format!("{err}").contains("자식 수가 남은 데이터와 맞지 않는다"));
}

#[test]
fn checksum_sums_bytes_with_wrapping() {
    assert_eq!(checksum_of(&[]), 0);
    assert_eq!(checksum_of(&[1, 2, 3]), 6);
    assert_eq!(checksum_of(&[255, 255, 255, 255, 255]), 1275);
}

#[test]
fn absurd_canvas_scale_is_an_error_not_a_panic() {
    // scale은 파일의 1바이트라 0~255 어느 값이든 들어올 수 있다. 40이면 `1 << 40`이라
    // 예전에는 디버그 빌드에서 시프트 오버플로로 패닉했다.
    let pixels = [0_u8; 16];
    for scale in [32_i32, 40, 200, 255] {
        let bytes = build(KeyKind::Kms, |builder| {
            builder.property(&[(
                "icon",
                ImgValue::Canvas {
                    width: 2,
                    height: 2,
                    format: 2,
                    scale,
                    pages: 0,
                    pixels: &pixels,
                },
            )]);
        });
        let image = parse("Scale.img", bytes, KeyKind::Kms).expect("parse");
        let WzValue::Canvas(canvas) = &image.root.find("icon").expect("icon").value else {
            panic!("캔버스가 아니다");
        };
        // 원본 C#처럼 시프트 횟수를 5비트로 마스킹한 값을 돌려준다(패닉 없음).
        assert_eq!(canvas.actual_scale(), 1_i32.wrapping_shl(scale as u32));
        // 배율이 1이 아니면 이 포맷에서는 디코드할 수 없으므로 오류다
        // (32는 C#처럼 마스킹되어 배율 1이 되므로 정상 디코드된다).
        if scale != 32 {
            assert!(image.decode_canvas(canvas).is_err(), "scale={scale}");
        }
    }
}

#[test]
fn sound_short_mpeg_header_is_mp3() {
    // KMST1185 우회: 18바이트 WAVEFORMATEX인데 `cbSize`도 18이고 태그가 MPEGLAYER3.
    // 원본은 이 경우도 `MPEGLAYER3WAVEFORMAT`으로 보고 MP3로 판정한다.
    let mut wave = Vec::new();
    wave.extend_from_slice(&0x0055_u16.to_le_bytes()); // WAVE_FORMAT_MPEGLAYER3
    wave.extend_from_slice(&2_u16.to_le_bytes()); // channels
    wave.extend_from_slice(&44_100_u32.to_le_bytes()); // samples/sec
    wave.extend_from_slice(&16_000_u32.to_le_bytes()); // avg bytes/sec
    wave.extend_from_slice(&4_u16.to_le_bytes()); // block align
    wave.extend_from_slice(&16_u16.to_le_bytes()); // bits/sample
    wave.extend_from_slice(&18_u16.to_le_bytes()); // cbSize
    assert_eq!(wave.len(), 18);

    let samples = [0_u8; 8];
    let bytes = build(KeyKind::Kms, |builder| {
        builder.property(&[(
            "bgm",
            ImgValue::SoundWave {
                duration_ms: 1000,
                wave_format: &wave,
                samples: &samples,
            },
        )]);
    });
    let image = parse("Sound.img", bytes, KeyKind::Kms).expect("parse");
    let WzValue::Sound(sound) = &image.root.find("bgm").expect("bgm").value else {
        panic!("소리가 아니다")
    };
    let format = sound.wave_format.expect("WAVEFORMATEX");
    assert_eq!(format.format_tag, crate::node::WzWaveFormat::MPEGLAYER3);
    assert!(sound.mpeg_layer3);
    assert_eq!(sound.sound_type(), WzSoundType::Mp3);
}

#[test]
fn image_block_beyond_eof_is_rejected_before_allocating() {
    // 손상된 디렉터리가 1GB 크기를 주장해도 실제 파일이 작으면 바로 오류여야 한다
    // (할당 폭주 방어).
    let path = std::env::temp_dir().join(format!("wcr-wz-image-block-{}.bin", std::process::id()));
    std::fs::write(&path, [0_u8; 4]).expect("write");
    let reference = crate::node::WzImageRef {
        offset: 0,
        size: 1 << 30,
        checksum: 0,
        hashed_offset: 0,
        hashed_offset_position: 0,
        file_index: 0,
    };
    let err = super::read_image_block(&path, &reference).unwrap_err();
    assert!(matches!(err, WzError::Format(_)), "{err}");
    assert!(format!("{err}").contains("파일 끝을 넘는다"), "{err}");
    std::fs::remove_file(path).ok();
}

#[test]
fn uol_resolution_crosses_image_boundary() {
    use crate::fixture::{Spec, build_pkg1, write_temp};
    use crate::fixture_img::{ImgBuilder, ImgValue};

    // A.img: link → ../B.img/target (다른 이미지), local → target (같은 이미지 안)
    let mut a = ImgBuilder::new(KeyKind::Kms);
    a.property(&[
        ("target", ImgValue::Int(11)),
        ("local", ImgValue::Uol("target")),
        ("cross", ImgValue::Uol("../B.img/target")),
    ]);
    // `Spec::Image`의 payload는 `&'static [u8]`이므로 테스트 동안 누출시켜 수명을 맞춘다.
    let a_bytes: &'static [u8] = Box::leak(a.finish().into_boxed_slice());
    let mut b = ImgBuilder::new(KeyKind::Kms);
    b.property(&[("target", ImgValue::Int(22))]);
    let b_bytes: &'static [u8] = Box::leak(b.finish().into_boxed_slice());

    let spec = vec![
        Spec::Image {
            name: "A.img",
            utf16_name: false,
            name_by_offset: false,
            payload: a_bytes,
        },
        Spec::Image {
            name: "B.img",
            utf16_name: false,
            name_by_offset: false,
            payload: b_bytes,
        },
    ];
    let bytes = build_pkg1(Some(95), KeyKind::Kms, &spec, "uol fixture");
    let path = write_temp("uol-cross", &bytes);
    let package = crate::container::WzPackage::open(&path).expect("open fixture");

    // 같은 이미지 안의 UOL.
    assert_eq!(
        package.resolve_uol("A.img/local", 8).expect("resolve"),
        crate::node::UolResolution::Found("A.img/target".to_owned())
    );
    // 이미지 경계를 넘는 UOL.
    assert_eq!(
        package.resolve_uol("A.img/cross", 8).expect("resolve"),
        crate::node::UolResolution::Found("B.img/target".to_owned())
    );
    // 없는 대상은 Missing.
    assert!(matches!(
        package.resolve_uol("A.img/missing", 8).expect("resolve"),
        crate::node::UolResolution::Missing(_)
    ));
}

#[test]
fn read_compressed_f32_handles_nonzero_one_byte_values() {
    let mut cipher = DirCipher::for_kind(KeyKind::Bms).expect("cipher");
    let mut bytes = Vec::new();
    bytes.push(0x73);
    crate::fixture_img::write_wz_string(&mut bytes, "Property", false, &mut cipher);
    bytes.extend_from_slice(&[0, 0]);
    bytes.push(3);

    bytes.push(0x00);
    crate::fixture_img::write_wz_string(&mut bytes, "one", false, &mut cipher);
    bytes.push(0x04);
    bytes.push(1_i8 as u8);

    bytes.push(0x00);
    crate::fixture_img::write_wz_string(&mut bytes, "neg", false, &mut cipher);
    bytes.push(0x04);
    bytes.push((-1_i8) as u8);

    bytes.push(0x00);
    crate::fixture_img::write_wz_string(&mut bytes, "full", false, &mut cipher);
    bytes.push(0x04);
    bytes.push(0x80);
    bytes.extend_from_slice(&1.5_f32.to_le_bytes());

    let image = WzImage::parse("Float.img", 0, None, bytes, KeyKind::Bms).expect("parse");
    assert_eq!(
        image.root.find("one").map(|node| &node.value),
        Some(&WzValue::Float(1.0))
    );
    assert_eq!(
        image.root.find("neg").map(|node| &node.value),
        Some(&WzValue::Float(-1.0))
    );
    assert_eq!(
        image.root.find("full").map(|node| &node.value),
        Some(&WzValue::Float(1.5))
    );
}

#[test]
fn chunked_encrypted_canvas_without_trailing_zero_sentinel() {
    let pixels = vec![0x11, 0x22, 0x33, 0xFF, 0x44, 0x55, 0x66, 0x80];
    let mut encrypted = zlib_stored(&pixels);
    let mut chunk_cipher = DirCipher::for_kind(KeyKind::Kms).expect("cipher");
    chunk_cipher.decrypt(&mut encrypted).expect("encrypt chunk");

    // 0_i32 종료 센티널 없이 곧장 데이터 끝에서 끝나는 청크 스트림.
    let mut block = vec![0x00];
    block.extend_from_slice(&(encrypted.len() as i32).to_le_bytes());
    block.extend_from_slice(&encrypted);

    let mut cipher = DirCipher::for_kind(KeyKind::Kms).expect("cipher");
    let mut bytes = Vec::new();
    bytes.push(0x73);
    crate::fixture_img::write_wz_string(&mut bytes, "Property", false, &mut cipher);
    bytes.extend_from_slice(&[0, 0, 1]);

    bytes.push(0x00);
    crate::fixture_img::write_wz_string(&mut bytes, "icon", false, &mut cipher);
    bytes.push(0x09);
    let len_pos = bytes.len();
    bytes.extend_from_slice(&0_i32.to_le_bytes());
    bytes.push(0x73);
    crate::fixture_img::write_wz_string(&mut bytes, "Canvas", false, &mut cipher);
    bytes.extend_from_slice(&[
        0x00, 0x00, // has_child = 0
        2,    // width = 2
        1,    // height = 1
        2,    // format = ARGB8888
        0,    // scale = 0
        0,    // pages = 0 -> 1
        0,    // unknown1
        0, 0, // padding
    ]);
    bytes.extend_from_slice(&(block.len() as i32).to_le_bytes());
    bytes.extend_from_slice(&block);
    let obj_len = (bytes.len() - (len_pos + 4)) as i32;
    bytes[len_pos..len_pos + 4].copy_from_slice(&obj_len.to_le_bytes());

    let image = WzImage::parse("ChunkEof.img", 0, None, bytes, KeyKind::Kms).expect("parse");
    let WzValue::Canvas(canvas) = &image.root.find("icon").expect("icon").value else {
        panic!("캔버스가 아니다");
    };
    let decoded = image.decode_canvas(canvas).expect("decode chunked EOF");
    assert_eq!(
        decoded.rgba8,
        vec![0x33, 0x22, 0x11, 0xFF, 0x66, 0x55, 0x44, 0x80]
    );
}

#[test]
fn encrypted_kms_lua_probe_finds_kms_key() {
    let code = "return { hp = 100 }";
    let mut body = code.as_bytes().to_vec();
    let mut cipher = DirCipher::for_kind(KeyKind::Kms).expect("cipher");
    cipher.decrypt(&mut body).expect("encrypt");

    let mut bytes = Vec::new();
    bytes.push(0x01);
    bytes.push(i8::try_from(body.len()).expect("len") as u8);
    bytes.extend_from_slice(&body);

    // 잘못된 BMS 키 프로브는 손실 복호가 아니라 오류를 내야 KMS 키로 넘어간다.
    assert!(WzImage::parse_for_probe("Script.lua", 0, None, bytes.clone(), KeyKind::Bms).is_err());
    let probed =
        WzImage::parse_for_probe("Script.lua", 0, None, bytes.clone(), KeyKind::Kms).expect("kms");
    assert_eq!(probed.root.value, WzValue::Lua(code.to_owned()));

    // PKG2(KMST1208)에서는 open_image가 BMS → KMS 순으로 프로브해 자동으로 풀어낸다.
    let pkg_bytes = crate::fixture::build_pkg2_kmst1208(
        0x1234_5678_9ABC_DEF0,
        &[crate::fixture::Spec::Image {
            name: "Script.lua",
            utf16_name: true,
            name_by_offset: false,
            payload: &bytes,
        }],
    );
    let path = std::env::temp_dir().join(format!(
        "wcr-wz-lua-probe-{}-{}.wz",
        std::process::id(),
        pkg_bytes.len()
    ));
    std::fs::write(&path, pkg_bytes).expect("write");
    let package = crate::WzPackage::open(&path).expect("open pkg2");
    let node = package.root.find("Script.lua").expect("lua node");
    let opened = package.open_image(node).expect("open kms lua in pkg2");
    std::fs::remove_file(&path).ok();
    assert_eq!(opened.root.value, WzValue::Lua(code.to_owned()));
}

#[test]
fn string_pool_hits_cumulative_budget() {
    let big = "a".repeat(2 * 1024 * 1024);
    let entries: Vec<(&str, NameMode, ImgValue<'_>)> = (0..70)
        .map(|_| (big.as_str(), NameMode::Ref, ImgValue::Null))
        .collect();
    let bytes = build(KeyKind::Bms, |builder| {
        builder.property_with(&entries);
    });
    let err = WzImage::parse("Bomb.img", 0, None, bytes, KeyKind::Bms).unwrap_err();
    assert!(format!("{err}").contains("누적 문자열 크기"), "{err}");
}

#[test]
fn zero_size_multipage_canvas_is_rejected() {
    let bytes = build(KeyKind::Kms, |builder| {
        builder.property(&[(
            "icon",
            ImgValue::Canvas {
                width: 0,
                height: 0,
                format: 2,
                scale: 0,
                pages: 1_000_000,
                pixels: &[],
            },
        )]);
    });
    let image = parse("ZeroPages.img", bytes, KeyKind::Kms).expect("parse");
    let WzValue::Canvas(canvas) = &image.root.find("icon").expect("icon").value else {
        panic!("캔버스가 아니다");
    };
    assert!(image.canvas_pixels(canvas).is_err());
    assert!(image.decode_canvas_pages(canvas).is_err());
}
