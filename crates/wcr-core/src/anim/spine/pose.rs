//! 스파인 포즈 평가 (MAP-12) — 타임라인을 적용해 화면에 그릴 사각형을 만든다.
//!
//! 원본은 Spine 런타임의 `Skeleton.UpdateWorldTransform`을 부른다. 여기서는 같은 순서를
//! 최소 구현으로 옮겼다.
//!
//! 1. 셋업 포즈(뼈의 `x/y/rotation/scale`)로 시작한다.
//! 2. 애니메이션의 뼈 타임라인(회전·이동·크기·전단)을 키 보간해 적용한다.
//! 3. 부모 → 자식 순서로 월드 변환을 갱신한다(스파인은 뼈 목록 순서를 부모 우선으로 쓴다).
//! 4. 슬롯의 첨부 이름(기본값 + attachment 타임라인)을 찾아 리전 사각형을 만든다.
//!
//! # 한계 (PR 본문에도 적는다)
//!
//! * 메시 첨부는 정점 변형 없이 **바운딩 사각형**으로 그린다(로컬 실데이터 배경 스파인은
//!   리전 첨부만 쓴다).
//! * IK·Transform·Path 제약과 deform 타임라인은 적용하지 않는다.
//! * 뼈의 `shear`는 회전에 더하지 않고 무시한다(스파인 배경에서 거의 쓰이지 않는다).

use std::collections::BTreeMap;

use super::{
    AnimationData, Atlas, Attachment, BlendMode, BoneData, BoneTimelineKind, SkeletonData,
    SlotData, Timeline, TransformMode, sample_colors, sample_keys,
};

/// 화면에 그릴 스파인 사각형 하나.
#[derive(Debug, Clone, PartialEq)]
pub struct SpineQuad {
    /// 애틀러스 페이지 이름(그림 파일).
    pub page: String,
    /// 월드 좌표 네 꼭짓점(좌상·우상·우하·좌하).
    pub corners: [[f32; 2]; 4],
    /// 꼭짓점의 UV(0~1).
    pub uvs: [[f32; 2]; 4],
    /// 색(r,g,b,a).
    pub color: [f32; 4],
    /// 혼합 모드.
    pub blend: BlendMode,
}

/// 포즈 결과.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct SpinePose {
    /// 그릴 사각형(그리기 순서).
    pub quads: Vec<SpineQuad>,
    /// 적용한 애니메이션 이름.
    pub animation: Option<String>,
    /// 월드 사각형(left, top, right, bottom).
    pub bounds: Option<[f32; 4]>,
}

/// 뼈의 현재 변환.
#[derive(Debug, Clone, Copy, PartialEq)]
struct BoneState {
    x: f32,
    y: f32,
    rotation: f32,
    scale_x: f32,
    scale_y: f32,
    shear_x: f32,
    shear_y: f32,
    a: f32,
    b: f32,
    c: f32,
    d: f32,
    world_x: f32,
    world_y: f32,
}

impl BoneState {
    fn setup(data: &BoneData) -> Self {
        Self {
            x: data.x,
            y: data.y,
            rotation: data.rotation,
            scale_x: data.scale_x,
            scale_y: data.scale_y,
            shear_x: data.shear_x,
            shear_y: data.shear_y,
            a: 1.0,
            b: 0.0,
            c: 0.0,
            d: 1.0,
            world_x: 0.0,
            world_y: 0.0,
        }
    }

    fn identity() -> Self {
        Self::setup(&BoneData {
            scale_x: 1.0,
            scale_y: 1.0,
            ..BoneData::default()
        })
    }

