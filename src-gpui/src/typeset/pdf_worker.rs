use std::path::PathBuf;
use std::sync::mpsc;
use std::thread::{self, JoinHandle};

use pdfium_render::prelude::*;

use crate::typeset::pdf::{
    MAX_PDF_BITMAP_CACHE_BYTES, PdfCacheKey, PdfOutlineItem, PdfPageBitmap, PdfRotation,
};

pub enum PdfWorkerRequest {
    OpenBytes {
        generation: u64,
        bytes: Vec<u8>,
        password: Option<String>,
    },
    RenderPage {
        key: PdfCacheKey,
        target_width_px: i32,
    },
    SearchText {
        generation: u64,
        query: String,
    },
    Close,
    Shutdown,
}

pub enum PdfWorkerResponse {
    Opened {
        generation: u64,
        page_count: usize,
        outline: Vec<PdfOutlineItem>,
    },
    Rendered {
        key: PdfCacheKey,
        bitmap: PdfPageBitmap,
    },
    SearchResults {
        generation: u64,
        pages: Vec<usize>,
    },
    Error {
        generation: u64,
        message: String,
    },
}

pub struct PdfWorkerHandle {
    tx: mpsc::Sender<PdfWorkerRequest>,
    pub rx: mpsc::Receiver<PdfWorkerResponse>,
    thread: Option<JoinHandle<()>>,
}

impl PdfWorkerHandle {
    pub fn spawn() -> Self {
        let (req_tx, req_rx) = mpsc::channel::<PdfWorkerRequest>();
        let (resp_tx, resp_rx) = mpsc::channel::<PdfWorkerResponse>();

        let thread = thread::spawn(move || {
            run_pdf_worker(req_rx, resp_tx);
        });

        Self {
            tx: req_tx,
            rx: resp_rx,
            thread: Some(thread),
        }
    }

    pub fn send(&self, req: PdfWorkerRequest) {
        let _ = self.tx.send(req);
    }
}

impl Drop for PdfWorkerHandle {
    fn drop(&mut self) {
        let _ = self.tx.send(PdfWorkerRequest::Shutdown);
        if let Some(h) = self.thread.take() {
            let _ = h.join();
        }
    }
}

/// Resolves `pdfium.dll` by absolute path from the executable install directory
/// (or development `scripts/windows/bin/pdfium.dll` fallback).
pub fn resolve_pdfium_library_path() -> Option<PathBuf> {
    let lib_name = if cfg!(windows) {
        "pdfium.dll"
    } else {
        "libpdfium.so"
    };
    if let Ok(exe) = std::env::current_exe()
        && let Some(dir) = exe.parent()
    {
        let candidate = dir.join(lib_name);
        if candidate.is_file() {
            return Some(candidate);
        }
    }
    if let Ok(cwd) = std::env::current_dir() {
        let rels: &[&str] = if cfg!(windows) {
            &[
                "packaging/windows/runtime/pdfium.dll",
                "src-gpui/target/release/pdfium.dll",
                "src-gpui/target/debug/pdfium.dll",
            ]
        } else {
            &[
                "packaging/linux/runtime/libpdfium.so",
                "src-gpui/target/release/libpdfium.so",
                "src-gpui/target/debug/libpdfium.so",
            ]
        };
        for rel in rels {
            let candidate = cwd.join(rel);
            if candidate.is_file() {
                return Some(candidate);
            }
        }
    }
    #[cfg(target_os = "linux")]
    {
        for sys in ["/usr/lib64/libpdfium.so", "/usr/lib/libpdfium.so"] {
            let p = PathBuf::from(sys);
            if p.is_file() {
                return Some(p);
            }
        }
    }
    None
}

