//! 스파인 애틀러스(`*.atlas`) 판독기.
//!
//! 애틀러스는 텍스트다. 첫 줄이 페이지 그림 이름이고, `key: value` 줄이 페이지 설정,
//! 콜론 없는 줄이 새 리전 이름이다.
//!
//! ```text
//! BGF1.png
//! size:1835,1086
//! filter:Linear,Linear
//! pma:true
//! BG/BGF1
//! bounds:2,2,1550,550
//! rotate:90
//! ```
//!
//! 원본(Spine C# `Atlas`)과 같게 읽는다: `bounds`가 없으면 `size`를 리전 크기로 쓰고,
//! `rotate`는 `true`/`90`/`180`/`270`을 구분한다. 여기서는 그림 픽셀을 열지 않고
//! **페이지 이름과 리전 사각형·회전만** 남긴다(앱이 페이지 이름으로 캔버스를 찾는다).

use std::collections::BTreeMap;

/// 애틀러스 페이지 하나(그림 파일).
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct AtlasPage {
    /// 페이지 그림 이름(예: `BGF1.png`).
    pub name: String,
    /// `size:W,H`.
    pub width: u32,
    /// `size:W,H`.
    pub height: u32,
    /// `pma:true` — 미리 곱한 알파.
    pub premultiplied_alpha: bool,
}

/// 애틀러스 리전 하나(그림 조각).
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct AtlasRegion {
    /// 리전 이름(스켈레톤 첨부의 `path`가 이 이름을 가리킨다).
    pub name: String,
    /// 이 리전이 들어 있는 페이지 이름.
    pub page: String,
    /// 페이지 안 사각형(x, y, width, height).
    pub x: u32,
    /// 페이지 안 사각형.
    pub y: u32,
    /// 리전 폭.
    pub width: u32,
    /// 리전 높이.
    pub height: u32,
    /// 원본 그림이 회전돼 들어 있는 각도(0/90/180/270).
    pub rotate: u16,
}

/// 애틀러스 전체.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Atlas {
    /// 페이지 목록.
    pub pages: Vec<AtlasPage>,
    /// 리전 목록(이름 순).
    pub regions: BTreeMap<String, AtlasRegion>,
}

impl Atlas {
    /// 텍스트를 읽는다.
    ///
    /// # Errors
    ///
    /// 페이지가 하나도 없거나 리전 이름이 비면 오류다(손상 파일을 조용히 넘기지 않는다).
    pub fn parse(text: &str) -> Result<Self, String> {
        let mut atlas = Atlas::default();
        let mut page: Option<AtlasPage> = None;
        let mut region: Option<AtlasRegion> = None;
        // 빈 줄은 페이지 경계다(Spine 애틀러스 형식). 빈 줄 없이도 다음 페이지 이름이
        // 나오는 파일이 있어, `bounds`가 채워진 리전 뒤에 `.png` 이름이 오면 페이지로 본다.
        let mut page_boundary = false;
        for line in text.lines() {
            let line = line.trim_end_matches('\r').trim();
            if line.is_empty() {
                page_boundary = true;
                continue;
            }
            let Some((key, value)) = line.split_once(':') else {
                if let Some(region) = region.take() {
                    insert_region(&mut atlas, region, page.as_ref())?;
                }
                let looks_like_page = page_boundary
                    || (page.is_some()
                        && line.to_ascii_lowercase().ends_with(".png")
                        && !atlas.regions.contains_key(line)
                        && page
                            .as_ref()
                            .is_some_and(|page| page.width > 0 || page.height > 0));
                page_boundary = false;
                if page.is_none() || looks_like_page {
                    if let Some(previous) = page.take() {
                        atlas.pages.push(previous);
                    }
                    page = Some(AtlasPage {
                        name: line.to_owned(),
                        ..AtlasPage::default()
                    });
                    continue;
                }
                let Some(current) = page.as_ref() else {
                    continue;
                };
                region = Some(AtlasRegion {
                    name: line.to_owned(),
                    page: current.name.clone(),
                    ..AtlasRegion::default()
                });
                continue;
            };
            let key = key.trim();
            let value = value.trim();
            match key {
                "size" => {
                    let (width, height) = numbers2(value);
                    if let Some(region) = region.as_mut() {
                        // 리전에 size가 오는 형식은 드물다(원본은 bounds를 쓴다).
                        region.width = width;
                        region.height = height;
                    } else if let Some(page) = page.as_mut() {
                        page.width = width;
                        page.height = height;
                    }
                }
                "pma" => {
                    if let Some(page) = page.as_mut() {
                        page.premultiplied_alpha = value == "true";
                    }
                }
                "filter" | "format" | "repeat" | "scale" => {}
                "bounds" => {
                    if let Some(region) = region.as_mut() {
                        let values = numbers4(value);
                        region.x = values[0];
                        region.y = values[1];
                        region.width = values[2];
                        region.height = values[3];
                    }
                }
                // 2.x/3.x 애틀러스는 `xy:`(위치)와 `size:`(리전 크기)를 쓴다.
                "xy" => {
                    if let Some(region) = region.as_mut() {
                        let (x, y) = numbers2(value);
                        region.x = x;
                        region.y = y;
                    }
                }
                "rotate" => {
                    if let Some(region) = region.as_mut() {
                        region.rotate = match value {
                            "true" | "90" => 90,
                            "180" => 180,
                            "270" | "false" => {
                                if value == "false" {
                                    0
                                } else {
                                    270
                                }
                            }
                            _ => 0,
                        };
                    }
                }
                "offsets" | "orig" | "index" | "split" | "pad" => {}
                _ => {}
            }
        }
        if let Some(region) = region.take() {
            insert_region(&mut atlas, region, page.as_ref())?;
        }
        if let Some(page) = page.take() {
            atlas.pages.push(page);
        }
        if atlas.pages.is_empty() {
            return Err("애틀러스에 페이지가 없다".to_owned());
        }
        Ok(atlas)
    }

