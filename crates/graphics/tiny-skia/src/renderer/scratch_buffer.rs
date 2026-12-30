use std::collections::TryReserveError;
use std::ops::{Deref, DerefMut};

const SHRINK_DELAY: u32 = 120;

/// 支持延迟缩容的临时工作缓冲区
pub(super) struct ScratchBuffer {
    data: Vec<u8>,

    /// 缩容时保留的最小容量
    retain: usize,

    /// 本帧最大使用量
    frame_peak: usize,

    /// 连续低使用量帧数
    idle_frames: u32,
}

impl ScratchBuffer {
    pub const TEXT_SHADOW_RETAIN_BYTES: usize = 1024 * 1024;

    pub(super) fn new(retain: usize) -> Self {
        Self {
            data: Vec::new(),
            retain,
            frame_peak: 0,
            idle_frames: 0,
        }
    }

    /// 准备指定大小的缓冲区，并将内容清零
    pub(super) fn prepare(&mut self, len: usize) -> Result<(), TryReserveError> {
        self.data.clear();
        self.data.try_reserve_exact(len)?;
        self.data.resize(len, 0);

        self.frame_peak = self.frame_peak.max(len);

        Ok(())
    }

    /// 每帧结束时检查是否需要缩容
    pub(super) fn finish_frame(&mut self) {
        let peak = std::mem::take(&mut self.frame_peak);
        let capacity = self.data.capacity();

        self.data.clear();

        if capacity <= self.retain || peak > capacity / 2 {
            self.idle_frames = 0;
            return;
        }

        self.idle_frames += 1;

        if self.idle_frames >= SHRINK_DELAY {
            self.data.shrink_to((capacity / 2).max(self.retain));

            self.idle_frames = 0;
        }
    }
}

impl Deref for ScratchBuffer {
    type Target = [u8];

    #[inline]
    fn deref(&self) -> &Self::Target {
        self.data.as_slice()
    }
}

impl DerefMut for ScratchBuffer {
    #[inline]
    fn deref_mut(&mut self) -> &mut Self::Target {
        self.data.as_mut_slice()
    }
}
