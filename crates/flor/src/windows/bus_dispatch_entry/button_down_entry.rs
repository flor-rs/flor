use crate::log_error::ResultLogExt;
use crate::view::{ViewId, WindowDragPolicy, VIEW_STORAGE};
use crate::windows::{WindowBusDispatchEntry, WindowEntryVisit};
use flor_base::platform::{KeyState, MousePosition, WindowApi};
use platform::WindowId;

pub fn button_down_entry(window_id: WindowId, key_state: KeyState, mouse_position: MousePosition) {
    // tooltip: 鼠标按下时隐藏 tooltip
    let tooltip_target = window_id.entry().and_then(|v| v.tooltip_shown_for);
    if let Some(view_id) = tooltip_target {
        if let Some(view_lock) = VIEW_STORAGE.views.read().get(view_id) {
            view_lock.write().call_tooltip_hide();
        }
        window_id.entry_mut().map(|mut v| {
            v.tooltip_hover_start = None;
            v.tooltip_shown_for = None;
        });
    }

    let capture_view_id = window_id.entry().and_then(|v| v.capture_view_id);
    let view_id =
        capture_view_id.unwrap_or(window_id.bus_hit_test_entry(mouse_position, key_state));

    if capture_view_id.is_none() && should_drag_window(view_id, mouse_position) {
        window_id
            .drag_window()
            .warn_on_err("failed to start window drag");
        return;
    }

    if let Some(view) = VIEW_STORAGE.views.read().get(view_id) {
        window_id
            .entry_mut()
            .map(|mut v| v.l_down_view_id = Some(view_id));
        VIEW_STORAGE.pressed.write().insert(view_id, ());
        // 转换为控件局部坐标
        let local_pos = view_id.window_to_local_position(mouse_position);
        view.write().call_button_down(key_state, local_pos);
        window_id.request_redraw();
    }
}

fn should_drag_window(hit_view_id: ViewId, mouse_position: MousePosition) -> bool {
    let mut current = Some(hit_view_id);

    while let Some(view_id) = current {
        let policy = VIEW_STORAGE
            .window_drag_policy
            .read()
            .get(view_id)
            .copied()
            .or_else(|| {
                VIEW_STORAGE
                    .views
                    .read()
                    .get(view_id)
                    .map(|view| view.read().on_window_drag_policy())
            })
            .unwrap_or(WindowDragPolicy::Deny);

        match policy {
            WindowDragPolicy::Deny => return false,
            WindowDragPolicy::Inherit => {
                current = view_id.parent_view_id();
            }
            WindowDragPolicy::Allow => {
                let local_position = view_id.window_to_local_position(mouse_position);
                return VIEW_STORAGE
                    .views
                    .read()
                    .get(view_id)
                    .map(|view| view.read().on_window_drag_hit_test(local_position))
                    .unwrap_or(false);
            }
        }
    }

    false
}
