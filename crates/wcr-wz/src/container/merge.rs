//! 패키지 병합: 분할 WZ(`X_000.wz`…)과 `base.wz` 확장 WZ(`Map2.wz`…).
//!
//! `Wz_Structure.LoadWzFolder`와 `IsKMST1125WzFormat` 판단을 옮겼다. 병합은 루트 자식을
//! 이어 붙이고 `WzImageRef::file_index`가 가리킬 파일 목록을 늘린다.

use super::*;

impl WzPackage {
    /// `<이름>.ini` + `<이름>_000.wz`… 분할 세트를 병합한다.
    ///
    /// 엔트리 파일에 이미지가 있으면 분할 세트가 아니므로 아무 것도 하지 않는다
    /// (원본 `IsKMST1125WzFormat`과 같은 판단).
    pub(super) fn merge_split_wz(&mut self, path: &Path, file_name: &str) -> Result<()> {
        if self.image_count > 0 {
            // 이미지가 있으면 분할 세트가 아니다(원본 `IsKMST1125WzFormat`과 같은 판단).
            return Ok(());
        }

        let Some(folder) = path.parent() else {
            return Ok(());
        };
        let stem = path
            .file_stem()
            .map(|stem| stem.to_string_lossy().into_owned())
            .unwrap_or_else(|| file_name.to_owned());

        let scan = scan_split_folder(folder, &stem);
        let Some(ini_path) = scan.ini_path else {
            return Ok(());
        };

        let Some(last_index) = split_last_index(&ini_path, &scan.parts)? else {
            return Ok(());
        };

        // ini가 실제 조각보다 작으면(추출본을 일부만 옮긴 경우) 그대로 병합하되 알린다.
        // 원본 `LoadWzFolder`는 ini를 그대로 믿으므로 동작을 바꾸지 않고 진단만 남긴다.
        if let Some(highest) = scan.highest_part
            && highest > i64::from(last_index)
        {
            push_warning(
                &mut self.warnings,
                format!(
                    "{stem}.ini의 LastWzIndex({last_index})보다 뒤 번호의 조각이 있다({stem}_{highest:03}.wz) — 병합하지 않았다"
                ),
            );
        }

        for index in 0..=last_index {
            let Some(part_path) = scan.parts.get(&index) else {
                let missing = folder.join(format!("{stem}_{index:03}.wz"));
                push_warning(
                    &mut self.warnings,
                    format!("분할 WZ {}를 건너뛰었다: 파일이 없다", missing.display()),
                );
                continue;
            };
            self.merge_companion_file(part_path)?;
        }
        Ok(())
    }

    /// 분할 세트의 조각 파일 하나를 합병한다(동일 디렉터리는 재귀 병합하고 파일 색인을 다시 매긴다).
    fn merge_companion_file(&mut self, path: &Path) -> Result<()> {
        let index = u16::try_from(self.files.len())
            .map_err(|_| WzError::Format("병합한 파일이 65535개를 넘는다".to_owned()))?;
        let header = WzHeader::read_from_path(path)?;
        if !is_supported_kind(&header) {
            push_warning(
                &mut self.warnings,
                format!("{}를 건너뛰었다: 지원하지 않는 형식이다", path.display()),
            );
            return Ok(());
        }
        let mut opened = open_file(path, header, index)?;
        for child in std::mem::take(&mut opened.root.children) {
            merge_node_into(&mut self.root, child);
        }
        self.image_count += opened.image_count;
        self.files.push(WzSourceFile {
            path: path.to_path_buf(),
            header: opened.header,
            key_kind: opened.key_kind,
            image_count: opened.image_count,
        });
        Ok(())
    }

