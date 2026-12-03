//! BC7 블록 압축 해제(스칼라 경로).
//!
//! 원본 `Utilities/ImageCodec.cs`의 `BC7Decomp`를 옮겼다. 그 원 출처는
//! richgel999/bc7enc_rdo의 `bc7decomp.cpp`(MIT)이고, 원본도 **SIMD 없는 경로와 같은 결과**를
//! 내도록 되어 있으므로 여기서는 스칼라 경로만 옮긴다(비트 연산 결과는 두 경로가 동일하다).
//!
//! # 출력
//!
//! 4x4 블록 하나를 `[[u8; 4]; 16]`(RGBA)로 채운다. 호출자가 화면 좌표로 배치한다.
//!
//! # 이식 메모
//!
//! * C# `ulong` 시프트는 64 이상이면 0이지만 Rust는(디버그에서) 패닉이다. 그래서 시프트는
//!   [`shr`]를 거친다.
//! * 모드 판별은 블록 첫 바이트 → [`tables::FIRST_BYTE_TO_MODE`] 표(원본과 같다).
//! * 모드 0~7만 있고 모드 8(표에서 1바이트 모드)은 표 값 0으로 떨어져 모드 0으로 처리된다
//!   (원본과 같은 동작).

use super::bc7_tables as tables;

/// 64비트 시프트(C# `ulong >>` 의미: 64 이상이면 0).
#[inline]
fn shr(value: u64, bits: u32) -> u64 {
    if bits >= 64 { 0 } else { value >> bits }
}

/// 64비트 왼쪽 시프트(C# `ulong <<` 의미).
#[inline]
fn shl(value: u64, bits: u32) -> u64 {
    if bits >= 64 { 0 } else { value << bits }
}

/// 4x4 블록 하나를 디코드한다. 결과는 RGBA 순서다.
pub(super) fn unpack_block(block: &[u8], pixels: &mut [[u8; 4]; 16]) -> bool {
    if block.len() < 16 {
        *pixels = [[0, 0, 0, 0]; 16];
        return false;
    }
    let low = u64::from_le_bytes([
        block[0], block[1], block[2], block[3], block[4], block[5], block[6], block[7],
    ]);
    let high = u64::from_le_bytes([
        block[8], block[9], block[10], block[11], block[12], block[13], block[14], block[15],
    ]);

    let mode = tables::FIRST_BYTE_TO_MODE[usize::from(block[0])];
    match mode {
        0 | 2 => unpack_mode0_2(mode, low, high, pixels),
        1 | 3 | 7 => unpack_mode1_3_7(mode, low, high, pixels),
        4 | 5 => unpack_mode4_5(mode, low, high, pixels),
        6 => unpack_mode6(low, high, pixels),
        _ => {
            *pixels = [[0, 0, 0, 0]; 16];
            return false;
        }
    }
    true
}

/// 원본 `bc7_dequant(val, pbit, val_bits)`.
#[inline]
fn dequant_pbit(value: u32, pbit: u32, val_bits: u32) -> u8 {
    let total = val_bits + 1;
    let mut val = (value << 1) | (pbit & 1);
    val <<= 8 - total;
    val |= val >> total;
    (val & 0xff) as u8
}

/// 원본 `bc7_dequant(val, val_bits)`.
#[inline]
fn dequant(value: u32, val_bits: u32) -> u8 {
    let mut val = value;
    val <<= 8 - val_bits;
    val |= val >> val_bits;
    (val & 0xff) as u8
}

#[inline]
fn interp(low: u8, high: u8, weight: u32, weight_bits: u32) -> u8 {
    let table: &[u32] = match weight_bits {
        2 => &tables::WEIGHTS2,
        3 => &tables::WEIGHTS3,
        _ => &tables::WEIGHTS4,
    };
    let w = table[weight as usize];
    let l = u32::from(low);
    let h = u32::from(high);
    ((l * (64 - w) + h * w + 32) >> 6) as u8
}

/// 원본 `insert_weight_zero`: `offset` 위치의 가중치 비트를 0으로 만들고 비트를 한 칸 민다.
#[inline]
fn insert_weight_zero(index_bits: &mut u64, bits_per_index: u32, offset: u32) {
    let low_bits = (1_u64 << ((bits_per_index * (offset + 1)) - 1)) - 1;
    let high_bits = !low_bits;
    *index_bits = ((*index_bits & high_bits) << 1) | (*index_bits & low_bits);
}

