//! PKG1 디렉터리 트리(WZ-01).
//!
//! 키 종류 판별 → 버전/해시 탐색 → 오프셋 검증 → 노드 이름 복호 순서는 원본
//! `Wz_File.GetDirTree`와 `Compatibility/WzVersionVerifier.cs`를 따랐다.

use super::*;

/// PKG1 파일 하나를 열어 트리를 만든다(이미지 노드에는 `file_index`를 새긴다).
pub(super) fn open_pkg1_file(
    path: &Path,
    mut header: WzHeader,
    file_index: u16,
) -> Result<OpenedTree> {
    let mut file = File::open(path)?;
    let pre = pre_read(
        &mut file,
        header.data_start,
        header.file_size,
        header.encver_missing,
    )?;

    let key_kind = match &pre.first_string {
        Some((raw, encoding)) => detect_key_kind(raw, *encoding).ok_or_else(|| {
            WzError::Crypto(format!(
                "{}: 디렉터리 문자열 키를 판별하지 못했다 (첫 문자열 {}바이트, {encoding:?})",
                path.display(),
                raw.len()
            ))
        })?,
        None => KeyKind::Unknown,
    };

    let mut cipher = match key_kind {
        KeyKind::Unknown => DirCipher::Identity,
        other => DirCipher::for_kind(other)?,
    };

    let (wz_version, hash_version) = detect_version_and_hash(&header, &pre)?;
    let header_len = header.header_size as u32;
    let calc = Pkg1OffsetCalc {
        header_len,
        hash_version,
    };
    header.wz_version = Some(wz_version);

    let mut cursor = DirCursor::new(&mut file, header.data_start, header.file_size);
    let name = path.file_name().map_or_else(
        || "WZ".to_owned(),
        |name| name.to_string_lossy().into_owned(),
    );
    let mut root = WzNode::directory(name);
    let mut image_count = 0;
    let mut budget = MAX_NODES;
    read_dir_tree(
        &mut cursor,
        &mut root,
        &mut cipher,
        calc,
        header.encver_missing,
        file_index,
        0,
        &mut budget,
        &mut image_count,
    )?;

    Ok(OpenedTree {
        header,
        root,
        key_kind,
        image_count,
    })
}

/// PKG1 이미지 오프셋 계산(`Pkg1OffsetCalc`).
#[derive(Debug, Clone, Copy)]
pub(super) struct Pkg1OffsetCalc {
    pub(super) header_len: u32,
    pub(super) hash_version: u32,
}

impl Pkg1OffsetCalc {
    /// 해시된 오프셋을 실제 파일 오프셋으로 바꾼다(원본과 같은 32비트 래핑 연산).
    fn calc(&self, file_position: u32, hashed_offset: u32) -> u32 {
        let mut offset = file_position.wrapping_sub(self.header_len);
        offset = !offset;
        offset = offset.wrapping_mul(self.hash_version);
        offset = offset.wrapping_sub(0x581C_3F6D);
        let distance = offset & 0x1F;
        let rotated = offset.rotate_left(distance);
        (rotated ^ hashed_offset).wrapping_add(self.header_len.wrapping_mul(2))
    }
}

/// 원본 `WzVersionHasher.ComputePkg1HashVersion` (힙 할당 없이 스택 버퍼 사용).
pub(crate) fn compute_pkg1_hash_version(version: i32) -> u32 {
    let mut buf = [0_u8; 16];
    let mut pos = buf.len();
    let negative = version < 0;
    let mut mag = version.unsigned_abs();
    if mag == 0 {
        pos -= 1;
        buf[pos] = b'0';
    } else {
        while mag > 0 {
            pos -= 1;
            buf[pos] = b'0' + (mag % 10) as u8;
            mag /= 10;
        }
    }
    if negative {
        pos -= 1;
        buf[pos] = b'-';
    }
    let mut sum = 0_u32;
    for &byte in &buf[pos..] {
        sum = sum.wrapping_shl(5);
        sum = sum.wrapping_add(u32::from(byte).wrapping_add(1));
    }
    sum
}

