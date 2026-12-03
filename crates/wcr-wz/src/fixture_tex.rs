//! 합성 캔버스 픽스처(WZ-07 골든·단위 테스트 전용).
//!
//! 실제 WZ 자산 대신 **코드로 만든 결정적 픽셀 바이트**를 쓴다. 포맷마다 값이 골고루 나오도록
//! 바이트를 채우고, 블록 압축 포맷(DXT/BC7)은 손으로 만든 블록을 넣는다.
//!
//! 여기서 만드는 값은 "원본 C#과 같은지"를 주장하지 않는다. 그 비교는 실데이터
//! (`tests/real_wz.rs`)와 외부 디코더 대조로 한다. 이 픽스처의 역할은 **회귀 감지**다.

use crate::node::WzCanvas;

/// 합성 캔버스 하나.
#[derive(Debug, Clone)]
pub(crate) struct SampleCanvas {
    /// 골든 리포트에 쓰는 이름.
    pub name: &'static str,
    /// 캔버스 메타데이터(픽셀 블록 위치는 쓰지 않는다).
    pub canvas: WzCanvas,
    /// 압축 해제된 픽셀 바이트(페이지가 여럿이면 이어 붙인다).
    pub raw: Vec<u8>,
}

fn canvas(width: i32, height: i32, format: i32, scale: i32, pages: i32) -> WzCanvas {
    WzCanvas {
        width,
        height,
        format,
        scale,
        pages,
        unknown1: 0,
        data_offset: 0,
        data_length: 0,
    }
}

/// 결정적 바이트 채우기(같은 `seed`면 같은 바이트).
fn fill(len: usize, seed: u8) -> Vec<u8> {
    (0..len)
        .map(|index| {
            (index as u8)
                .wrapping_mul(31)
                .wrapping_add(seed)
                .wrapping_mul(7)
        })
        .collect()
}

/// DXT 계열 색 블록(8바이트): c0 = 빨강, c1 = 파랑, 인덱스는 0~3 순환.
fn dxt_color_block() -> [u8; 8] {
    let mut block = [0_u8; 8];
    block[0..2].copy_from_slice(&0xf800_u16.to_le_bytes()); // c0 = 빨강
    block[2..4].copy_from_slice(&0x001f_u16.to_le_bytes()); // c1 = 파랑
    // 4바이트 인덱스: 2비트 × 16개 = 0,1,2,3 반복 → 0b11_10_01_00 × 4
    for byte in block[4..8].iter_mut() {
        *byte = 0b11_10_01_00;
    }
    block
}

/// BC7 모드 6 블록: 왼쪽 위는 end0, 오른쪽 아래로 갈수록 end1에 가깝게(인덱스 0~15).
fn bc7_mode6_block() -> [u8; 16] {
    let mut bits = 0x40_u64; // 모드 6
    // r1=127, g1=64, b1=32, a1=127, 나머지(end0)는 0.
    bits |= 127_u64 << 14;
    bits |= 64_u64 << 28;
    bits |= 32_u64 << 42;
    bits |= 127_u64 << 56;
    bits |= 1_u64 << 63; // p0
    let mut high = 1_u64; // p1
    // 인덱스: s00=0, s10..s33 = 1..15 (행마다 첫 열은 3비트).
    let mut shift = 1_u32;
    for values in [
        [0_u64, 1, 2, 3],
        [4, 5, 6, 7],
        [8, 9, 10, 11],
        [12, 13, 14, 15],
    ] {
        for (column, value) in values.iter().enumerate() {
            let width = if column == 0 { 3 } else { 4 };
            high |= value << shift;
            shift += width;
        }
    }
    let mut block = [0_u8; 16];
    block[0..8].copy_from_slice(&bits.to_le_bytes());
    block[8..16].copy_from_slice(&high.to_le_bytes());
    block
}

/// BC7 모드 1 블록(2 서브셋·3비트 인덱스·공유 p비트): 이웃한 두 블록이 같은 색이 되게 만든다.
fn bc7_mode1_block() -> [u8; 16] {
    // 모드 1: 첫 2비트 `0b10`(모드 1), 그 뒤 파티션 6비트(0).
    // 엔드포인트 4개 × 채널 3개 × 6비트. 채널0은 2번째 엔드포인트만 63, 채널1은 3번째,
    // 채널2는 4번째만 63이다(빨강/초록/파랑 축이 서로 다른 모서리로 간다).
    let channel_bits = [63_u64 << 6, 63_u64 << 12, 63_u64 << 18];
    // 모드 1: 채널0은 low 8번부터, 채널1은 low 32번, 채널2는 low 56번 | high 0번부터.
    let bits = 0b10 | (channel_bits[0] << 8) | (channel_bits[1] << 32) | (channel_bits[2] << 56);
    // p비트 2개·인덱스는 high 16번부터. p0=p1=0, 인덱스 모두 0.
    let high = (channel_bits[2] >> 8) & 0xffff;
    let mut block = [0_u8; 16];
    block[0..8].copy_from_slice(&bits.to_le_bytes());
    block[8..16].copy_from_slice(&high.to_le_bytes());
    block
}