    /// 로컬 변환을 반영해 월드 행렬을 만든다(원본 `Bone.updateWorldTransformWith`).
    ///
    /// `transform` 모드는 부모의 회전·반전·크기를 어느 만츰 이어받는지를 정한다.
    fn update_world(&mut self, parent: &Self, transform: TransformMode) {
        let (px, py) = (parent.world_x, parent.world_y);
        let (pa, pb, pc, pd) = (parent.a, parent.b, parent.c, parent.d);
        self.world_x = pa * self.x + pb * self.y + px;
        self.world_y = pc * self.x + pd * self.y + py;
        let rotation_y = self.rotation + 90.0 + self.shear_y;
        let (cos_x, sin_x) = deg_sin_cos(self.rotation + self.shear_x);
        let (cos_y, sin_y) = deg_sin_cos(rotation_y);
        let la = cos_x * self.scale_x;
        let lb = cos_y * self.scale_y;
        let lc = sin_x * self.scale_x;
        let ld = sin_y * self.scale_y;
        match transform {
            TransformMode::Normal => {
                self.a = pa * la + pb * lc;
                self.b = pa * lb + pb * ld;
                self.c = pc * la + pd * lc;
                self.d = pc * lb + pd * ld;
            }
            TransformMode::OnlyTranslation => {
                self.a = la;
                self.b = lb;
                self.c = lc;
                self.d = ld;
            }
            TransformMode::NoRotationOrReflection => {
                let mut pa = pa;
                let mut pb = pb;
                let mut pc = pc;
                let mut pd = pd;
                let mut s = pa * pa + pc * pc;
                let prx;
                if s > 0.0001 {
                    s = (pa * pd - pb * pc).abs() / s;
                    pa /= 1.0;
                    pc /= 1.0;
                    pb = pc * s;
                    pd = pa * s;
                    prx = pc.atan2(pa).to_degrees();
                } else {
                    pa = 0.0;
                    pc = 0.0;
                    prx = 90.0 - pd.atan2(pb).to_degrees();
                }
                let (cos_rx, sin_rx) = deg_sin_cos(self.rotation + self.shear_x - prx);
                let (cos_ry, sin_ry) = deg_sin_cos(self.rotation + self.shear_y - prx + 90.0);
                let la = cos_rx * self.scale_x;
                let lb = cos_ry * self.scale_y;
                let lc = sin_rx * self.scale_x;
                let ld = sin_ry * self.scale_y;
                self.a = pa * la - pb * lc;
                self.b = pa * lb - pb * ld;
                self.c = pc * la + pd * lc;
                self.d = pc * lb + pd * ld;
            }
            TransformMode::NoScale | TransformMode::NoScaleOrReflection => {
                let (cos, sin) = deg_sin_cos(self.rotation);
                let mut za = pa * cos + pb * sin;
                let mut zc = pc * cos + pd * sin;
                let mut s = (za * za + zc * zc).sqrt();
                if s > 0.00001 {
                    s = 1.0 / s;
                }
                za *= s;
                zc *= s;
                let mut s = (za * za + zc * zc).sqrt();
                if transform == TransformMode::NoScale && (pa * pd - pb * pc < 0.0) {
                    s = -s;
                }
                let r = std::f32::consts::FRAC_PI_2 + zc.atan2(za);
                let zb = r.cos() * s;
                let zd = r.sin() * s;
                let (cos_sx, sin_sx) = deg_sin_cos(self.shear_x);
                let (cos_sy, sin_sy) = deg_sin_cos(90.0 + self.shear_y);
                let la = cos_sx * self.scale_x;
                let lb = cos_sy * self.scale_y;
                let lc = sin_sx * self.scale_x;
                let ld = sin_sy * self.scale_y;
                self.a = za * la + zb * lc;
                self.b = za * lb + zb * ld;
                self.c = zc * la + zd * lc;
                self.d = zc * lb + zd * ld;
            }
        }
    }

    /// 점 하나를 월드로 옮긴다.
    fn apply(&self, x: f32, y: f32) -> [f32; 2] {
        [
            self.a * x + self.b * y + self.world_x,
            self.c * x + self.d * y + self.world_y,
        ]
    }
}

fn deg_sin_cos(degrees: f32) -> (f32, f32) {
    let radians = degrees.to_radians();
    let (sin, cos) = radians.sin_cos();
    (cos, sin)
}