/// 원본 `Pkg1VersionIterator.CalcEncryptedVersion`.
pub(crate) fn encrypted_version_byte(hash_version: u32) -> u8 {
    let mut value = 0xff_u8;
    for shift in [24, 16, 8, 0] {
        value ^= ((hash_version >> shift) & 0xff) as u8;
    }
    value
}

/// encver에 맞는 wz 버전 후보(오름차순).
pub(super) fn version_candidates(encver: u8) -> Vec<i32> {
    (0..=0x7fff)
        .filter(|version| encrypted_version_byte(compute_pkg1_hash_version(*version)) == encver)
        .collect()
}

/// 오프셋 검증을 통과하는 첫 후보의 (wz 버전, 해시 버전)을 고른다.
///
/// 원본 `WzFormatDetector`는 encver와 일치하는 버전들을 오름차순으로 시도하며,
/// 각 후보의 이미지 오프셋이 파일 범위·디렉터리 경계·상호 비겹침을 만족하는지 본다.
fn detect_version_and_hash(header: &WzHeader, pre: &PreRead) -> Result<(i32, u32)> {
    if header.encver_missing {
        return Ok((777, compute_pkg1_hash_version(777)));
    }

    let encver = header
        .encver
        .ok_or_else(|| WzError::Format("PKG1 encver가 없다".to_owned()))? as u8;
    let candidates = version_candidates(encver);
    if candidates.is_empty() {
        return Err(WzError::Format(format!(
            "encver {encver:#04x}에 해당하는 wz 버전을 찾지 못했다"
        )));
    }

    for version in candidates {
        let hash_version = compute_pkg1_hash_version(version);
        let calc = Pkg1OffsetCalc {
            header_len: header.header_size as u32,
            hash_version,
        };
        if pre.nodes.is_empty() || validate_offsets(&pre.nodes, header, pre.dir_end, calc) {
            return Ok((version, hash_version));
        }
    }

    Err(WzError::Format(
        "PKG1 이미지 오프셋 검증을 통과하는 버전이 없다(손상된 파일일 수 있다)".to_owned(),
    ))
}

/// 원본 `WzFormatDetector.ValidateOffsets`의 PKG1 부분.
pub(super) fn validate_offsets(
    nodes: &[PreNode],
    header: &WzHeader,
    dir_end: u64,
    calc: Pkg1OffsetCalc,
) -> bool {
    let file_len = header.file_size;
    let dir_start = header.data_start;
    let mut ranges: Vec<(u64, u64)> = Vec::new();

    for node in nodes {
        let offset = u64::from(calc.calc(node.position, node.hashed));
        match node.node_type {
            0x02 | 0x04 => {
                if node.data_length < 0 {
                    return false;
                }
                let length = node.data_length as u64;
                if offset < dir_end || offset.saturating_add(length) > file_len {
                    return false;
                }
                ranges.push((offset, offset.saturating_add(length)));
            }
            0x03 => {
                if offset < dir_start || offset.saturating_add(1) > dir_end {
                    return false;
                }
                ranges.push((offset, offset.saturating_add(1)));
            }
            _ => return false,
        }
    }

    ranges.sort_unstable();
    ranges.windows(2).all(|pair| pair[0].1 <= pair[1].0)
}

/// 디렉터리 구조 사전 읽기 결과(복호 없이).
#[derive(Debug)]
struct PreRead {
    nodes: Vec<PreNode>,
    first_string: Option<(Vec<u8>, StringEncoding)>,
    first_offset_name: Option<i32>,
    dir_end: u64,
}

/// 사전 읽기에서 기록하는 엔트리 하나.
#[derive(Debug)]
pub(super) struct PreNode {
    pub(super) node_type: u8,
    pub(super) data_length: i32,
    pub(super) position: u32,
    pub(super) hashed: u32,
}

