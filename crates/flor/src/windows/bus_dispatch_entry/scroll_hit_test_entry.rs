//! 滚轮命中测试入口
//!
//! 普通 hit-test 需要精确落到最深叶子节点，再向上找 scroll view。
//! 大列表场景下这会扫描大量 label。滚轮只需要找到鼠标所在的滚动容器，
//! 因此命中到 scroll view 后直接返回，避免每次滚动都遍历其全部子节点。

use crate::view::{View, ViewId, VIEW_STORAGE};
use flor_base::platform::{KeyState, MousePosition};
use flor_base::types::{Rect, Transform2D};
use platform::WindowId;
use taffy::{Display, Overflow, Point};

pub fn scroll_hit_test_entry(
    window_id: WindowId,
    mouse_pos: MousePosition,
    key_state: KeyState,
) -> ViewId {
    let root_id = window_id.view_id();
    let mouse_point = (mouse_pos.x as f32, mouse_pos.y as f32);

    let views = VIEW_STORAGE.views.read();
    let child_ids = VIEW_STORAGE.child_ids.read();
    let states = VIEW_STORAGE.states.read();
    let visual = VIEW_STORAGE.visual.read();
    let accumulated_transform = VIEW_STORAGE.accumulated_transform.read();

    scroll_hit_test_recursive(
        root_id,
        mouse_point,
        key_state,
        None,
        &views,
        &child_ids,
        &states,
        &visual,
        &accumulated_transform,
    )
    .unwrap_or(root_id)
}

fn scroll_hit_test_recursive(
    view_id: ViewId,
    mouse_point: (f32, f32),
    key_state: KeyState,
    parent_clip: Option<Rect<f32, f32>>,
    views: &slotmap::SecondaryMap<ViewId, parking_lot::RwLock<Box<dyn View + Send + Sync>>>,
    child_ids: &slotmap::SecondaryMap<ViewId, Vec<ViewId>>,
    states: &slotmap::SecondaryMap<ViewId, parking_lot::RwLock<crate::view::ViewState>>,
    visual: &slotmap::SecondaryMap<ViewId, ()>,
    accumulated_transform: &slotmap::SecondaryMap<ViewId, Transform2D>,
) -> Option<ViewId> {
    if visual.get(view_id).is_none() {
        return None;
    }

    let state_lock = states.get(view_id)?;
    let state = state_lock.read();
    let style = state.layout_style.get_data_borrow(view_id.control_state());
    if style.display == Display::None {
        return None;
    }

    let layout_size = state.layout.size;
    let transform = accumulated_transform
        .get(view_id)
        .copied()
        .unwrap_or(Transform2D::IDENTITY);

    let local_mouse_point = transform.inverse_transform_point(mouse_point.0, mouse_point.1)?;

    let current_clip = if style.overflow != Point::<Overflow>::default() {
        let mut left = f32::NEG_INFINITY;
        let mut top = f32::NEG_INFINITY;
        let mut right = f32::INFINITY;
        let mut bottom = f32::INFINITY;

        if style.overflow.x != Overflow::Visible || style.overflow.y != Overflow::Visible {
            let (min_x, min_y, width, height) =
                transform.transform_rect(0.0, 0.0, layout_size.width, layout_size.height);

            if style.overflow.x != Overflow::Visible {
                left = min_x;
                right = min_x + width;
            }
            if style.overflow.y != Overflow::Visible {
                top = min_y;
                bottom = min_y + height;
            }
        }

        let clip = Rect::from_ltrb(left, top, right, bottom);
        Some(parent_clip.map_or(clip, |parent| clip.clip_intersection(&parent)))
    } else {
        parent_clip
    };

    if let Some(clip) = current_clip {
        if !clip.contains_point(mouse_point.0, mouse_point.1) {
            return None;
        }
    }

    let in_bounds = local_mouse_point.0 >= 0.0
        && local_mouse_point.0 <= layout_size.width
        && local_mouse_point.1 >= 0.0
        && local_mouse_point.1 <= layout_size.height;

    let is_scroll_view =
        style.overflow.x == Overflow::Scroll || style.overflow.y == Overflow::Scroll;

    if in_bounds {
        if let Some(view_lock) = views.get(view_id) {
            let view = view_lock.read();
            if view.on_hit_test_overlay(
                MousePosition {
                    x: local_mouse_point.0 as i32,
                    y: local_mouse_point.1 as i32,
                },
                key_state,
            ) {
                return Some(view_id);
            }
        }
    }

    if let Some(children) = child_ids.get(view_id) {
        for &child_id in children.iter().rev() {
            if visual.get(child_id).is_none() {
                continue;
            }

            if let Some(result) = scroll_hit_test_recursive(
                child_id,
                mouse_point,
                key_state,
                current_clip,
                views,
                child_ids,
                states,
                visual,
                accumulated_transform,
            ) {
                return Some(result);
            }
        }
    }

    if in_bounds && is_scroll_view {
        return Some(view_id);
    }

    None
}