/// 포즈를 만든다.
#[must_use]
pub fn build_pose(
    data: &SkeletonData,
    atlas: &Atlas,
    animation: Option<&str>,
    time: f32,
    skin: Option<&str>,
) -> SpinePose {
    let mut bones: Vec<BoneState> = data.bones.iter().map(BoneState::setup).collect();
    let mut slot_colors: Vec<[f32; 4]> = data.slots.iter().map(|slot| slot.color).collect();
    let mut slot_attachments: Vec<Option<String>> = data
        .slots
        .iter()
        .map(|slot| slot.attachment.clone())
        .collect();
    let mut draw_order: Vec<usize> = (0..data.slots.len()).collect();

    let mut applied = None;
    if let Some(name) = animation
        && let Some(animation) = data.animations.get(name)
    {
        apply_animation(
            animation,
            time,
            &data.bones,
            &mut bones,
            &mut slot_colors,
            &mut slot_attachments,
            &mut draw_order,
        );
        applied = Some(name.to_owned());
    }

    update_world(data, &mut bones);

    let identity = BoneState::identity();
    let mut quads = Vec::new();
    let mut bounds: Option<[f32; 4]> = None;
    for &slot_index in &draw_order {
        let Some(slot) = data.slots.get(slot_index) else {
            continue;
        };
        let Some(attachment_name) = slot_attachments.get(slot_index).and_then(Option::as_ref)
        else {
            continue;
        };
        let Some(attachment) = data.attachment(skin, slot_index, attachment_name) else {
            continue;
        };
        let bone = if slot.bone < bones.len() {
            &bones[slot.bone]
        } else {
            &identity
        };
        let color = slot_colors.get(slot_index).copied().unwrap_or(slot.color);
        if let Some(quad) = quad_for(attachment, atlas, bone, color, slot) {
            grow_bounds(&mut bounds, &quad.corners);
            quads.push(quad);
        }
    }
    SpinePose {
        quads,
        animation: applied,
        bounds,
    }
}

fn apply_animation(
    animation: &AnimationData,
    time: f32,
    setup: &[BoneData],
    bones: &mut [BoneState],
    slot_colors: &mut [[f32; 4]],
    slot_attachments: &mut [Option<String>],
    draw_order: &mut Vec<usize>,
) {
    let duration = animation.duration;
    let time = if duration > 0.0 {
        // 스파인 애니메이션은 반복한다(원본 `AnimationState`의 루프 설정과 같은 기본).
        time.rem_euclid(duration)
    } else {
        0.0
    };
    for timeline in &animation.timelines {
        match timeline {
            Timeline::Bone { bone, kind, keys } => {
                let index = *bone;
                let Some(setup) = setup.get(index) else {
                    continue;
                };
                let setup = (*setup).clone();
                let Some(bone) = bones.get_mut(index) else {
                    continue;
                };
                // 각 타임라인은 **셋업 포즈에 대한 상대값**이다(원본 `Bone.setToSetupPose` 뒤
                // 타임라인 적용). 회전·이동은 더하고, 크기는 곱한다. 첫 키보다 이르면 미적용.
                match kind {
                    BoneTimelineKind::Rotate => {
                        let values = sample_keys(keys, time, 1, &[0.0]);
                        if let Some(value) = values.first() {
                            bone.rotation = setup.rotation + value;
                        }
                    }
                    BoneTimelineKind::Translate => {
                        let values = sample_keys(keys, time, 2, &[0.0, 0.0]);
                        if values.len() == 2 {
                            bone.x = setup.x + values[0];
                            bone.y = setup.y + values[1];
                        }
                    }
                    BoneTimelineKind::TranslateX => {
                        let values = sample_keys(keys, time, 2, &[0.0, 0.0]);
                        if values.len() == 2 {
                            bone.x = setup.x + values[0];
                        }
                    }
                    BoneTimelineKind::TranslateY => {
                        let values = sample_keys(keys, time, 2, &[0.0, 0.0]);
                        if values.len() == 2 {
                            bone.y = setup.y + values[1];
                        }
                    }
                    BoneTimelineKind::Scale => {
                        let values = sample_keys(keys, time, 2, &[1.0, 1.0]);
                        if values.len() == 2 {
                            bone.scale_x = setup.scale_x * values[0];
                            bone.scale_y = setup.scale_y * values[1];
                        }
                    }
                    BoneTimelineKind::ScaleX => {
                        let values = sample_keys(keys, time, 2, &[1.0, 1.0]);
                        if values.len() == 2 {
                            bone.scale_x = setup.scale_x * values[0];
                        }
                    }
                    BoneTimelineKind::ScaleY => {
                        let values = sample_keys(keys, time, 2, &[1.0, 1.0]);
                        if values.len() == 2 {
                            bone.scale_y = setup.scale_y * values[1];
                        }
                    }
                    // 전단은 회전에 더하지 않는다(모듈 설명).
                    BoneTimelineKind::Shear
                    | BoneTimelineKind::ShearX
                    | BoneTimelineKind::ShearY => {}
                }
            }
            Timeline::Color { slot, keys } => {
                if let Some(color) = slot_colors.get_mut(*slot) {
                    let sampled = sample_colors(keys, time, *color);
                    // `rgb`/`alpha` 타임라인의 NaN 채널은 기존 값을 유지한다.
                    for (channel, value) in sampled.iter().enumerate() {
                        if !value.is_nan() {
                            color[channel] = *value;
                        }
                    }
                }
            }
            Timeline::Attachment { slot, keys } => {
                if let Some(attachment) = slot_attachments.get_mut(*slot) {
                    let mut current = attachment.clone();
                    if let Some(first) = keys.first()
                        && time >= first.time
                    {
                        for key in keys {
                            if key.time <= time {
                                current = key.name.clone();
                            } else {
                                break;
                            }
                        }
                        *attachment = current;
                    }
                }
            }
            Timeline::DrawOrder { keys } => {
                let mut pairs: &[(usize, i32)] = &[];
                for (key_time, key_pairs) in keys {
                    if *key_time <= time {
                        pairs = key_pairs;
                    } else {
                        break;
                    }
                }
                if pairs.is_empty() {
                    continue;
                }
                // 원본 `DrawOrderTimeline.apply`: 슬롯을 순서대로 거치며 (슬롯, 오프셋)을 놓고
                // 남은 슬롯을 원래 순서대로 빈 자리에 채운다.
                let slot_count = draw_order.len();
                let mut order: Vec<Option<usize>> = vec![None; slot_count];
                let mut unchanged: Vec<usize> = Vec::with_capacity(slot_count);
                let mut original = 0usize;
                for (slot, offset) in pairs {
                    if *slot >= slot_count {
                        continue;
                    }
                    while original != *slot && original < slot_count {
                        unchanged.push(original);
                        original += 1;
                    }
                    if original >= slot_count {
                        break;
                    }
                    let target = *offset + original as i32;
                    if target >= 0
                        && (target as usize) < slot_count
                        && order[target as usize].is_none()
                    {
                        order[target as usize] = Some(original);
                    }
                    original += 1;
                }
                while original < slot_count {
                    unchanged.push(original);
                    original += 1;
                }
                let mut fill = unchanged.into_iter().rev();
                for slot in order.iter_mut().rev() {
                    if slot.is_none() {
                        *slot = fill.next();
                    }
                }
                let result: Vec<usize> = order.into_iter().flatten().collect();
                if result.len() == slot_count {
                    *draw_order = result;
                }
            }
        }
    }
}

