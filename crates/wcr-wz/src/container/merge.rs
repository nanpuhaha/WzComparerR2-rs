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
        let ini_path = folder.join(format!("{stem}.ini"));
        if !ini_path.is_file() {
            return Ok(());
        }

        let Some(last_index) = split_last_index(&ini_path, folder, &stem) else {
            return Ok(());
        };

        // ini가 실제 조각보다 작으면(추출본을 일부만 옮긴 경우) 그대로 병합하되 알린다.
        // 원본 `LoadWzFolder`는 ini를 그대로 믿으므로 동작을 바꾸지 않고 진단만 남긴다.
        if let Some(highest) = highest_part_index(folder, &stem)
            && highest > last_index
        {
            self.warnings.push(format!(
                "{stem}.ini의 LastWzIndex({last_index})보다 뒤 번호의 조각이 있다({stem}_{highest:03}.wz) — 병합하지 않았다"
            ));
        }

        for index in 0..=last_index {
            let part_path = folder.join(format!("{stem}_{index:03}.wz"));
            if !part_path.is_file() {
                self.warnings.push(format!(
                    "분할 WZ {}를 건너뛰었다: 파일이 없다",
                    part_path.display()
                ));
                continue;
            }
            self.merge_companion_file(&part_path)?;
        }
        Ok(())
    }

    /// 분할 세트의 조각 파일 하나를 합병한다(루트 자식을 이어 붙이고 파일 색인을 다시 매긴다).
    fn merge_companion_file(&mut self, path: &Path) -> Result<()> {
        let index = u16::try_from(self.files.len())
            .map_err(|_| WzError::Format("병합한 파일이 65535개를 넘는다".to_owned()))?;
        let header = WzHeader::read_from_path(path)?;
        if !is_supported_kind(&header) {
            self.warnings.push(format!(
                "{}를 건너뛰었다: 지원하지 않는 형식이다",
                path.display()
            ));
            return Ok(());
        }
        let opened = open_file(path, header, index)?;
        for child in opened.root.children {
            self.root.push(child);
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

        for dir_name in dir_names {
            let mut ext_names = Vec::new();
            // Map2.wz, Map3.wz, … (원본 1차 규칙)
            for index in 2..=1000 {
                let candidate = folder.join(format!("{dir_name}{index}.wz"));
                if !candidate.is_file() {
                    break;
                }
                ext_names.push(format!("{dir_name}{index}"));
            }
            // Map001.wz, Map002.wz, … (KMST1058 규칙)
            for index in 1..=1000 {
                let candidate = folder.join(format!("{dir_name}{index:03}.wz"));
                if !candidate.is_file() {
                    break;
                }
                ext_names.push(format!("{dir_name}{index:03}"));
            }

            for ext_name in ext_names {
                if self
                    .root
                    .children
                    .iter()
                    .any(|child| child.name.eq_ignore_ascii_case(&ext_name))
                {
                    continue;
                }
                let ext_path = folder.join(format!("{ext_name}.wz"));
                let index = match u16::try_from(self.files.len()) {
                    Ok(index) => index,
                    Err(_) => {
                        self.warnings
                            .push("병합한 파일이 65535개를 넘어 확장 WZ를 건너뛰었다".to_owned());
                        continue;
                    }
                };
                let header = match WzHeader::read_from_path(&ext_path) {
                    Ok(header) => header,
                    Err(err) => {
                        self.warnings.push(format!(
                            "확장 WZ {}를 건너뛰었다: {err}",
                            ext_path.display()
                        ));
                        continue;
                    }
                };
                if !is_supported_kind(&header) {
                    self.warnings.push(format!(
                        "확장 WZ {}를 건너뛰었다: 지원하지 않는 형식이다",
                        ext_path.display()
                    ));
                    continue;
                }
                match open_file(&ext_path, header, index) {
                    Ok(ext) => {
                        let mut node = WzNode::directory(ext_name);
                        for child in ext.root.children {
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
                    Err(err) => self.warnings.push(format!(
                        "확장 WZ {}를 건너뛰었다: {err}",
                        ext_path.display()
                    )),
                }
            }
        }

        Ok(())
    }
}

/// 폴더에 있는 `<이름>_NNN.wz` 조각 중 가장 큰 번호.
fn highest_part_index(folder: &Path, stem: &str) -> Option<i32> {
    let mut highest = None;
    let entries = std::fs::read_dir(folder).ok()?;
    for entry in entries.flatten() {
        let name = entry.file_name().to_string_lossy().into_owned();
        let Some(rest) = name.strip_prefix(stem) else {
            continue;
        };
        let Some(number) = rest.strip_suffix(".wz") else {
            continue;
        };
        let Some(digits) = number.strip_prefix('_') else {
            continue;
        };
        if digits.len() != 3 || !digits.chars().all(|ch| ch.is_ascii_digit()) {
            continue;
        }
        if let Ok(index) = digits.parse::<i32>() {
            highest = Some(highest.map_or(index, |current: i32| current.max(index)));
        }
    }
    highest
}

/// `<이름>.ini`의 `LastWzIndex`를 읽는다. 없으면 파일 존재로 추정한다(원본 폴백).
fn split_last_index(ini_path: &Path, folder: &Path, stem: &str) -> Option<i32> {
    if let Ok(text) = std::fs::read_to_string(ini_path) {
        for line in text.lines() {
            let mut columns = line.split('|');
            let key = columns.next().unwrap_or_default().trim();
            let value = columns.next().unwrap_or_default().trim();
            if key.eq_ignore_ascii_case("LastWzIndex")
                && let Ok(index) = value.parse::<i32>()
                && index >= 0
            {
                return Some(index);
            }
        }
    }
    let mut last = None;
    for index in 0..1000_i32 {
        if !folder.join(format!("{stem}_{index:03}.wz")).is_file() {
            break;
        }
        last = Some(index);
    }
    last
}
