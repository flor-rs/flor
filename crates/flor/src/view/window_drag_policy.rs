#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WindowDragPolicy {
    Inherit,
    Allow,
    Deny,
}