fn pre_read(
    file: &mut File,
    dir_start: u64,
    file_len: u64,
    encver_missing: bool,
) -> Result<PreRead> {
    let mut cursor = DirCursor::new(file, dir_start, file_len);
    let mut result = PreRead {
        nodes: Vec::new(),
        first_string: None,
        first_offset_name: None,
        dir_end: dir_start,
    };
    let mut budget = MAX_NODES;
    pre_read_tree(&mut cursor, &mut result, 0, &mut budget)?;
    result.dir_end = cursor.absolute();
    if result.first_string.is_none()
        && let Some(stored) = result.first_offset_name
    {
        let adjust = if encver_missing { 2_i64 } else { -1_i64 };
        let target = i64::from(stored) + adjust;
        if target < 0 {
            return Err(WzError::Format(format!(
                "이름 오프셋이 음수다: {stored}{adjust:+}"
            )));
        }
        let (raw, encoding) = cursor.read_string_raw_at(target as u64)?;
        if !raw.is_empty() {
            result.first_string = Some((raw, encoding));
        }
    }
    Ok(result)
}

fn pre_read_tree(
    cursor: &mut DirCursor<'_>,
    result: &mut PreRead,
    depth: usize,
    budget: &mut usize,
) -> Result<()> {
    if depth > MAX_DEPTH {
        return Err(WzError::Format(format!(
            "디렉터리 중첩이 상한({MAX_DEPTH})을 넘는다"
        )));
    }

    let count = cursor.read_compressed_i32()?;
    if count < 0 {
        return Err(WzError::Format(format!(
            "디렉터리 엔트리 수가 음수다: {count}"
        )));
    }
    let count = count as u64;
    if count > cursor.remaining() / MIN_ENTRY_BYTES + 1 {
        return Err(WzError::Format(format!(
            "디렉터리 엔트리 수가 남은 데이터와 맞지 않는다(사전 읽기): {count} (pos={:#x}, start={:#x}, rel={}, 남은 {}바이트)",
            cursor.absolute(),
            cursor.start(),
            cursor.position(),
            cursor.remaining()
        )));
    }
    if count > *budget as u64 {
        return Err(WzError::Format("노드 수가 상한을 넘는다".to_owned()));
    }

    let mut dir_count = 0_u64;
    for _ in 0..count {
        *budget = budget
            .checked_sub(1)
            .ok_or_else(|| WzError::Format("노드 수가 상한을 넘는다".to_owned()))?;

        let node_type = cursor.read_u8()?;
        match node_type {
            0x02 => {
                let stored = cursor.read_i32()?;
                if result.first_offset_name.is_none() {
                    result.first_offset_name = Some(stored);
                }
            }
            0x03 | 0x04 => {
                if result.first_string.is_none() {
                    let (raw, encoding) = cursor.read_string_raw()?;
                    if !raw.is_empty() {
                        result.first_string = Some((raw, encoding));
                    }
                } else {
                    cursor.skip_string()?;
                }
            }
            other => {
                return Err(WzError::Format(format!(
                    "디렉터리에 알 수 없는 노드 타입이 있다: {other:#04x}"
                )));
            }
        }

        let data_length = cursor.read_compressed_i32()?;
        let _checksum = cursor.read_compressed_i32()?;
        let position = u32::try_from(cursor.absolute())
            .map_err(|_| WzError::Format("파일 오프셋이 4GB를 넘는다".to_owned()))?;
        let hashed = cursor.read_u32()?;

        result.nodes.push(PreNode {
            node_type,
            data_length,
            position,
            hashed,
        });
        if node_type == 0x03 {
            dir_count += 1;
        }
    }

    for _ in 0..dir_count {
        pre_read_tree(cursor, result, depth + 1, budget)?;
    }
    Ok(())
}

