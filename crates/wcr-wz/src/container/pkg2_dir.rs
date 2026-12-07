//! PKG2 KMST1208 디렉터리 트리(WZ-04).
//!
//! 모든 필드가 위치 의존 키로 암호화되어 있어 `crate::pkg2`의 키로 이름·길이·오프셋을 푼다.

use super::*;

/// PKG2 KMST1208 파일 하나를 열어 트리를 만든다.
///
/// 디렉터리의 모든 필드가 위치 의존 키로 암호화되어 있다([`crate::pkg2`]). 이미지 본문의 키는
/// 파일마다 다를 수 있어 여기서는 [`KeyKind::Unknown`]으로 두고, 이미지를 열 때 판별한다
/// (원본 `Wz_Image.TryDetectEnc`와 같은 BMS→KMS→GMS 순서).
pub(super) fn open_pkg2_file(path: &Path, header: WzHeader, file_index: u16) -> Result<OpenedTree> {
    let profile = header.pkg2_kmst1208.ok_or_else(|| {
        WzError::Unsupported(format!("{}: PKG2 KMST1208 헤더가 없다", path.display()))
    })?;
    let keys = Kmst1208Keys::from_header(&profile);

    let mut file = File::open(path)?;
    let mut cursor = DirCursor::new(&mut file, header.data_start, header.file_size);
    let name = path.file_name().map_or_else(
        || "WZ".to_owned(),
        |name| name.to_string_lossy().into_owned(),
    );
    let mut root = WzNode::directory(name);
    let mut image_count = 0;
    let mut budget = MAX_NODES;
    read_dir_tree_pkg2(
        &mut cursor,
        &mut root,
        &keys,
        file_index,
        0,
        &mut budget,
        &mut image_count,
    )?;

    Ok(OpenedTree {
        header,
        root,
        key_kind: KeyKind::Unknown,
        image_count,
    })
}

