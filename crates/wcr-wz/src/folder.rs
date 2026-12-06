//! 폴더 레이아웃 로더(`loadWzAsFolder`).
//!
//! 클라이언트의 실제 배포 형태는 WZ 한 파일이 아니라 **세트마다 폴더**다.
//!
//! ```text
//! Data/
//!   Base/Base.wz · Base.ini · Base_000.wz …
//!   String/String.wz · String.ini · String_000.wz …
//!   Quest/Quest.wz · Quest.ini · Quest_000.wz …
//!   Quest/_Canvas/_Canvas.wz · _Canvas.ini · _Canvas_000.wz …   ← Quest.wz의 빈 디렉터리
//! ```
//!
//! 원본 `Wz_Structure.LoadWzFolder` + `Wz_File.GetDirTree(loadWzAsFolder: true)` 규칙을 옮겼다.
//!
//! # 연결 규칙
//!
//! 1. 세트 폴더 `<folder>/<이름>.wz`를 연다(`<이름>.ini` + `<이름>_000.wz`… 분할 세트도 병합).
//! 2. 그 트리의 **최상위 디렉터리 중 자식이 없는 것**만 `<folder>/<디렉터리 이름>/` 폴더를 찾아
//!    `<디렉터리 이름>.wz` 세트로 채운다(원본은 하위 레벨에는 폴더 연결을 하지 않는다 —
//!    대신 폴더마다 다시 같은 규칙을 적용하므로 결과적으로 깊이만큼 이어진다).
//! 3. `Base.wz`만 예외로, 빈 디렉터리를 **세트 폴더의 부모**(클라이언트 `Data/`) 바로 아래
//!    같은 이름 폴더에서 찾는다(원본 `willLoadBaseWz`).
//!
//! # 원본과 다른 점(의도)
//!
//! * 원본은 폴더 이름과 `.wz` 이름이 같아야 한다. 여기서는 **같은 이름의 `.wz`가 없으면**
//!   `.ini`가 짝인 `.wz`가 폴더에 **하나뿐일 때** 그것을 엔트리로 쓴다(`_Canvas` 세트를
//!   구분용 폴더 이름으로 보관한 배포본·테스트 세트를 위해). 후보가 여럿이면 조용히 고르지 않고
//!   오류로 돌려준다.
//! * 원본은 하위 폴더를 읽다 실패하면 그 예외를 조용히 삼킨다. 여기서는 같은 결과(트리는 그대로)를
//!   내되 **경고를 남긴다**([`WzPackage::warnings`]).
//! * 원본의 손상 트리 폴백(`WzImageScanner` + `LoadScannedImages`, WZ-12)은 아직 없다.
//!
//! # 범위
//!
//! 이미지 참조는 파일마다 [`crate::node::WzImageRef::file_index`]로 구분되므로, 폴더로 합친 뒤에도
//! [`WzPackage::open_image_ref`]가 원래 파일에서 바이트를 읽는다.

use std::collections::HashSet;
use std::path::{Component, Path, PathBuf};

use crate::container::{LoadOptions, WzPackage};
use crate::error::{Result, WzError};
use crate::node::{WzNode, WzValue};

/// 폴더 안에서 WZ 세트로 이어 붙일 최대 깊이(심볼릭 링크 순환 방어).
const MAX_FOLDER_DEPTH: usize = 16;
/// 폴더 확장 중 한 패키지에 쌓을 경고 상한.
const MAX_FOLDER_WARNINGS: usize = 256;

/// 폴더 레이아웃 열기 옵션.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FolderOptions {
    /// 각 `.wz` 파일을 열 때 쓸 옵션.
    ///
    /// `use_base_wz`는 폴더 모드에서 무시한다(확장 WZ 자동탐지 대신 폴더 연결이 그 역할을 한다).
    pub load: LoadOptions,
    /// `Base.wz`의 빈 디렉터리를 부모 폴더의 형제 폴더에서 찾을지(원본 `willLoadBaseWz`).
    pub base_siblings: bool,
}

impl Default for FolderOptions {
    fn default() -> Self {
        Self {
            load: LoadOptions::default(),
            base_siblings: true,
        }
    }
}

/// 폴더에서 찾은 엔트리 `.wz`.
#[derive(Debug, Clone, PartialEq, Eq)]
struct EntryWz {
    path: PathBuf,
    /// 파일 이름(확장자 제외)이 `base`인가(대소문자 무시).
    is_base: bool,
}