/// 골든·회귀 테스트에 쓰는 합성 캔버스 목록.
pub(crate) fn sample_canvases() -> Vec<SampleCanvas> {
    let mut samples = Vec::new();

    let raw = fill(6 * 2 * 2, 0x11);
    samples.push(SampleCanvas {
        name: "argb4444",
        canvas: canvas(6, 2, 1, 0, 0),
        raw,
    });

    let raw = fill(3 * 2 * 4, 0x22);
    samples.push(SampleCanvas {
        name: "argb8888",
        canvas: canvas(3, 2, 2, 0, 0),
        raw,
    });

    let raw = fill(2 * 2 * 2, 0x33);
    samples.push(SampleCanvas {
        name: "argb1555",
        canvas: canvas(2, 2, 257, 0, 0),
        raw,
    });

    let raw = fill(2 * 2 * 2, 0x44);
    samples.push(SampleCanvas {
        name: "rgb565",
        canvas: canvas(2, 2, 513, 0, 0),
        raw,
    });

    // 옛 form 517: 데이터는 2x2, 화면은 32x32.
    let raw = fill(2 * 2 * 2, 0x55);
    samples.push(SampleCanvas {
        name: "rgb565_scale16",
        canvas: canvas(32, 32, 513, 4, 0),
        raw,
    });

    // DXT3: 알파 8바이트 + 색 8바이트.
    let mut dxt3 = vec![0xE4, 0x21, 0x12, 0x43, 0x34, 0x65, 0x56, 0x87];
    dxt3.extend_from_slice(&dxt_color_block());
    samples.push(SampleCanvas {
        name: "dxt3",
        canvas: canvas(4, 4, 1026, 0, 0),
        raw: dxt3,
    });

    // DXT5: a0=255, a1=0, 인덱스 0..7 반복.
    let mut dxt5 = vec![255, 0, 0x88, 0xC6, 0xFA, 0x88, 0xC6, 0xFA];
    dxt5.extend_from_slice(&dxt_color_block());
    samples.push(SampleCanvas {
        name: "dxt5",
        canvas: canvas(4, 4, 2050, 0, 0),
        raw: dxt5,
    });

    // DXT1: 4색 모드(c0 > c1). 인덱스는 0,1,2,3 반복.
    let mut dxt1 = vec![0_u8; 8];
    dxt1[0..2].copy_from_slice(&0xf800_u16.to_le_bytes()); // c0 = 빨강
    dxt1[2..4].copy_from_slice(&0x001f_u16.to_le_bytes()); // c1 = 파랑
    for byte in dxt1[4..8].iter_mut() {
        *byte = 0b11_10_01_00;
    }
    samples.push(SampleCanvas {
        name: "dxt1",
        canvas: canvas(4, 4, 4097, 0, 0),
        raw: dxt1,
    });

    // BC7: 모드 6 블록 2개(가로 8).
    let mut bc7 = Vec::new();
    bc7.extend_from_slice(&bc7_mode6_block());
    bc7.extend_from_slice(&bc7_mode1_block());
    samples.push(SampleCanvas {
        name: "bc7_modes",
        canvas: canvas(8, 4, 4098, 0, 0),
        raw: bc7,
    });

    let raw = fill(2 * 2 * 4, 0x66);
    samples.push(SampleCanvas {
        name: "rgba1010102",
        canvas: canvas(2, 2, 2562, 0, 0),
        raw,
    });

    let raw = fill(3 * 2 * 2, 0x77);
    samples.push(SampleCanvas {
        name: "r16",
        canvas: canvas(3, 2, 769, 0, 0),
        raw,
    });

    let raw = fill(2 * 2, 0x88);
    samples.push(SampleCanvas {
        name: "a8",
        canvas: canvas(2, 2, 2304, 0, 0),
        raw,
    });

    // RGBA32Float: 0, 0.25, 0.5, 1.0 / 1/3 …
    let mut raw = Vec::new();
    for value in [0.0_f32, 0.25, 0.5, 1.0, 1.0 / 3.0, 0.75, 0.9, 0.1] {
        raw.extend_from_slice(&value.to_le_bytes());
    }
    samples.push(SampleCanvas {
        name: "rgba32float",
        canvas: canvas(2, 1, 4100, 0, 0),
        raw,
    });

    // 다중 페이지(2페이지): 페이지마다 다른 픽셀.
    let mut raw = fill(2 * 2 * 2, 0x99);
    raw.extend_from_slice(&fill(2 * 2 * 2, 0xAA));
    samples.push(SampleCanvas {
        name: "argb1555_pages2",
        canvas: canvas(2, 2, 257, 0, 2),
        raw,
    });

    samples
}

/// 골든 리포트용 FNV-1a 64(파일이 조용히 바뀌었는지만 본다).
pub(crate) fn fnv1a64(bytes: &[u8]) -> u64 {
    let mut hash = 0xcbf2_9ce4_8422_2325_u64;
    for byte in bytes {
        hash ^= u64::from(*byte);
        hash = hash.wrapping_mul(0x0000_0100_0000_01b3);
    }
    hash
}
