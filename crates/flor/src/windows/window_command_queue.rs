use crate::error::Error;
use flor_base::platform::{WindowApi, WindowMode};
use once_cell::sync::Lazy;
use parking_lot::Mutex;
use platform::WindowId;
use slotmap::{new_key_type, SlotMap};
use std::collections::VecDeque;

/// Completion callback invoked after an enqueued window command has finished executing.
type WindowCommandCompletion = Box<dyn FnOnce(Result<(), Error>) + Send + 'static>;

new_key_type! {
    struct WindowCommandId;
}

/// Global FIFO queue for deferred window operations.
static WINDOW_COMMAND_QUEUE: Lazy<Mutex<WindowCommandQueue>> =
    Lazy::new(|| Mutex::new(WindowCommandQueue::default()));
/// Completion callbacks waiting to run after command execution.
static WINDOW_COMMAND_COMPLETION_QUEUE: Lazy<Mutex<VecDeque<QueuedWindowCommandCompletion>>> =
    Lazy::new(|| Mutex::new(VecDeque::new()));

/// Enqueues platform window operations for execution on the Flor event loop.
///
/// The `request_*` methods do not execute their operation immediately. They append a command to the
/// global window command queue and return a [`WindowCommandRequest`] that can be used to attach a
/// completion callback.
///
/// When the `cross-thread-window-commands` feature is enabled, enqueueing a command wakes the event
/// loop so commands submitted from another thread can be processed promptly. Without that feature,
/// commands are still queued, but they are only processed when the event loop wakes naturally.
pub trait WindowRequestApi {
    fn request_update_window(self) -> WindowCommandRequest;
    fn request_show(self) -> WindowCommandRequest;
    fn request_hide(self) -> WindowCommandRequest;
    fn request_set_window_mode(self, mode: WindowMode) -> WindowCommandRequest;
    fn request_set_left(self, left: i32) -> WindowCommandRequest;
    fn request_set_top(self, top: i32) -> WindowCommandRequest;
    fn request_set_position(self, pos: (i32, i32)) -> WindowCommandRequest;
    fn request_set_width(self, width: u32) -> WindowCommandRequest;
    fn request_set_height(self, height: u32) -> WindowCommandRequest;
    fn request_set_size(self, size: (u32, u32)) -> WindowCommandRequest;
    fn request_destroy(self) -> WindowCommandRequest;
    fn request_drag_window(self) -> WindowCommandRequest;
}

impl WindowRequestApi for WindowId {
    fn request_update_window(self) -> WindowCommandRequest {
        WindowCommandRequest::new(WindowCommandKind::UpdateWindow { window_id: self })
    }

    fn request_show(self) -> WindowCommandRequest {
        WindowCommandRequest::new(WindowCommandKind::Show { window_id: self })
    }

    fn request_hide(self) -> WindowCommandRequest {
        WindowCommandRequest::new(WindowCommandKind::Hide { window_id: self })
    }

    fn request_set_window_mode(self, mode: WindowMode) -> WindowCommandRequest {
        WindowCommandRequest::new(WindowCommandKind::SetWindowMode {
            window_id: self,
            mode,
        })
    }

    fn request_set_left(self, left: i32) -> WindowCommandRequest {
        WindowCommandRequest::new(WindowCommandKind::SetLeft {
            window_id: self,
            left,
        })
    }

    fn request_set_top(self, top: i32) -> WindowCommandRequest {
        WindowCommandRequest::new(WindowCommandKind::SetTop {
            window_id: self,
            top,
        })
    }

    fn request_set_position(self, pos: (i32, i32)) -> WindowCommandRequest {
        WindowCommandRequest::new(WindowCommandKind::SetPosition {
            window_id: self,
            pos,
        })
    }

    fn request_set_width(self, width: u32) -> WindowCommandRequest {
        WindowCommandRequest::new(WindowCommandKind::SetWidth {
            window_id: self,
            width,
        })
    }

    fn request_set_height(self, height: u32) -> WindowCommandRequest {
        WindowCommandRequest::new(WindowCommandKind::SetHeight {
            window_id: self,
            height,
        })
    }

    fn request_set_size(self, size: (u32, u32)) -> WindowCommandRequest {
        WindowCommandRequest::new(WindowCommandKind::SetSize {
            window_id: self,
            size,
        })
    }

    fn request_destroy(self) -> WindowCommandRequest {
        WindowCommandRequest::new(WindowCommandKind::Destroy { window_id: self })
    }

    fn request_drag_window(self) -> WindowCommandRequest {
        WindowCommandRequest::new(WindowCommandKind::DragWindow { window_id: self })
    }
}

/// A handle for attaching a completion callback to an enqueued window command.
///
/// The handle is intentionally single-use and not cloneable. Call [`WindowCommandRequest::result`]
/// immediately after creating the request if the command result is needed. Moving this handle to
/// another thread before attaching the callback is not supported; the event loop may execute and
/// remove the command before the callback is registered.
pub struct WindowCommandRequest {
    id: WindowCommandId,
}

impl WindowCommandRequest {
    fn new(kind: WindowCommandKind) -> Self {
        let id = enqueue_window_command(WindowCommand {
            kind,
            completion: None,
        });
        Self { id }
    }

