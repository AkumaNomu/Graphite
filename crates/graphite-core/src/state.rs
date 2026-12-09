use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering};

use crate::diagnostics::DiagnosticsState;
use crate::storage::StorageService;
use crate::vault::VaultService;

/// Root backend state managed by Tauri with explicit per-domain ownership.
pub struct AppState {
    pub diagnostics: DiagnosticsState,
    pub storage: StorageService,
    pub vaults: VaultService,
    exiting: AtomicBool,
    shortcut_warning: Mutex<Option<String>>,
}

impl AppState {
    pub fn new(storage: StorageService) -> Self {
        Self {
            diagnostics: DiagnosticsState::default(),
            storage,
            vaults: VaultService::default(),
            exiting: AtomicBool::new(false),
            shortcut_warning: Mutex::new(None),
        }
    }

    pub fn is_exiting(&self) -> bool {
        self.exiting.load(Ordering::Acquire)
    }

    pub fn mark_exiting(&self) {
        self.exiting.store(true, Ordering::Release);
    }

    pub fn set_shortcut_warning(&self, warning: Option<String>) {
        if let Ok(mut guard) = self.shortcut_warning.lock() {
            *guard = warning;
        }
    }

    pub fn shortcut_warning(&self) -> Option<String> {
        self.shortcut_warning
            .lock()
            .ok()
            .and_then(|guard| guard.clone())
    }
}