/// 실제 트리 읽기. 이미지 노드는 엔트리 순서대로, 디렉터리는 그 뒤에 붙인다(원본과 같다).
#[allow(clippy::too_many_arguments)]
fn read_dir_tree(
    cursor: &mut DirCursor<'_>,
    parent: &mut WzNode,
    cipher: &mut DirCipher,
    calc: Pkg1OffsetCalc,
    encver_missing: bool,
    file_index: u16,
    depth: usize,
    budget: &mut usize,
    image_count: &mut usize,
) -> Result<()> {
    if depth > MAX_DEPTH {
        return Err(WzError::Format(format!(
            "디렉터리 중첩이 상한({MAX_DEPTH})을 넘는다"
        )));
    }

    let count = cursor.read_compressed_i32()?;
    if count < 0 {
        return Err(WzError::Format(format!(
            "디렉터리 엔트리 수가 음수다: {count}"
        )));
    }
    let count = count as u64;
    if count > cursor.remaining() / MIN_ENTRY_BYTES + 1 {
        return Err(WzError::Format(format!(
            "디렉터리 엔트리 수가 남은 데이터와 맞지 않는다(트리 읽기): {count} (위치 {:#x}, 남은 {}바이트)",
            cursor.absolute(),
            cursor.remaining()
        )));
    }
    if count > *budget as u64 {
        return Err(WzError::Format("노드 수가 상한을 넘는다".to_owned()));
    }

    let mut directories: Vec<DirEntry> = Vec::new();

    for _ in 0..count {
        *budget = budget
            .checked_sub(1)
            .ok_or_else(|| WzError::Format("노드 수가 상한을 넘는다".to_owned()))?;

        let node_type = cursor.read_u8()?;
        let name = match node_type {
            0x02 => {
                let stored = cursor.read_i32()?;
                let adjust = if encver_missing { 2_i64 } else { -1_i64 };
                let target = i64::from(stored) + adjust;
                if target < 0 {
                    return Err(WzError::Format(format!(
                        "이름 오프셋이 음수다: {stored}{adjust:+}"
                    )));
                }
                cursor.read_string_at(target as u64, cipher)?
            }
            0x03 | 0x04 => cursor.read_string(cipher)?,
            other => {
                return Err(WzError::Format(format!(
                    "디렉터리에 알 수 없는 노드 타입이 있다: {other:#04x}"
                )));
            }
        };

        let size = cursor.read_compressed_i32()?;
        let checksum = cursor.read_compressed_i32()?;
        let position = u32::try_from(cursor.absolute())
            .map_err(|_| WzError::Format("파일 오프셋이 4GB를 넘는다".to_owned()))?;
        let hashed_offset = cursor.read_u32()?;
        let offset = calc.calc(position, hashed_offset);

        match node_type {
            0x02 | 0x04 => {
                parent.push(WzNode::new(
                    name,
                    WzValue::Image(WzImageRef {
                        offset,
                        size,
                        checksum,
                        hashed_offset,
                        hashed_offset_position: position,
                        file_index,
                    }),
                ));
                *image_count += 1;
            }
            0x03 => directories.push(DirEntry {
                name,
                _size: size,
                _checksum: checksum,
                _hashed_offset: hashed_offset,
                _position: position,
                _offset: offset,
            }),
            other => {
                return Err(WzError::Format(format!(
                    "디렉터리에 알 수 없는 노드 타입이 있다: {other:#04x}"
                )));
            }
        }
    }

    for directory in directories {
        parent.push(WzNode::directory(directory.name));
        let index = parent.children.len() - 1;
        read_dir_tree(
            cursor,
            &mut parent.children[index],
            cipher,
            calc,
            encver_missing,
            file_index,
            depth + 1,
            budget,
            image_count,
        )?;
    }

    Ok(())
}

/// 디렉터리 엔트리(트리 구성용 메타데이터 — 지금은 노드 이름만 쓴다).
#[derive(Debug)]
struct DirEntry {
    name: String,
    _size: i32,
    _checksum: i32,
    _hashed_offset: u32,
    _position: u32,
    _offset: u32,
}
