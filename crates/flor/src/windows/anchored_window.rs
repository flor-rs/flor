use crate::view::ViewId;
use crate::windows::{WindowEntryVisit, WindowRequestApi};
use flor_base::platform::WindowApi;
use once_cell::sync::Lazy;
use parking_lot::Mutex;
use platform::WindowId;

/// Tracks popup windows that should stay positioned relative to a view in a parent window.
///
/// The quantity is bound to be small, so using a `Vec` will yield better performance; there is no need to use `slotmap::SecondaryMap`.
static ANCHORED_WINDOWS: Lazy<Mutex<Vec<AnchoredWindow>>> = Lazy::new(|| Mutex::new(Vec::new()));

/// Runtime state for one anchored popup window.
#[derive(Clone, Copy, Debug)]
struct AnchoredWindow {
    parent_window_id: WindowId,
    anchor_view_id: ViewId,
    window_id: WindowId,
    size: (u32, u32),
    last_position: Option<(i32, i32)>,
}

/// Registers a window as anchored to a view inside a parent window.
///
/// The window identified by `window_id` is expected to be an already-created popup or child
/// window. After registration, calls to [`update_anchored_windows`] for the parent window will
/// recompute the popup position from `anchor_view_id` and move it when the anchor moves.
///
/// If `window_id` is already registered, its parent window, anchor view, size, and cached position
/// are updated in place.
///
/// This function only records the anchoring relationship. It does not create, move, show, or
/// destroy the popup window.
pub fn register_anchored_window(
    parent_window_id: WindowId,
    anchor_view_id: ViewId,
    window_id: WindowId,
    size: (u32, u32),
    initial_position: (i32, i32),
) {
    let mut anchored_windows = ANCHORED_WINDOWS.lock();
    if let Some(anchor) = anchored_windows
        .iter_mut()
        .find(|anchor| anchor.window_id == window_id)
    {
        anchor.parent_window_id = parent_window_id;
        anchor.anchor_view_id = anchor_view_id;
        anchor.size = size;
        anchor.last_position = Some(initial_position);
        return;
    }

    anchored_windows.push(AnchoredWindow {
        parent_window_id,
        anchor_view_id,
        window_id,
        size,
        last_position: Some(initial_position),
    });
}

/// Removes the anchored-window registration for `window_id`.
///
/// This only removes the tracking entry. It does not destroy the window; callers that are closing a
/// popup should also request or perform window destruction separately.
pub fn unregister_anchored_window(window_id: WindowId) {
    ANCHORED_WINDOWS
        .lock()
        .retain(|anchor| anchor.window_id != window_id);
}

/// Updates all popup windows anchored to views in `parent_window_id`.
///
/// This is intended to run after the parent window's layout has been refreshed. Each registered
/// popup is processed as follows:
///
/// - stale popup windows that no longer exist are removed from the registry;
/// - popups whose anchor can no longer produce a valid position are unregistered and destroyed;
/// - popups whose computed position changed are moved to the new position.
///
/// Window operations are performed after the registry lock is released, so platform calls are not
/// made while holding the global anchored-window mutex.
pub fn update_anchored_windows(parent_window_id: WindowId) {
    let anchors = {
        let anchored_windows = ANCHORED_WINDOWS.lock();
        anchored_windows
            .iter()
            .copied()
            .filter(|anchor| anchor.parent_window_id == parent_window_id)
            .collect::<Vec<_>>()
    };

    let mut stale_windows = Vec::new();
    let mut destroy_windows = Vec::new();
    let mut move_windows = Vec::new();

    for anchor in anchors {
        if anchor.window_id.entry().is_none() {
            stale_windows.push(anchor.window_id);
            continue;
        }

        match anchored_window_position(anchor.parent_window_id, anchor.anchor_view_id, anchor.size)
        {
            Some(position) if anchor.last_position != Some(position) => {
                move_windows.push((anchor.window_id, position));
            }
            Some(_) => {}
            None => {
                destroy_windows.push(anchor.window_id);
            }
        }
    }

    {
        let mut anchored_windows = ANCHORED_WINDOWS.lock();
        anchored_windows.retain(|anchor| {
            !stale_windows.contains(&anchor.window_id)
                && !destroy_windows.contains(&anchor.window_id)
        });
        for (window_id, position) in &move_windows {
            if let Some(anchor) = anchored_windows
                .iter_mut()
                .find(|anchor| anchor.window_id == *window_id)
            {
                anchor.last_position = Some(*position);
            }
        }
    }

    for window_id in destroy_windows {
        window_id.request_destroy();
    }
    for (window_id, position) in move_windows {
        let _ = window_id.set_position(position);
    }
}

/// Computes the top-left position for a popup anchored to a view.
///
/// The returned position is in the same coordinate space as [`WindowApi::set_position`]. The
/// calculation uses the parent window's client rectangle, the anchor view's transformed window
/// location, and the anchor view's current layout size.
///
/// Placement prefers the area below the anchor. If there is not enough room below and there is more
/// room above, the popup is placed above the anchor. The horizontal position is clamped so the popup
/// remains inside the parent window's client area when possible.
///
/// Returns `None` when the anchor does not belong to `parent_window_id`, the required window or view
/// state cannot be read, or the anchor is fully outside the parent window's client area.
pub fn anchored_window_position(
    parent_window_id: WindowId,
    anchor_view_id: ViewId,
    size: (u32, u32),
) -> Option<(i32, i32)> {
    if anchor_view_id.window_id()? != parent_window_id {
        return None;
    }

    let (client_x, client_y, client_w, client_h) = parent_window_id.get_client_rect().ok()?;
    let (anchor_x, anchor_y) = anchor_view_id.window_location().ok()?;
    let layout = anchor_view_id.layout().ok()?;

    let anchor_w = layout.size.width.max(1.0);
    let anchor_h = layout.size.height.max(1.0);
    let popup_w = size.0 as f32;
    let popup_h = size.1 as f32;
    let client_w = client_w as f32;
    let client_h = client_h as f32;
    let gap = 2.0;

    if anchor_x + anchor_w < 0.0
        || anchor_x > client_w
        || anchor_y + anchor_h < 0.0
        || anchor_y > client_h
    {
        return None;
    }

    let below_y = anchor_y + anchor_h + gap;
    let above_y = anchor_y - popup_h - gap;
    let space_below = client_h - below_y;
    let space_above = anchor_y - gap;

    let popup_y = if space_below >= popup_h || space_below >= space_above {
        below_y.min((client_h - popup_h).max(0.0))
    } else {
        above_y.max(0.0)
    };

    let popup_x = anchor_x.min((client_w - popup_w).max(0.0)).max(0.0);

    Some((
        client_x + popup_x.round() as i32,
        client_y + popup_y.round() as i32,
    ))
}