    /// 리전을 찾는다.
    #[must_use]
    pub fn region(&self, name: &str) -> Option<&AtlasRegion> {
        self.regions.get(name)
    }

    /// 페이지 이름으로 페이지를 찾는다.
    #[must_use]
    pub fn page(&self, name: &str) -> Option<&AtlasPage> {
        self.pages.iter().find(|page| page.name == name)
    }
}

/// 리전을 넣는다. `bounds`·`xy`가 둘 다 없어 크기가 0이면 지금 페이지 크기를 쓴다.
///
/// 페이지는 다음 페이지가 시작할 때에만 `atlas.pages`에 들어가므로, 아직 목록에 없는
/// 현재 페이지는 호출자가 넘겨 준다(예전에는 목록만 찾아 폴백이 늘 실패했다).
fn insert_region(
    atlas: &mut Atlas,
    mut region: AtlasRegion,
    page: Option<&AtlasPage>,
) -> Result<(), String> {
    if region.name.is_empty() {
        return Err("애틀러스 리전 이름이 비었다".to_owned());
    }
    if (region.width == 0 || region.height == 0)
        && let Some(page) = page.filter(|page| page.name == region.page)
    {
        region.width = page.width;
        region.height = page.height;
    }
    atlas.regions.insert(region.name.clone(), region);
    Ok(())
}

fn numbers2(value: &str) -> (u32, u32) {
    let mut parts = value.split(',').map(str::trim);
    let width = parts.next().and_then(|part| part.parse().ok()).unwrap_or(0);
    let height = parts.next().and_then(|part| part.parse().ok()).unwrap_or(0);
    (width, height)
}

fn numbers4(value: &str) -> [u32; 4] {
    let mut out = [0_u32; 4];
    for (slot, part) in out.iter_mut().zip(value.split(',').map(str::trim)) {
        *slot = part.parse().unwrap_or(0);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::Atlas;

    #[test]
    fn reads_pages_and_regions() {
        let text = "BGF1.png\nsize:1835,1086\nfilter:Linear,Linear\npma:true\nBG/BGF1\nbounds:2,2,1550,550\nBG/BGF2\nbounds:2,554,1831,530\nSky_2.png\nsize:1522,900\npma:false\nBG/Star\nbounds:2,2,1518,896\nrotate:90\n";
        let atlas = Atlas::parse(text).expect("atlas");
        assert_eq!(atlas.pages.len(), 2);
        assert_eq!(atlas.pages[0].name, "BGF1.png");
        assert_eq!((atlas.pages[0].width, atlas.pages[0].height), (1835, 1086));
        assert!(atlas.pages[0].premultiplied_alpha);
        let region = atlas.region("BG/BGF2").expect("region");
        assert_eq!(
            (region.x, region.y, region.width, region.height),
            (2, 554, 1831, 530)
        );
        assert_eq!(region.rotate, 0);
        let star = atlas.region("BG/Star").expect("star");
        assert_eq!(star.page, "Sky_2.png");
        assert_eq!(star.rotate, 90);
    }
}