impl WzPackage {
    /// 폴더 레이아웃 한 세트를 연다(`loadWzAsFolder`).
    ///
    /// `folder`는 `<이름>.wz`(과 `.ini`)가 들어 있는 폴더다. 빈 최상위 디렉터리는 같은 폴더의
    /// 하위 폴더 세트로 채워진다.
    ///
    /// # Errors
    ///
    /// 엔트리 `.wz`를 정할 수 없거나, 엔트리 파일을 열 수 없으면 실패한다. 하위 폴더 세트를
    /// 열지 못한 경우는 경고만 남기고 계속한다(원본과 같은 동작).
    pub fn open_folder(folder: &Path, options: FolderOptions) -> Result<Self> {
        let entry = EntryWz::resolve(folder)?;
        let mut package = Self::open_with(
            &entry.path,
            LoadOptions {
                use_base_wz: false,
                ..options.load
            },
        )?;
        let canonical_folder = std::fs::canonicalize(folder)?;
        let sibling_root = if entry.is_base && options.base_siblings {
            sibling_parent(folder, &canonical_folder)
        } else {
            None
        };
        let mut active_ancestors = HashSet::new();
        active_ancestors.insert(canonical_folder);
        expand_level(
            &mut package,
            folder,
            sibling_root.as_deref(),
            options,
            1,
            &mut active_ancestors,
        )?;
        Ok(package)
    }
}

fn sibling_parent(folder: &Path, canonical_folder: &Path) -> Option<PathBuf> {
    if folder.file_name().is_some() {
        folder.parent().map(Path::to_path_buf)
    } else {
        canonical_folder.parent().map(Path::to_path_buf)
    }
}

fn push_folder_warning(warnings: &mut Vec<String>, message: String) {
    if warnings.len() < MAX_FOLDER_WARNINGS {
        warnings.push(message);
    } else if warnings.len() == MAX_FOLDER_WARNINGS {
        warnings.push(format!(
            "폴더 경고가 {MAX_FOLDER_WARNINGS}건을 넘어 나머지는 생략했다"
        ));
    }
}

fn is_safe_subfolder_name(name: &str) -> bool {
    if name.is_empty() || name.contains('/') || name.contains('\\') || name.contains('\0') {
        return false;
    }
    let mut components = Path::new(name).components();
    matches!(components.next(), Some(Component::Normal(_))) && components.next().is_none()
}

impl EntryWz {
    fn resolve(folder: &Path) -> Result<Self> {
        let resolved_name: Option<String> = match folder.file_name() {
            Some(name) => name.to_str().map(str::to_owned),
            None => std::fs::canonicalize(folder).ok().and_then(|canon| {
                canon
                    .file_name()
                    .and_then(|name| name.to_str())
                    .map(str::to_owned)
            }),
        };

        if let Some(name) = resolved_name.as_deref() {
            let direct = folder.join(format!("{name}.wz"));
            if direct.is_file() {
                return Ok(Self {
                    is_base: name.eq_ignore_ascii_case("base"),
                    path: direct,
                });
            }
        }

        // 폴더 내 `.wz`/`.ini`를 대소문자 구분 없이 모은다(디렉터리는 제외).
        let mut wz_files = Vec::new();
        let mut ini_stems = HashSet::new();
        for entry in std::fs::read_dir(folder)?.flatten() {
            let path = entry.path();
            if !path.is_file() {
                continue;
            }
            let Some(ext) = path.extension().and_then(|ext| ext.to_str()) else {
                continue;
            };
            if ext.eq_ignore_ascii_case("wz") {
                wz_files.push(path);
            } else if ext.eq_ignore_ascii_case("ini")
                && let Some(stem) = path.file_stem().and_then(|stem| stem.to_str())
            {
                ini_stems.insert(stem.to_ascii_lowercase());
            }
        }
        wz_files.sort();

        if let Some(name) = resolved_name.as_deref() {
            let mut direct_ci: Vec<PathBuf> = wz_files
                .iter()
                .filter(|path| {
                    path.file_stem()
                        .and_then(|stem| stem.to_str())
                        .is_some_and(|stem| stem.eq_ignore_ascii_case(name))
                })
                .cloned()
                .collect();
            if direct_ci.len() == 1 {
                let path = direct_ci.swap_remove(0);
                return Ok(Self {
                    is_base: name.eq_ignore_ascii_case("base"),
                    path,
                });
            }
        }

        // 폴더 이름과 `.wz` 이름이 다른 배포본: `.ini`가 짝인 파일이 하나뿐이면 그것을 쓴다.
        let with_ini: Vec<PathBuf> = wz_files
            .iter()
            .filter(|path| {
                path.file_stem()
                    .and_then(|stem| stem.to_str())
                    .is_some_and(|stem| ini_stems.contains(&stem.to_ascii_lowercase()))
            })
            .cloned()
            .collect();

        let mut candidates = if with_ini.is_empty() {
            wz_files
        } else {
            with_ini
        };
        match candidates.len() {
            1 => {
                let path = candidates.swap_remove(0);
                let is_base = path
                    .file_stem()
                    .and_then(|stem| stem.to_str())
                    .is_some_and(|stem| stem.eq_ignore_ascii_case("base"));
                Ok(Self { path, is_base })
            }
            0 => Err(WzError::Format(format!(
                "{}: 엔트리 .wz가 없다",
                folder.display()
            ))),
            _ => Err(WzError::Format(format!(
                "{}: 엔트리 .wz 후보가 여럿이라 고를 수 없다({})",
                folder.display(),
                candidates
                    .iter()
                    .filter_map(|path| path.file_name())
                    .map(|name| name.to_string_lossy().into_owned())
                    .collect::<Vec<_>>()
                    .join(", ")
            ))),
        }
    }
}

