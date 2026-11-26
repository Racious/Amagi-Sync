//! 同一台裝置上 UI 與 CLI 共用的互斥鎖（企劃 §3）。
//!
//! 以作業系統檔案鎖實作：行程結束（含崩潰）時由系統自動釋放，不會留下需要手動清除的鎖。

use std::fs::{File, OpenOptions, TryLockError};
use std::path::Path;

use crate::JournalError;

/// 持有期間其他行程（或同行程的其他 handle）無法取得同一把鎖；drop 時釋放。
#[derive(Debug)]
pub struct SyncLock {
    _file: File,
}

impl SyncLock {
    /// 立即嘗試取得，不等待；已被占用回傳 [`JournalError::Busy`]。
    pub fn try_acquire(path: &Path) -> Result<SyncLock, JournalError> {
        let file = OpenOptions::new()
            .create(true)
            .truncate(false)
            .read(true)
            .write(true)
            .open(path)
            .map_err(|e| JournalError::Io(e.to_string()))?;
        match file.try_lock() {
            Ok(()) => Ok(SyncLock { _file: file }),
            Err(TryLockError::WouldBlock) => Err(JournalError::Busy),
            Err(TryLockError::Error(e)) => Err(JournalError::Io(e.to_string())),
        }
    }
}