fn update_world(data: &SkeletonData, bones: &mut [BoneState]) {
    for index in 0..bones.len() {
        let transform = data.bones[index].transform;
        let parent = data.bones[index]
            .parent
            .filter(|parent| *parent < bones.len())
            .map_or_else(BoneState::identity, |parent| bones[parent]);
        bones[index].update_world(&parent, transform);
    }
}

fn quad_for(
    attachment: &Attachment,
    atlas: &Atlas,
    bone: &BoneState,
    color: [f32; 4],
    slot: &SlotData,
) -> Option<SpineQuad> {
    match attachment {
        Attachment::Region(region) => {
            if !region.is_drawable() {
                return None;
            }
            let atlas_region = atlas.region(&region.path)?;
            let page = atlas_region.page.clone();
            let page_width = atlas.page(&page).map_or(1, |page| page.width.max(1)) as f32;
            let page_height = atlas.page(&page).map_or(1, |page| page.height.max(1)) as f32;
            let (u, v, u2, v2) = if atlas_region.rotate == 90 {
                (
                    atlas_region.x as f32 / page_width,
                    atlas_region.y as f32 / page_height,
                    atlas_region.x.saturating_add(atlas_region.height) as f32 / page_width,
                    atlas_region.y.saturating_add(atlas_region.width) as f32 / page_height,
                )
            } else {
                (
                    atlas_region.x as f32 / page_width,
                    atlas_region.y as f32 / page_height,
                    atlas_region.x.saturating_add(atlas_region.width) as f32 / page_width,
                    atlas_region.y.saturating_add(atlas_region.height) as f32 / page_height,
                )
            };
            // 우리 좌표는 y가 아래로 증가하므로 v가 위쪽이다(스파인 UV는 y-up). 회전이 있으면
            // 텍셀 사각형을 같은 방향으로 돌려 네 꼭짓점 UV를 다시 배정한다.
            let uvs = match atlas_region.rotate {
                90 => [[u2, v], [u, v], [u, v2], [u2, v2]],
                180 => [[u2, v2], [u, v2], [u, v], [u2, v]],
                270 => [[u, v2], [u, v], [u2, v], [u2, v2]],
                _ => [[u, v], [u2, v], [u2, v2], [u, v2]],
            };
            let half_width = region.width * 0.5 * region.scale_x;
            let half_height = region.height * 0.5 * region.scale_y;
            let radians = region.rotation.to_radians();
            let (sin, cos) = radians.sin_cos();
            let local = [
                (-half_width, -half_height),
                (half_width, -half_height),
                (half_width, half_height),
                (-half_width, half_height),
            ];
            let mut corners = [[0.0_f32; 2]; 4];
            for (slot_corner, (x, y)) in corners.iter_mut().zip(local) {
                let rotated_x = x * cos - y * sin + region.x;
                let rotated_y = x * sin + y * cos + region.y;
                *slot_corner = bone.apply(rotated_x, rotated_y);
            }
            Some(SpineQuad {
                page,
                corners,
                uvs,
                color,
                blend: slot.blend,
            })
        }
        Attachment::Mesh(mesh) => {
            let atlas_region = atlas.region(&mesh.path)?;
            let page = atlas_region.page.clone();
            let page_width = atlas.page(&page).map_or(1, |page| page.width.max(1)) as f32;
            let page_height = atlas.page(&page).map_or(1, |page| page.height.max(1)) as f32;
            let (width, height) = if mesh.bounds[2] > 0.0 && mesh.bounds[3] > 0.0 {
                (mesh.bounds[2], mesh.bounds[3])
            } else {
                (atlas_region.width as f32, atlas_region.height as f32)
            };
            let corners = [
                bone.apply(0.0, 0.0),
                bone.apply(width, 0.0),
                bone.apply(width, height),
                bone.apply(0.0, height),
            ];
            let (u, v, u2, v2) = if atlas_region.rotate == 90 {
                (
                    atlas_region.x as f32 / page_width,
                    atlas_region.y as f32 / page_height,
                    atlas_region.x.saturating_add(atlas_region.height) as f32 / page_width,
                    atlas_region.y.saturating_add(atlas_region.width) as f32 / page_height,
                )
            } else {
                (
                    atlas_region.x as f32 / page_width,
                    atlas_region.y as f32 / page_height,
                    atlas_region.x.saturating_add(atlas_region.width) as f32 / page_width,
                    atlas_region.y.saturating_add(atlas_region.height) as f32 / page_height,
                )
            };
            let uvs = match atlas_region.rotate {
                90 => [[u2, v], [u, v], [u, v2], [u2, v2]],
                180 => [[u2, v2], [u, v2], [u, v], [u2, v]],
                270 => [[u, v2], [u, v], [u2, v], [u2, v2]],
                _ => [[u, v], [u2, v], [u2, v2], [u, v2]],
            };
            Some(SpineQuad {
                page,
                corners,
                uvs,
                color,
                blend: slot.blend,
            })
        }
        _ => None,
    }
}