fn run_pdf_worker(
    req_rx: mpsc::Receiver<PdfWorkerRequest>,
    resp_tx: mpsc::Sender<PdfWorkerResponse>,
) {
    let bindings = match resolve_pdfium_library_path()
        .ok_or_else(|| "pdfium.dll not found in install directory".to_string())
        .and_then(|dll| {
            Pdfium::bind_to_library(dll.to_string_lossy().as_ref())
                .map_err(|err| format!("failed to load pdfium.dll: {err:?}"))
        }) {
        Ok(b) => b,
        Err(msg) => {
            while let Ok(req) = req_rx.recv() {
                match req {
                    PdfWorkerRequest::OpenBytes { generation, .. }
                    | PdfWorkerRequest::SearchText { generation, .. } => {
                        let _ = resp_tx.send(PdfWorkerResponse::Error {
                            generation,
                            message: msg.clone(),
                        });
                    }
                    PdfWorkerRequest::RenderPage { key, .. } => {
                        let _ = resp_tx.send(PdfWorkerResponse::Error {
                            generation: key.generation,
                            message: msg.clone(),
                        });
                    }
                    PdfWorkerRequest::Close => {}
                    PdfWorkerRequest::Shutdown => break,
                }
            }
            return;
        }
    };

    let pdfium = Pdfium::new(bindings);
    let mut active_doc: Option<(u64, PdfDocument<'_>)> = None;

    while let Ok(req) = req_rx.recv() {
        match req {
            PdfWorkerRequest::Shutdown => break,
            PdfWorkerRequest::Close => {
                active_doc = None;
            }
            PdfWorkerRequest::OpenBytes {
                generation,
                bytes,
                password,
            } => {
                active_doc = None;
                match pdfium.load_pdf_from_byte_vec(bytes, password.as_deref()) {
                    Ok(doc) => {
                        let page_count = doc.pages().len() as usize;
                        let outline: Vec<PdfOutlineItem> = doc
                            .bookmarks()
                            .iter()
                            .take(200)
                            .map(|bm| PdfOutlineItem {
                                title: bm.title().unwrap_or_default(),
                                page_index: bm
                                    .destination()
                                    .and_then(|d| d.page_index().ok())
                                    .map(|p| p as usize),
                            })
                            .collect();
                        active_doc = Some((generation, doc));
                        let _ = resp_tx.send(PdfWorkerResponse::Opened {
                            generation,
                            page_count,
                            outline,
                        });
                    }
                    Err(err) => {
                        let _ = resp_tx.send(PdfWorkerResponse::Error {
                            generation,
                            message: format!("Could not open PDF document: {err:?}"),
                        });
                    }
                }
            }
            PdfWorkerRequest::RenderPage {
                key,
                target_width_px,
            } => {
                let Some((doc_gen, ref doc)) = active_doc else {
                    continue;
                };
                if doc_gen != key.generation {
                    continue;
                }
                let Ok(page) = doc.pages().get(key.page_index as PdfPageIndex) else {
                    continue;
                };
                let rot = match key.rotation {
                    PdfRotation::Deg0 => PdfPageRenderRotation::None,
                    PdfRotation::Deg90 => PdfPageRenderRotation::Degrees90,
                    PdfRotation::Deg180 => PdfPageRenderRotation::Degrees180,
                    PdfRotation::Deg270 => PdfPageRenderRotation::Degrees270,
                };
                const MAX_WIDTH: i32 = 4096;
                const MAX_HEIGHT: i32 =
                    (MAX_PDF_BITMAP_CACHE_BYTES / (MAX_WIDTH as usize * 4)) as i32;
                let cfg = PdfRenderConfig::new()
                    .set_target_width(target_width_px.clamp(120, MAX_WIDTH))
                    .set_maximum_width(MAX_WIDTH)
                    .set_maximum_height(MAX_HEIGHT)
                    .rotate(rot, true);
                match page.render_with_config(&cfg) {
                    Ok(bitmap) => {
                        let width = bitmap.width() as u32;
                        let height = bitmap.height() as u32;
                        let response =
                            match PdfPageBitmap::from_rgba(width, height, bitmap.as_rgba_bytes()) {
                                Some(bitmap) => PdfWorkerResponse::Rendered { key, bitmap },
                                None => PdfWorkerResponse::Error {
                                    generation: key.generation,
                                    message:
                                        "PDF page bitmap is invalid or exceeds the render budget."
                                            .into(),
                                },
                            };
                        let _ = resp_tx.send(response);
                    }
                    Err(err) => {
                        let _ = resp_tx.send(PdfWorkerResponse::Error {
                            generation: key.generation,
                            message: format!("PDF page render error: {err:?}"),
                        });
                    }
                }
            }
            PdfWorkerRequest::SearchText { generation, query } => {
                let Some((doc_gen, ref doc)) = active_doc else {
                    continue;
                };
                if doc_gen != generation || query.trim().is_empty() {
                    let _ = resp_tx.send(PdfWorkerResponse::SearchResults {
                        generation,
                        pages: Vec::new(),
                    });
                    continue;
                }
                let needle = query.to_ascii_lowercase();
                let mut hits = Vec::new();
                for (idx, page) in doc.pages().iter().enumerate() {
                    if let Ok(text) = page.text()
                        && text.all().to_ascii_lowercase().contains(&needle)
                    {
                        hits.push(idx);
                    }
                }
                let _ = resp_tx.send(PdfWorkerResponse::SearchResults {
                    generation,
                    pages: hits,
                });
            }
        }
    }
}