fn unpack_mode0_2(mode: u8, low: u64, high: u64, pixels: &mut [[u8; 4]; 16]) {
    const ENDPOINTS: usize = 6;
    const COMPS: usize = 3;
    let weight_bits = if mode == 0 { 3 } else { 2 };
    let weight_mask = (1_u32 << weight_bits) - 1;
    let endpoint_bits = if mode == 0 { 4 } else { 5 };
    let endpoint_mask = (1_u64 << endpoint_bits) - 1;
    let pbits = if mode == 0 { 6 } else { 0 };
    let weight_vals = 1_usize << weight_bits;
    let part_bits = if mode == 0 { 4 } else { 6 };
    let part_mask = (1_u64 << part_bits) - 1;

    let part = (shr(low, u32::from(mode) + 1) & part_mask) as usize;

    let channel_chunks = if mode == 0 {
        [shr(low, 5), shr(low, 29), shr(low, 53) | shl(high, 11)]
    } else {
        [shr(low, 9), shr(low, 39) | shl(high, 25), shr(high, 5)]
    };

    let mut endpoints = [[0_u8; 4]; ENDPOINTS];
    for c in 0..COMPS {
        let mut chunk = channel_chunks[c];
        for endpoint in endpoints.iter_mut() {
            endpoint[c] = (chunk & endpoint_mask) as u8;
            chunk >>= endpoint_bits;
        }
    }

    let mut pbit_table = [0_u32; 6];
    if mode == 0 {
        let bits = ((shr(high, 13)) & 0xff) as u8;
        for (p, value) in pbit_table.iter_mut().enumerate() {
            *value = u32::from((bits >> p) & 1);
        }
    }

    let mut weights_chunk = shr(high, 67 - 16 * weight_bits);
    insert_weight_zero(&mut weights_chunk, weight_bits, 0);
    let anchor_first = tables::ANCHOR_THIRD_SUBSET_1[part].min(tables::ANCHOR_THIRD_SUBSET_2[part]);
    let anchor_second =
        tables::ANCHOR_THIRD_SUBSET_1[part].max(tables::ANCHOR_THIRD_SUBSET_2[part]);
    insert_weight_zero(&mut weights_chunk, weight_bits, u32::from(anchor_first));
    insert_weight_zero(&mut weights_chunk, weight_bits, u32::from(anchor_second));

    let mut weights = [0_u32; 16];
    for weight in &mut weights {
        *weight = (weights_chunk & u64::from(weight_mask)) as u32;
        weights_chunk >>= weight_bits;
    }

    for (e, endpoint) in endpoints.iter_mut().enumerate() {
        for (c, channel) in endpoint.iter_mut().enumerate() {
            *channel = if c == 3 {
                255
            } else if pbits != 0 {
                dequant_pbit(u32::from(*channel), pbit_table[e], endpoint_bits)
            } else {
                dequant(u32::from(*channel), endpoint_bits)
            };
        }
    }

    // block_colors[subset][weight] (subset 최대 3, weight 최대 8).
    let mut block_colors = [[0_u8; 4]; 3 * 8];
    for subset in 0..3 {
        for weight in 0..weight_vals {
            for c in 0..COMPS {
                block_colors[subset * 8 + weight][c] = interp(
                    endpoints[subset * 2][c],
                    endpoints[subset * 2 + 1][c],
                    weight as u32,
                    weight_bits,
                );
            }
            block_colors[subset * 8 + weight][3] = 255;
        }
    }

    for (i, pixel) in pixels.iter_mut().enumerate() {
        let subset = usize::from(tables::PARTITION3[part * 16 + i]);
        *pixel = block_colors[subset * 8 + weights[i] as usize];
    }
}