/// 한 레벨의 빈 최상위 디렉터리를 하위 폴더 세트로 채운다.
fn expand_level(
    package: &mut WzPackage,
    wz_folder: &Path,
    sibling_root: Option<&Path>,
    options: FolderOptions,
    depth: usize,
    active_ancestors: &mut HashSet<PathBuf>,
) -> Result<()> {
    if depth > MAX_FOLDER_DEPTH {
        return Err(WzError::Format(format!(
            "폴더 세트 중첩이 상한({MAX_FOLDER_DEPTH})을 넘는다: {}",
            wz_folder.display()
        )));
    }
    let lookup_root = sibling_root.unwrap_or(wz_folder);
    let targets: Vec<usize> = package
        .root
        .children
        .iter()
        .enumerate()
        .filter(|(_, node)| node.value.is_directory() && node.children.is_empty())
        .map(|(index, _)| index)
        .collect();

    for index in targets {
        let name = package.root.children[index].name.clone();
        if name.is_empty() {
            continue;
        }
        if !is_safe_subfolder_name(&name) {
            push_folder_warning(
                &mut package.warnings,
                format!(
                    "{}: 안전하지 않은 하위 폴더 이름 '{name}'을 건너뛰었다",
                    lookup_root.display()
                ),
            );
            continue;
        }
        let sub_folder = lookup_root.join(&name);
        if !sub_folder.is_dir() {
            continue;
        }
        let canonical_sub = match std::fs::canonicalize(&sub_folder) {
            Ok(path) => path,
            Err(err) => {
                push_folder_warning(
                    &mut package.warnings,
                    format!(
                        "{}: 하위 폴더 경로를 정규화하지 못해 건너뛰었다 — {err}",
                        sub_folder.display()
                    ),
                );
                continue;
            }
        };
        if !active_ancestors.insert(canonical_sub.clone()) {
            push_folder_warning(
                &mut package.warnings,
                format!(
                    "{}: 순환 참조하는 하위 폴더를 건너뛰었다",
                    sub_folder.display()
                ),
            );
            continue;
        }

        let sub_result = open_sub_folder(
            &sub_folder,
            &canonical_sub,
            options,
            depth + 1,
            active_ancestors,
        );
        active_ancestors.remove(&canonical_sub);

        let sub = match sub_result {
            Ok(sub) => sub,
            Err(WzError::Unsupported(message)) => {
                push_folder_warning(
                    &mut package.warnings,
                    format!(
                        "{}: 하위 폴더 세트를 건너뛰었다 — {message}",
                        sub_folder.display()
                    ),
                );
                continue;
            }
            Err(err) => {
                push_folder_warning(
                    &mut package.warnings,
                    format!(
                        "{}: 하위 폴더 세트를 건너뛰었다 — {err}",
                        sub_folder.display()
                    ),
                );
                continue;
            }
        };
        attach_sub_package(package, index, sub)?;
    }
    Ok(())
}