fn grow_bounds(bounds: &mut Option<[f32; 4]>, corners: &[[f32; 2]; 4]) {
    let mut left = f32::INFINITY;
    let mut top = f32::INFINITY;
    let mut right = f32::NEG_INFINITY;
    let mut bottom = f32::NEG_INFINITY;
    for corner in corners {
        if !corner[0].is_finite() || !corner[1].is_finite() {
            return;
        }
        left = left.min(corner[0]);
        top = top.min(corner[1]);
        right = right.max(corner[0]);
        bottom = bottom.max(corner[1]);
    }
    let current = bounds.get_or_insert([left, top, right, bottom]);
    current[0] = current[0].min(left);
    current[1] = current[1].min(top);
    current[2] = current[2].max(right);
    current[3] = current[3].max(bottom);
}

/// 스킨 이름 목록(기본 스킨 포함).
#[must_use]
pub fn skin_names(data: &SkeletonData) -> Vec<String> {
    let mut names: Vec<String> = data.skins.keys().cloned().collect();
    if names.is_empty() {
        names.push("default".to_owned());
    }
    names
}

/// 슬롯 이름 → 인덱스 표(진단용).
#[must_use]
pub fn slot_table(data: &SkeletonData) -> BTreeMap<String, usize> {
    data.slots
        .iter()
        .enumerate()
        .map(|(index, slot)| (slot.name.clone(), index))
        .collect()
}