fn unpack_mode1_3_7(mode: u8, low: u64, high: u64, pixels: &mut [[u8; 4]; 16]) {
    const ENDPOINTS: usize = 4;
    let comps = if mode == 7 { 4 } else { 3 };
    let weight_bits = if mode == 1 { 3 } else { 2 };
    let weight_mask = (1_u32 << weight_bits) - 1;
    let endpoint_bits = match mode {
        7 => 5,
        1 => 6,
        _ => 7,
    };
    let endpoint_mask = (1_u64 << endpoint_bits) - 1;
    let pbits = if mode == 1 { 2 } else { 4 };
    let shared_pbits = mode == 1;
    let weight_vals = 1_usize << weight_bits;

    let part = (shr(low, u32::from(mode) + 1) & 0x3f) as usize;

    let mut channel_chunks = [0_u64; 4];
    let p_read_chunk;
    let mut weight_chunk;
    channel_chunks[0] = shr(low, u32::from(mode) + 7);
    match mode {
        1 => {
            channel_chunks[1] = shr(low, 32);
            channel_chunks[2] = shr(low, 56) | shl(high, 8);
            p_read_chunk = shr(high, 16);
            weight_chunk = shr(high, 18);
        }
        3 => {
            channel_chunks[1] = shr(low, 38) | shl(high, 26);
            channel_chunks[2] = shr(high, 2);
            p_read_chunk = shr(high, 30);
            weight_chunk = shr(high, 34);
        }
        _ => {
            channel_chunks[1] = shr(low, 34);
            channel_chunks[2] = shr(low, 54) | shl(high, 10);
            channel_chunks[3] = shr(high, 10);
            p_read_chunk = shr(high, 30);
            weight_chunk = shr(high, 34);
        }
    }

    let mut endpoints = [[0_u8; 4]; ENDPOINTS];
    for c in 0..comps {
        let mut chunk = channel_chunks[c];
        for endpoint in endpoints.iter_mut() {
            endpoint[c] = (chunk & endpoint_mask) as u8;
            chunk >>= endpoint_bits;
        }
    }

    let mut pbit_table = [0_u32; 4];
    for (p, value) in pbit_table.iter_mut().enumerate().take(pbits as usize) {
        *value = ((p_read_chunk >> p) & 1) as u32;
    }

    insert_weight_zero(&mut weight_chunk, weight_bits, 0);
    insert_weight_zero(
        &mut weight_chunk,
        weight_bits,
        u32::from(tables::ANCHOR_SECOND_SUBSET[part]),
    );

    let mut weights = [0_u32; 16];
    for weight in &mut weights {
        *weight = (weight_chunk & u64::from(weight_mask)) as u32;
        weight_chunk >>= weight_bits;
    }

    for (e, endpoint) in endpoints.iter_mut().enumerate() {
        for (c, channel) in endpoint.iter_mut().enumerate() {
            *channel = if mode != 7 && c == 3 {
                255
            } else {
                let pbit = pbit_table[if shared_pbits { e >> 1 } else { e }];
                dequant_pbit(u32::from(*channel), pbit, endpoint_bits)
            };
        }
    }

    let mut block_colors = [[0_u8; 4]; 2 * 8];
    for subset in 0..2 {
        for weight in 0..weight_vals {
            for c in 0..comps {
                block_colors[subset * 8 + weight][c] = interp(
                    endpoints[subset * 2][c],
                    endpoints[subset * 2 + 1][c],
                    weight as u32,
                    weight_bits,
                );
            }
            if comps == 3 {
                block_colors[subset * 8 + weight][3] = 255;
            }
        }
    }

    for (i, pixel) in pixels.iter_mut().enumerate() {
        let subset = usize::from(tables::PARTITION2[part * 16 + i]);
        *pixel = block_colors[subset * 8 + weights[i] as usize];
    }
}

fn unpack_mode4_5(mode: u8, low: u64, high: u64, pixels: &mut [[u8; 4]; 16]) {
    const ENDPOINTS: usize = 2;
    let weight_bits = 2_u32;
    let weight_mask = (1_u32 << weight_bits) - 1;
    let a_weight_bits = if mode == 4 { 3 } else { 2 };
    let a_weight_mask = (1_u32 << a_weight_bits) - 1;
    let endpoint_bits = if mode == 4 { 5 } else { 7 };
    let endpoint_mask = (1_u64 << endpoint_bits) - 1;
    let a_endpoint_bits = if mode == 4 { 6 } else { 8 };
    let a_endpoint_mask = (1_u64 << a_endpoint_bits) - 1;

    let comp_rot = ((shr(low, u32::from(mode) + 1)) & 0x3) as u32;
    let index_mode = if mode == 4 {
        (shr(low, 7) & 1) as u32
    } else {
        0
    };

    let color_read_bits = shr(low, 8);

    let mut endpoints = [[0_u8; 4]; ENDPOINTS];
    let mut bits = color_read_bits;
    for c in 0..3 {
        for endpoint in endpoints.iter_mut() {
            endpoint[c] = (bits & endpoint_mask) as u8;
            bits >>= endpoint_bits;
        }
    }
    endpoints[0][3] = (bits & endpoint_mask) as u8;

    let (rgb_weights_chunk, a_weights_chunk) = if mode == 4 {
        endpoints[0][3] = (bits & a_endpoint_mask) as u8;
        endpoints[1][3] = ((bits >> a_endpoint_bits) & a_endpoint_mask) as u8;
        (shr(low, 50) | shl(high, 14), shr(high, 17))
    } else {
        endpoints[0][3] = (bits & a_endpoint_mask) as u8;
        endpoints[1][3] = ((shr(low, 58) | shl(high, 6)) & a_endpoint_mask) as u8;
        (shr(high, 2), shr(high, 33))
    };

    let mut rgb_chunk = rgb_weights_chunk;
    let mut alpha_chunk = a_weights_chunk;
    insert_weight_zero(&mut rgb_chunk, weight_bits, 0);
    insert_weight_zero(&mut alpha_chunk, a_weight_bits, 0);

    let weight_bit_table = if index_mode != 0 {
        [a_weight_bits, weight_bits]
    } else {
        [weight_bits, a_weight_bits]
    };
    let weight_mask_table = if index_mode != 0 {
        [a_weight_mask, weight_mask]
    } else {
        [weight_mask, a_weight_mask]
    };

    if index_mode != 0 {
        core::mem::swap(&mut alpha_chunk, &mut rgb_chunk);
    }

    let mut weights = [0_u32; 16];
    for weight in &mut weights {
        *weight = (rgb_chunk & u64::from(weight_mask_table[0])) as u32;
        rgb_chunk >>= weight_bit_table[0];
    }

    let mut alpha_weights = [0_u32; 16];
    for weight in &mut alpha_weights {
        *weight = (alpha_chunk & u64::from(weight_mask_table[1])) as u32;
        alpha_chunk >>= weight_bit_table[1];
    }

    for endpoint in endpoints.iter_mut() {
        for (c, channel) in endpoint.iter_mut().enumerate() {
            let bits = if c == 3 {
                a_endpoint_bits
            } else {
                endpoint_bits
            };
            *channel = dequant(u32::from(*channel), bits);
        }
    }

    let mut block_colors = [[0_u8; 4]; 8];
    for (weight, color) in block_colors
        .iter_mut()
        .enumerate()
        .take(1_usize << weight_bit_table[0])
    {
        for (c, channel) in color.iter_mut().enumerate().take(3) {
            *channel = interp(
                endpoints[0][c],
                endpoints[1][c],
                weight as u32,
                weight_bit_table[0],
            );
        }
    }
    for (weight, color) in block_colors
        .iter_mut()
        .enumerate()
        .take(1_usize << weight_bit_table[1])
    {
        color[3] = interp(
            endpoints[0][3],
            endpoints[1][3],
            weight as u32,
            weight_bit_table[1],
        );
    }

    for (i, pixel) in pixels.iter_mut().enumerate() {
        let mut value = block_colors[weights[i] as usize];
        value[3] = block_colors[alpha_weights[i] as usize][3];
        if comp_rot >= 1 {
            let channel = (comp_rot as usize) - 1;
            value.swap(channel, 3);
        }
        *pixel = value;
    }
}