fn open_sub_folder(
    folder: &Path,
    canonical_folder: &Path,
    options: FolderOptions,
    depth: usize,
    active_ancestors: &mut HashSet<PathBuf>,
) -> Result<WzPackage> {
    if depth > MAX_FOLDER_DEPTH {
        return Err(WzError::Format(format!(
            "폴더 세트 중첩이 상한({MAX_FOLDER_DEPTH})을 넘는다: {}",
            folder.display()
        )));
    }
    let entry = EntryWz::resolve(folder)?;
    let mut sub = WzPackage::open_with(
        &entry.path,
        LoadOptions {
            use_base_wz: false,
            ..options.load
        },
    )?;
    let sibling_root = if entry.is_base && options.base_siblings {
        sibling_parent(folder, canonical_folder)
    } else {
        None
    };
    expand_level(
        &mut sub,
        folder,
        sibling_root.as_deref(),
        options,
        depth,
        active_ancestors,
    )?;
    Ok(sub)
}

/// 하위 폴더 세트를 부모 트리의 `index` 노드에 붙인다.
///
/// 옮기는 이미지 참조의 파일 색인을 부모 색인 공간으로 옮기고, 파일 목록을 이어 붙인다.
fn attach_sub_package(package: &mut WzPackage, index: usize, mut sub: WzPackage) -> Result<()> {
    // 파일 색인은 `u16`이다. 합친 뒤에도 모든 색인이 표현 범위에 있어야 하며,
    // 넘치면 조용히 감싸지 말고 실패한다(`WzImageRef::file_index`).
    let total = package
        .files
        .len()
        .checked_add(sub.files.len())
        .ok_or_else(|| WzError::Format("폴더 세트에서 연 파일 수가 넘친다".to_owned()))?;
    if total > usize::from(u16::MAX) + 1 {
        return Err(WzError::Format(format!(
            "폴더 세트에서 연 파일이 65536개를 넘어 이미지 파일 색인을 표현할 수 없다({total}개)"
        )));
    }
    let offset = u16::try_from(package.files.len())
        .map_err(|_| WzError::Format("폴더 세트에서 연 파일이 65535개를 넘는다".to_owned()))?;
    rebase_file_indices(&mut sub.root, offset)?;
    package.image_count += sub.image_count;
    package.files.append(&mut sub.files);
    package.warnings.append(&mut sub.warnings);

    let children = std::mem::take(&mut sub.root.children);
    if let Some(node) = package.root.children.get_mut(index) {
        for child in children {
            node.push(child);
        }
    }
    Ok(())
}