    /// `base.wz`의 최상위 영문 디렉터리에 확장 WZ(`Map2.wz`, `Map001.wz`…)를 병합한다.
    pub(super) fn merge_base_wz(&mut self, path: &Path) -> Result<()> {
        let is_base = path
            .file_name()
            .is_some_and(|name| name.to_string_lossy().eq_ignore_ascii_case("base.wz"));
        if !is_base {
            return Ok(());
        }

        let folder = path
            .parent()
            .unwrap_or_else(|| Path::new("."))
            .to_path_buf();
        let dir_names: Vec<String> = self
            .root
            .children
            .iter()
            .filter(|node| node.value.is_directory())
            .filter(|node| {
                !node.name.is_empty() && node.name.chars().all(|ch| ch.is_ascii_alphabetic())
            })
            .map(|node| node.name.clone())
            .collect();

        let mut dir_index: Option<HashMap<String, PathBuf>> = None;
        let mut resolve_wz = |expected: &str| -> Option<PathBuf> {
            let exact = folder.join(expected);
            if exact.is_file() {
                return Some(exact);
            }
            let map = dir_index.get_or_insert_with(|| build_file_index(&folder));
            map.get(&expected.to_ascii_lowercase()).cloned()
        };

        for dir_name in dir_names {
            let mut ext_files: Vec<(String, PathBuf)> = Vec::new();
            // Map2.wz, Map3.wz, … (원본 1차 규칙)
            for index in 2..=1000 {
                let stem = format!("{dir_name}{index}");
                let Some(candidate) = resolve_wz(&format!("{stem}.wz")) else {
                    break;
                };
                ext_files.push((stem, candidate));
            }
            // Map001.wz, Map002.wz, … (KMST1058 규칙)
            for index in 1..=1000 {
                let stem = format!("{dir_name}{index:03}");
                let Some(candidate) = resolve_wz(&format!("{stem}.wz")) else {
                    break;
                };
                ext_files.push((stem, candidate));
            }

            for (ext_name, ext_path) in ext_files {
                if self
                    .root
                    .children
                    .iter()
                    .any(|child| child.name.eq_ignore_ascii_case(&ext_name))
                {
                    continue;
                }
                let index = match u16::try_from(self.files.len()) {
                    Ok(index) => index,
                    Err(_) => {
                        push_warning(
                            &mut self.warnings,
                            "병합한 파일이 65535개를 넘어 확장 WZ를 건너뛰었다".to_owned(),
                        );
                        continue;
                    }
                };
                let header = match WzHeader::read_from_path(&ext_path) {
                    Ok(header) => header,
                    Err(err) => {
                        push_warning(
                            &mut self.warnings,
                            format!("확장 WZ {}를 건너뛰었다: {err}", ext_path.display()),
                        );
                        continue;
                    }
                };
                if !is_supported_kind(&header) {
                    push_warning(
                        &mut self.warnings,
                        format!(
                            "확장 WZ {}를 건너뛰었다: 지원하지 않는 형식이다",
                            ext_path.display()
                        ),
                    );
                    continue;
                }
                match open_file(&ext_path, header, index) {
                    Ok(mut ext) => {
                        let mut node = WzNode::directory(ext_name);
                        for child in std::mem::take(&mut ext.root.children) {
                            node.push(child);
                        }
                        self.image_count += ext.image_count;
                        self.files.push(WzSourceFile {
                            path: ext_path,
                            header: ext.header,
                            key_kind: ext.key_kind,
                            image_count: ext.image_count,
                        });
                        self.root.push(node);
                    }
                    Err(err) => push_warning(
                        &mut self.warnings,
                        format!("확장 WZ {}를 건너뛰었다: {err}", ext_path.display()),
                    ),
                }
            }
        }

        Ok(())
    }
}

fn push_warning(warnings: &mut Vec<String>, message: String) {
    if warnings.len() < MAX_WARNINGS {
        warnings.push(message);
    } else if warnings.len() == MAX_WARNINGS {
        warnings.push(format!("경고가 {MAX_WARNINGS}건을 넘어 나머지는 생략했다"));
    }
}

fn merge_node_into(target: &mut WzNode, mut incoming: WzNode) {
    if incoming.value.is_directory()
        && let Some(existing) = target
            .children
            .iter_mut()
            .find(|child| child.name == incoming.name && child.value.is_directory())
    {
        for child in std::mem::take(&mut incoming.children) {
            merge_node_into(existing, child);
        }
        return;
    }
    target.push(incoming);
}

fn build_file_index(folder: &Path) -> HashMap<String, PathBuf> {
    let mut map = HashMap::new();
    let Ok(entries) = std::fs::read_dir(folder) else {
        return map;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if !path.is_file() {
            continue;
        }
        let lower = entry.file_name().to_string_lossy().to_ascii_lowercase();
        map.entry(lower).or_insert(path);
    }
    map
}