fn unpack_mode6(low: u64, high: u64, pixels: &mut [[u8; 4]; 16]) {
    let r0 = shr(low, 7) & 0x7f;
    let r1 = shr(low, 14) & 0x7f;
    let g0 = shr(low, 21) & 0x7f;
    let g1 = shr(low, 28) & 0x7f;
    let b0 = shr(low, 35) & 0x7f;
    let b1 = shr(low, 42) & 0x7f;
    let a0 = shr(low, 49) & 0x7f;
    let a1 = shr(low, 56) & 0x7f;
    let p0 = shr(low, 63) & 0x1;
    let p1 = high & 0x1;

    let end0 = [
        ((r0 << 1) | p0) as u8,
        ((g0 << 1) | p0) as u8,
        ((b0 << 1) | p0) as u8,
        ((a0 << 1) | p0) as u8,
    ];
    let end1 = [
        ((r1 << 1) | p1) as u8,
        ((g1 << 1) | p1) as u8,
        ((b1 << 1) | p1) as u8,
        ((a1 << 1) | p1) as u8,
    ];

    let mut values = [[0_u8; 4]; 16];
    for (i, value) in values.iter_mut().enumerate() {
        for c in 0..4 {
            value[c] = interp(end0[c], end1[c], i as u32, 4);
        }
    }

    // 인덱스 비트: 행마다 4비트 × 4개(첫 열은 3비트).
    let mut index = [
        0_u64, 0_u64, 0_u64, 0_u64, 0_u64, 0_u64, 0_u64, 0_u64, 0_u64, 0_u64, 0_u64, 0_u64, 0_u64,
        0_u64, 0_u64, 0_u64,
    ];
    index[0] = shr(high, 1) & 0x07;
    index[1] = shr(high, 4) & 0x0f;
    index[2] = shr(high, 8) & 0x0f;
    index[3] = shr(high, 12) & 0x0f;
    index[4] = shr(high, 16) & 0x0f;
    index[5] = shr(high, 20) & 0x0f;
    index[6] = shr(high, 24) & 0x0f;
    index[7] = shr(high, 28) & 0x0f;
    index[8] = shr(high, 32) & 0x0f;
    index[9] = shr(high, 36) & 0x0f;
    index[10] = shr(high, 40) & 0x0f;
    index[11] = shr(high, 44) & 0x0f;
    index[12] = shr(high, 48) & 0x0f;
    index[13] = shr(high, 52) & 0x0f;
    index[14] = shr(high, 56) & 0x0f;
    index[15] = shr(high, 60) & 0x0f;

    for (pixel, value) in pixels.iter_mut().zip(index.iter()) {
        *pixel = values[*value as usize];
    }
}