    /// Attaches a completion callback to this command request.
    ///
    /// The callback runs during [`flush_window_commands`] after command execution, not immediately
    /// from this method. It must be attached promptly after the request is created. If the command
    /// has already been executed and removed from the queue, the callback is queued with an error.
    pub fn result(self, callback: impl FnOnce(Result<(), Error>) + Send + 'static) {
        let callback = Box::new(callback) as WindowCommandCompletion;
        let mut callback = Some(callback);

        {
            let mut queue = WINDOW_COMMAND_QUEUE.lock();
            if let Some(command) = queue.commands.get_mut(self.id) {
                debug_assert!(command.completion.is_none());
                command.completion = callback.take();
            }
        }

        if let Some(callback) = callback {
            enqueue_window_command_completion(
                callback,
                Err(Error::InitError(
                    "window command result callback was registered after command execution"
                        .to_string(),
                )),
            );
        }
    }
}

#[derive(Default)]
struct WindowCommandQueue {
    /// Command storage keyed by stable request IDs.
    commands: SlotMap<WindowCommandId, WindowCommand>,
    /// FIFO command order. IDs are stored separately so callbacks can be attached by request ID.
    order: VecDeque<WindowCommandId>,
}

struct WindowCommand {
    kind: WindowCommandKind,
    completion: Option<WindowCommandCompletion>,
}

struct QueuedWindowCommandCompletion {
    completion: WindowCommandCompletion,
    result: Result<(), Error>,
}

enum WindowCommandKind {
    UpdateWindow {
        window_id: WindowId,
    },
    Show {
        window_id: WindowId,
    },
    Hide {
        window_id: WindowId,
    },
    SetWindowMode {
        window_id: WindowId,
        mode: WindowMode,
    },
    SetLeft {
        window_id: WindowId,
        left: i32,
    },
    SetTop {
        window_id: WindowId,
        top: i32,
    },
    SetPosition {
        window_id: WindowId,
        pos: (i32, i32),
    },
    SetWidth {
        window_id: WindowId,
        width: u32,
    },
    SetHeight {
        window_id: WindowId,
        height: u32,
    },
    SetSize {
        window_id: WindowId,
        size: (u32, u32),
    },
    Destroy {
        window_id: WindowId,
    },
    DragWindow {
        window_id: WindowId,
    },
}

impl WindowCommand {
    fn execute(self) {
        let result = match self.kind {
            WindowCommandKind::UpdateWindow { window_id } => {
                window_id.update_window().map_err(Error::from)
            }
            WindowCommandKind::Show { window_id } => window_id.show().map_err(Error::from),
            WindowCommandKind::Hide { window_id } => window_id.hide().map_err(Error::from),
            WindowCommandKind::SetWindowMode { window_id, mode } => {
                window_id.set_window_mode(mode).map_err(Error::from)
            }
            WindowCommandKind::SetLeft { window_id, left } => {
                window_id.set_left(left).map_err(Error::from)
            }
            WindowCommandKind::SetTop { window_id, top } => {
                window_id.set_top(top).map_err(Error::from)
            }
            WindowCommandKind::SetPosition { window_id, pos } => {
                window_id.set_position(pos).map_err(Error::from)
            }
            WindowCommandKind::SetWidth { window_id, width } => {
                window_id.set_width(width).map_err(Error::from)
            }
            WindowCommandKind::SetHeight { window_id, height } => {
                window_id.set_height(height).map_err(Error::from)
            }
            WindowCommandKind::SetSize { window_id, size } => {
                window_id.set_size(size).map_err(Error::from)
            }
            WindowCommandKind::Destroy { window_id } => window_id.destroy().map_err(Error::from),
            WindowCommandKind::DragWindow { window_id } => {
                window_id.drag_window().map_err(Error::from)
            }
        };

        if let Some(completion) = self.completion {
            enqueue_window_command_completion(completion, result);
        }
    }
}

fn enqueue_window_command(command: WindowCommand) -> WindowCommandId {
    let id = {
        let mut queue = WINDOW_COMMAND_QUEUE.lock();
        let id = queue.commands.insert(command);
        queue.order.push_back(id);
        id
    };

    #[cfg(feature = "cross-thread-window-commands")]
    platform::wake_event_loop();

    id
}

fn enqueue_window_command_completion(
    completion: WindowCommandCompletion,
    result: Result<(), Error>,
) {
    WINDOW_COMMAND_COMPLETION_QUEUE
        .lock()
        .push_back(QueuedWindowCommandCompletion { completion, result });

    #[cfg(feature = "cross-thread-window-commands")]
    platform::wake_event_loop();
}

/// Executes the current batch of queued window commands and their completion callbacks.
///
/// Commands are processed in FIFO order. Commands enqueued while this function is running are left
/// for a later flush, which prevents recursive command execution from extending the current batch.
///
pub fn flush_window_commands() {
    let mut pending = {
        let mut queue = WINDOW_COMMAND_QUEUE.lock();
        std::mem::take(&mut queue.order)
    };

    while let Some(id) = pending.pop_front() {
        let command = WINDOW_COMMAND_QUEUE.lock().commands.remove(id);
        if let Some(command) = command {
            command.execute();
        }
    }

    flush_window_command_completions();
}

fn flush_window_command_completions() {
    let mut pending = {
        let mut queue = WINDOW_COMMAND_COMPLETION_QUEUE.lock();
        std::mem::take(&mut *queue)
    };

    while let Some(QueuedWindowCommandCompletion { completion, result }) = pending.pop_front() {
        completion(result);
    }
}