/// PKG2 KMST1208 디렉터리 블록 하나를 읽는다.
///
/// 원본 `Wz_File.ReadDirTreePkg2` + `Pkg2DirTreeReadRule1208`:
///
/// * 엔트리 수: 64비트 암축 정수 → 키로 복호(엔트리 순서는 필드 순서 `타입→체크섬→이름→길이`).
/// * 모든 오프셋 필드를 다 읽은 **뒤에** 엔트리와 짝을 맺는다(짝은 **거꾸로** — `ReverseOffsetOrder`).
/// * 이미지 노드는 먼저 붙이고, 디렉터리는 그 뒤에 재귀한다(원본 `GetDirTree`와 같은 순서).
fn read_dir_tree_pkg2(
    cursor: &mut DirCursor<'_>,
    parent: &mut WzNode,
    keys: &Kmst1208Keys,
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

    let encrypted_count = cursor.read_compressed_i64()?;
    let count = keys.decrypt_entry_count(encrypted_count)?;
    if count as u64 > cursor.remaining() / MIN_ENTRY_BYTES_PKG2 + 1 {
        return Err(WzError::Format(format!(
            "PKG2 디렉터리 엔트리 수가 남은 데이터와 맞지 않는다: {count} (위치 {:#x}, 남은 {}바이트)",
            cursor.absolute(),
            cursor.remaining()
        )));
    }
    if count > *budget {
        return Err(WzError::Format(format!(
            "PKG2 디렉터리 엔트리 수({count})가 남은 노드 상한({budget})을 넘는다"
        )));
    }

    let mut entries: Vec<Pkg2Entry> = Vec::with_capacity(count.min(4096));
    for _ in 0..count {
        *budget = budget
            .checked_sub(1)
            .ok_or_else(|| WzError::Format("노드 수가 상한을 넘는다".to_owned()))?;

        let type_position = position_u32(cursor)?;
        let encrypted_type = cursor.read_u8()?;
        let node_type = keys.decrypt_node_type(type_position, encrypted_type);
        if node_type != 0x03 && node_type != 0x04 {
            return Err(WzError::Format(format!(
                "PKG2 디렉터리에 알 수 없는 노드 타입이 있다: {node_type:#04x} (위치 {type_position:#x})"
            )));
        }

        let checksum_position = position_u32(cursor)?;
        let encrypted_checksum = cursor.read_compressed_i32()?;
        let checksum = keys.decrypt_field(checksum_position, encrypted_checksum);

        let name = read_pkg2_name(cursor, keys)?;

        let size_position = position_u32(cursor)?;
        let encrypted_size = cursor.read_compressed_i32()?;
        let size = keys.decrypt_field(size_position, encrypted_size);

        entries.push(Pkg2Entry {
            node_type,
            name,
            size,
            checksum,
        });
    }

    // 오프셋 필드는 엔트리 뒤에 몰려 있고, 엔트리와 **거꾸로** 짝지어진다(원본 1208 규칙).
    let mut offsets: Vec<(u32, u32)> = Vec::with_capacity(count.min(4096));
    for _ in 0..count {
        let position = position_u32(cursor)?;
        let hashed = cursor.read_u32()?;
        offsets.push((position, hashed));
    }

    let mut directories: Vec<Pkg2Entry> = Vec::new();
    for (index, entry) in entries.into_iter().enumerate() {
        let Some(&(position, hashed)) = offsets.get(count - 1 - index) else {
            return Err(WzError::Format(
                "PKG2 오프셋 배열과 엔트리 수가 맞지 않는다".to_owned(),
            ));
        };
        let offset = keys.image_offset(position, hashed);
        if entry.node_type == 0x04 {
            // 오프셋 필드의 **절대** 파일 위치를 남긴다(PKG1과 같은 의미).
            let hashed_offset_position = u32::try_from(cursor.start() + u64::from(position))
                .map_err(|_| WzError::Format("디렉터리 위치가 4GB를 넘는다".to_owned()))?;
            parent.push(WzNode::new(
                entry.name,
                WzValue::Image(WzImageRef {
                    offset,
                    size: entry.size,
                    checksum: entry.checksum,
                    hashed_offset: hashed,
                    hashed_offset_position,
                    file_index,
                }),
            ));
            *image_count += 1;
        } else {
            directories.push(entry);
        }
    }

    for directory in directories {
        parent.push(WzNode::directory(directory.name));
        let index = parent.children.len() - 1;
        read_dir_tree_pkg2(
            cursor,
            &mut parent.children[index],
            keys,
            file_index,
            depth + 1,
            budget,
            image_count,
        )?;
    }

    Ok(())
}

/// PKG2 디렉터리 엔트리 하나(오프셋은 뒤에서 짝을 맞춘다).
#[derive(Debug)]
struct Pkg2Entry {
    node_type: u8,
    name: String,
    size: i32,
    checksum: i32,
}

/// 원본 `WzBinaryReader.ReadPkg2DirStringV2`: 16비트 길이(음수 = UTF-16 문자 수) + 암호화된 문자.
fn read_pkg2_name(cursor: &mut DirCursor<'_>, keys: &Kmst1208Keys) -> Result<String> {
    let position = position_u32(cursor)?;
    let raw_length = cursor.read_i16()?;
    if raw_length > 0 {
        return Err(WzError::Format(format!(
            "PKG2 디렉터리 이름 길이가 양수다: {raw_length} (위치 {position:#x})"
        )));
    }
    let count = i32::from(raw_length).unsigned_abs();
    let byte_len = u64::from(count) * 2;
    let mut bytes = cursor.read_bytes(byte_len)?;
    keys.decrypt_name(position, &mut bytes);

    let units: Vec<u16> = bytes
        .as_chunks::<2>()
        .0
        .iter()
        .map(|pair| u16::from_le_bytes(*pair))
        .collect();
    Ok(String::from_utf16_lossy(&units))
}

fn position_u32(cursor: &DirCursor<'_>) -> Result<u32> {
    u32::try_from(cursor.position())
        .map_err(|_| WzError::Format("디렉터리 위치가 4GB를 넘는다".to_owned()))
}