/// 옮겨 온 트리의 이미지 파일 색인을 `offset`만큼 민다.
fn rebase_file_indices(node: &mut WzNode, offset: u16) -> Result<()> {
    if let WzValue::Image(image) = &mut node.value {
        image.file_index = image.file_index.checked_add(offset).ok_or_else(|| {
            WzError::Format(format!(
                "이미지 파일 색인이 u16 범위를 넘는다({} + {offset})",
                image.file_index
            ))
        })?;
    }
    for child in &mut node.children {
        rebase_file_indices(child, offset)?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use std::path::{Path, PathBuf};

    use super::{FolderOptions, WzPackage};
    use crate::container::LoadOptions;
    use crate::crypto::KeyKind;
    use crate::fixture::{Spec, build_pkg1};
    use crate::node::{WzImageRef, WzNode, WzValue};

    const COPYRIGHT: &str = "WzComparer2-rs synthetic folder fixture (no game assets)";

    fn workdir(tag: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("wcr-wz-folder-{}-{tag}", std::process::id()));
        std::fs::remove_dir_all(&dir).ok();
        std::fs::create_dir_all(&dir).expect("mkdir");
        dir
    }

    fn write_wz(path: &Path, spec: &[Spec<'_>]) {
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent).expect("mkdir parent");
        }
        let bytes = build_pkg1(Some(779), KeyKind::Kms, spec, COPYRIGHT);
        std::fs::write(path, bytes).expect("write wz");
    }

    fn image(name: &'static str, payload: &'static [u8]) -> Spec<'static> {
        Spec::Image {
            name,
            utf16_name: false,
            name_by_offset: false,
            payload,
        }
    }

    fn open(folder: &Path) -> WzPackage {
        match WzPackage::open_folder(folder, FolderOptions::default()) {
            Ok(package) => package,
            Err(err) => panic!("폴더 열기 실패: {err}"),
        }
    }

    fn directory<'a>(node: &'a WzNode, name: &str) -> &'a WzNode {
        match node.find(name) {
            Some(found) => found,
            None => panic!("{name} 노드가 없다"),
        }
    }

    fn collect_images(node: &WzNode, out: &mut Vec<String>) {
        if let WzValue::Image(_) = node.value {
            out.push(node.name.clone());
        }
        for child in &node.children {
            collect_images(child, out);
        }
    }

    #[test]
    fn empty_directory_is_filled_from_subfolder() {
        let dir = workdir("basic");
        let set = dir.join("Set");
        // 엔트리: 빈 `_Canvas` + 이미지가 있는 `Data`(폴더가 있어도 채우지 않는다).
        write_wz(
            &set.join("Set.wz"),
            &[
                Spec::Dir {
                    name: "_Canvas",
                    children: Vec::new(),
                },
                Spec::Dir {
                    name: "Data",
                    children: vec![image("A.img", &[0x11; 8])],
                },
            ],
        );
        write_wz(
            &set.join("_Canvas").join("_Canvas.wz"),
            &[image("B.img", &[0x22; 8])],
        );
        // `Data`에도 하위 세트가 있지만 엔트리 트리에 자식이 있으므로 붙이지 않는다.
        write_wz(
            &set.join("Data").join("Data.wz"),
            &[image("C.img", &[0x33; 8])],
        );

        let package = open(&set);
        assert_eq!(package.image_count, 2);
        assert_eq!(package.files.len(), 2);

        let canvas = directory(&package.root, "_Canvas");
        assert_eq!(canvas.children.len(), 1);
        assert_eq!(canvas.children[0].name, "B.img");
        let data = directory(&package.root, "Data");
        assert_eq!(data.children.len(), 1);
        assert_eq!(data.children[0].name, "A.img");

        // 하위 세트에서 온 이미지는 자기 파일을 가리킨다(합성 픽스처의 체크섬은 0이라
        // 실제 바이트 읽기는 실데이터 테스트가 확인한다).
        let WzValue::Image(image) = &canvas.children[0].value else {
            panic!("B.img가 이미지 노드가 아니다");
        };
        assert_eq!(usize::from(image.file_index), 1);
        assert!(
            package.files[1].path.ends_with("_Canvas.wz"),
            "{:?}",
            package.files[1].path
        );

        std::fs::remove_dir_all(dir).ok();
    }

    #[test]
    fn nested_folders_expand_level_by_level() {
        let dir = workdir("nested");
        let set = dir.join("Set");
        write_wz(
            &set.join("Set.wz"),
            &[Spec::Dir {
                name: "Sub",
                children: Vec::new(),
            }],
        );
        write_wz(
            &set.join("Sub").join("Sub.wz"),
            &[Spec::Dir {
                name: "Leaf",
                children: Vec::new(),
            }],
        );
        write_wz(
            &set.join("Sub").join("Leaf").join("Leaf.wz"),
            &[image("Deep.img", &[0x44; 8])],
        );

        let package = open(&set);
        let leaf = directory(directory(&package.root, "Sub"), "Leaf");
        assert_eq!(leaf.children.len(), 1);
        assert_eq!(leaf.children[0].name, "Deep.img");
        assert_eq!(package.files.len(), 3);
        assert_eq!(package.image_count, 1);
        assert!(package.warnings.is_empty(), "{:?}", package.warnings);

        std::fs::remove_dir_all(dir).ok();
    }

    #[test]
    fn folder_name_may_differ_from_entry_wz_when_ini_is_unique() {
        let dir = workdir("renamed");
        let set = dir.join("Pkg");
        // 엔트리에는 이미지가 없어야 분할 세트로 인식된다(원본 `IsKMST1125WzFormat`).
        write_wz(
            &set.join("_Canvas.wz"),
            &[Spec::Dir {
                name: "Entry",
                children: Vec::new(),
            }],
        );
        std::fs::write(set.join("_Canvas.ini"), "LastWzIndex|0\r\n").expect("ini");
        write_wz(&set.join("_Canvas_000.wz"), &[image("B.img", &[0x66; 8])]);

        let package = open(&set);
        let mut names = Vec::new();
        collect_images(&package.root, &mut names);
        assert_eq!(names, vec!["B.img".to_owned()]);
        assert_eq!(package.files.len(), 2);

        std::fs::remove_dir_all(dir).ok();
    }

    #[test]
    fn ambiguous_entry_candidates_are_reported() {
        let dir = workdir("ambiguous");
        let set = dir.join("Pkg");
        write_wz(&set.join("A.wz"), &[image("A.img", &[1; 4])]);
        write_wz(&set.join("B.wz"), &[image("B.img", &[2; 4])]);
        std::fs::write(set.join("A.ini"), "LastWzIndex|0\r\n").expect("ini");
        std::fs::write(set.join("B.ini"), "LastWzIndex|0\r\n").expect("ini");

        let err = WzPackage::open_folder(&set, FolderOptions::default()).unwrap_err();
        assert!(matches!(err, crate::WzError::Format(_)));
        assert!(err.to_string().contains("후보가 여럿"), "{err}");

        std::fs::remove_dir_all(dir).ok();
    }

    #[test]
    fn base_wz_looks_for_sibling_folders() {
        let dir = workdir("base");
        let data = dir.join("Data");
        write_wz(
            &data.join("Base").join("Base.wz"),
            &[Spec::Dir {
                name: "String",
                children: Vec::new(),
            }],
        );
        write_wz(
            &data.join("String").join("String.wz"),
            &[image("Names.img", &[0x77; 8])],
        );

        let package = open(&data.join("Base"));
        let names = directory(&package.root, "String");
        assert_eq!(names.children.len(), 1);
        assert_eq!(names.children[0].name, "Names.img");

        // 옵션을 끄면 형제 폴더를 보지 않는다.
        let package = WzPackage::open_folder(
            &data.join("Base"),
            FolderOptions {
                load: LoadOptions::default(),
                base_siblings: false,
            },
        )
        .expect("open base");
        assert!(directory(&package.root, "String").children.is_empty());

        std::fs::remove_dir_all(dir).ok();
    }

    #[test]
    fn rebase_file_indices_rejects_u16_overflow() {
        let mut node = WzNode::new(
            "x",
            WzValue::Image(WzImageRef {
                offset: 0,
                size: 1,
                checksum: 0,
                hashed_offset: 0,
                hashed_offset_position: 0,
                file_index: u16::MAX,
            }),
        );
        let err = super::rebase_file_indices(&mut node, 1).unwrap_err();
        assert!(matches!(err, crate::WzError::Format(_)), "{err}");

        let mut node = WzNode::new(
            "x",
            WzValue::Image(WzImageRef {
                offset: 0,
                size: 1,
                checksum: 0,
                hashed_offset: 0,
                hashed_offset_position: 0,
                file_index: 2,
            }),
        );
        super::rebase_file_indices(&mut node, 3).expect("rebase");
        let WzValue::Image(image) = &node.value else {
            panic!("이미지가 아니다")
        };
        assert_eq!(image.file_index, 5);
    }

    #[test]
    fn missing_sub_folder_set_is_a_warning_not_an_error() {
        let dir = workdir("missing");
        let set = dir.join("Set");
        write_wz(
            &set.join("Set.wz"),
            &[Spec::Dir {
                name: "Ghost",
                children: Vec::new(),
            }],
        );
        std::fs::create_dir_all(set.join("Ghost")).expect("mkdir ghost");

        let package = open(&set);
        assert!(directory(&package.root, "Ghost").children.is_empty());
        assert_eq!(package.warnings.len(), 1, "{:?}", package.warnings);

        std::fs::remove_dir_all(dir).ok();
    }

    #[test]
    fn rejects_traversal_and_separator_directory_names() {
        let dir = workdir("traversal");
        let set = dir.join("Set");
        let secret = dir.join("Secret");
        let nested = set.join("Inner");
        let abs_str: &'static str =
            Box::leak(secret.to_string_lossy().into_owned().into_boxed_str());

        write_wz(
            &secret.join("Secret.wz"),
            &[image("Secret.img", &[0x99; 8])],
        );
        write_wz(&nested.join("Inner.wz"), &[image("Inner.img", &[0x88; 8])]);
        write_wz(
            &set.join("Set.wz"),
            &[
                Spec::Dir {
                    name: "../Secret",
                    children: Vec::new(),
                },
                Spec::Dir {
                    name: "..\\Secret",
                    children: Vec::new(),
                },
                Spec::Dir {
                    name: abs_str,
                    children: Vec::new(),
                },
                Spec::Dir {
                    name: "Inner/Sub",
                    children: Vec::new(),
                },
                Spec::Dir {
                    name: "..",
                    children: Vec::new(),
                },
            ],
        );

        let package = open(&set);
        assert_eq!(package.files.len(), 1);
        assert_eq!(package.image_count, 0);
        assert_eq!(package.warnings.len(), 5, "{:?}", package.warnings);
        assert!(package.warnings.iter().all(|w| w.contains("안전하지 않은")));

        std::fs::remove_dir_all(dir).ok();
    }

    #[test]
    fn stops_dot_and_self_recursion_cycles_without_exponential_work() {
        let dir = workdir("dot-cycle");
        let set = dir.join("Set");
        write_wz(
            &set.join("Set.wz"),
            &[
                Spec::Dir {
                    name: ".",
                    children: Vec::new(),
                },
                Spec::Dir {
                    name: ".",
                    children: Vec::new(),
                },
                Spec::Dir {
                    name: ".",
                    children: Vec::new(),
                },
                Spec::Dir {
                    name: ".",
                    children: Vec::new(),
                },
            ],
        );

        let package = open(&set);
        assert_eq!(package.files.len(), 1);
        assert_eq!(package.image_count, 0);
        assert_eq!(package.warnings.len(), 4);

        std::fs::remove_dir_all(dir).ok();
    }

    #[cfg(unix)]
    #[test]
    fn stops_symlink_cycles_while_allowing_valid_external_symlinks() {
        let dir = workdir("symlink-cycle");
        let a = dir.join("A");
        let b = dir.join("B");
        let ext = dir.join("External");

        write_wz(
            &a.join("A.wz"),
            &[
                Spec::Dir {
                    name: "B",
                    children: Vec::new(),
                },
                Spec::Dir {
                    name: "_Canvas",
                    children: Vec::new(),
                },
            ],
        );
        write_wz(
            &b.join("B.wz"),
            &[Spec::Dir {
                name: "A",
                children: Vec::new(),
            }],
        );
        write_wz(&ext.join("External.wz"), &[image("Icon.img", &[0x55; 8])]);
        std::os::unix::fs::symlink(&b, a.join("B")).expect("symlink A/B");
        std::os::unix::fs::symlink(&a, b.join("A")).expect("symlink B/A");
        std::os::unix::fs::symlink(&ext, a.join("_Canvas")).expect("symlink A/_Canvas");

        let package = open(&a);
        assert_eq!(package.image_count, 1);
        assert!(
            directory(&package.root, "_Canvas")
                .find("Icon.img")
                .is_some()
        );
        assert!(
            package.warnings.iter().any(|w| w.contains("순환 참조")),
            "{:?}",
            package.warnings
        );

        std::fs::remove_dir_all(dir).ok();
    }

    #[test]
    fn entry_resolve_handles_dot_parent_case_insensitive_and_ignores_dirs() {
        let dir = workdir("resolve-edge");
        let set = dir.join("Set");
        let sub = set.join("sub");
        std::fs::create_dir_all(&sub).expect("mkdir sub");
        // `.wz` 이름의 디렉터리는 무시되어야 한다.
        std::fs::create_dir_all(set.join("Fake.wz")).expect("mkdir fake.wz");

        // 폴더명과 다르고 대문자 `.WZ`/`.INI` 확장자인 경우.
        write_wz(&set.join("Other.WZ"), &[image("A.img", &[0x11; 4])]);
        std::fs::write(set.join("Other.INI"), "LastWzIndex|0\r\n").expect("ini");

        // `sub/..`는 `file_name() == None`이지만 정규화로 `Set`을 찾아야 한다.
        let package = open(&set.join("sub/.."));
        assert_eq!(package.image_count, 1);

        // 대문자 `<폴더명>.WZ` 직접 일치도 동작한다.
        let upper = dir.join("Upper");
        write_wz(&upper.join("Upper.WZ"), &[image("U.img", &[0x22; 4])]);
        let package = open(&upper);
        assert_eq!(package.image_count, 1);

        std::fs::remove_dir_all(dir).ok();
    }
}