struct SplitFolderScan {
    ini_path: Option<PathBuf>,
    parts: HashMap<i32, PathBuf>,
    highest_part: Option<i64>,
}

fn strip_prefix_ascii_ci<'a>(value: &'a str, prefix: &str) -> Option<&'a str> {
    if value.len() < prefix.len() {
        return None;
    }
    let (head, tail) = value.split_at_checked(prefix.len())?;
    head.eq_ignore_ascii_case(prefix).then_some(tail)
}

fn strip_suffix_ascii_ci<'a>(value: &'a str, suffix: &str) -> Option<&'a str> {
    if value.len() < suffix.len() {
        return None;
    }
    let (head, tail) = value.split_at_checked(value.len() - suffix.len())?;
    tail.eq_ignore_ascii_case(suffix).then_some(head)
}

fn scan_split_folder(folder: &Path, stem: &str) -> SplitFolderScan {
    let exact_ini = folder.join(format!("{stem}.ini"));
    let mut ini_path = exact_ini.is_file().then_some(exact_ini);
    let mut parts: HashMap<i32, PathBuf> = HashMap::new();
    let mut highest_part: Option<i64> = None;

    let expected_ini = format!("{stem}.ini");
    let Ok(entries) = std::fs::read_dir(folder) else {
        return SplitFolderScan {
            ini_path,
            parts,
            highest_part,
        };
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if !path.is_file() {
            continue;
        }
        let name = entry.file_name().to_string_lossy().into_owned();
        if ini_path.is_none() && name.eq_ignore_ascii_case(&expected_ini) {
            ini_path = Some(path);
            continue;
        }
        let Some(rest) = strip_prefix_ascii_ci(&name, stem) else {
            continue;
        };
        let Some(number) = strip_suffix_ascii_ci(rest, ".wz") else {
            continue;
        };
        let Some(digits) = number.strip_prefix('_') else {
            continue;
        };
        if digits.len() < 3 || !digits.chars().all(|ch| ch.is_ascii_digit()) {
            continue;
        }
        if let Ok(index) = digits.parse::<i64>() {
            highest_part = Some(highest_part.map_or(index, |current| current.max(index)));
            if index <= i64::from(MAX_SPLIT_LAST_INDEX) {
                let idx_i32 = index as i32;
                let exact_name = format!("{stem}_{idx_i32:03}.wz");
                if name == exact_name || !parts.contains_key(&idx_i32) {
                    parts.insert(idx_i32, path);
                }
            }
        }
    }
    SplitFolderScan {
        ini_path,
        parts,
        highest_part,
    }
}

/// `<이름>.ini`의 `LastWzIndex`를 읽는다. 없으면 파일 존재로 추정한다(원본 폴백).
fn split_last_index(ini_path: &Path, parts: &HashMap<i32, PathBuf>) -> Result<Option<i32>> {
    if let Ok(text) = std::fs::read_to_string(ini_path) {
        for line in text.lines() {
            let mut columns = line.split('|');
            let key = columns.next().unwrap_or_default().trim();
            let value = columns.next().unwrap_or_default().trim();
            if key.eq_ignore_ascii_case("LastWzIndex") && !value.is_empty() {
                let index = value.parse::<i64>().map_err(|_| {
                    WzError::Format(format!(
                        "{}: LastWzIndex('{value}')가 올바른 정수가 아니다",
                        ini_path.display()
                    ))
                })?;
                if index < 0 || index > i64::from(MAX_SPLIT_LAST_INDEX) {
                    return Err(WzError::Format(format!(
                        "{}: LastWzIndex({index})가 허용 범위(0..={MAX_SPLIT_LAST_INDEX})를 벗어났다",
                        ini_path.display()
                    )));
                }
                return Ok(Some(index as i32));
            }
        }
    }
    let mut last = None;
    for index in 0..=MAX_SPLIT_LAST_INDEX {
        if !parts.contains_key(&index) {
            break;
        }
        last = Some(index);
    }
    Ok(last)
}
