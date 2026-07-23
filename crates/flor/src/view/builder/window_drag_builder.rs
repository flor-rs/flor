use crate::signal::create_updater_with_id;
use crate::view::{ViewIdentity, WindowDragPolicy, VIEW_STORAGE};

pub trait WindowDragBuilder {
    fn window_drag_area(self) -> Self;
    fn window_drag_policy<F>(self, policy: F) -> Self
    where
        F: Fn() -> WindowDragPolicy + 'static;
}

impl<V: ViewIdentity> WindowDragBuilder for V {
    fn window_drag_area(self) -> Self {
        self.window_drag_policy(|| WindowDragPolicy::Allow)
    }

    fn window_drag_policy<F>(self, policy: F) -> Self
    where
        F: Fn() -> WindowDragPolicy + 'static,
    {
        let view_id = self.identity();
        let (effect_id, initial_policy) = create_updater_with_id(
            move || policy(),
            move |policy| {
                VIEW_STORAGE
                    .window_drag_policy
                    .write()
                    .insert(view_id, policy);
            },
        );
        view_id.pending_effect_id(effect_id);
        VIEW_STORAGE
            .window_drag_policy
            .write()
            .insert(view_id, initial_policy);
        self
    }
}
