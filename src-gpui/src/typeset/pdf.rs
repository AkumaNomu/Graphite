use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::sync::Arc;

use gpui::RenderImage;

pub const MAX_PDF_BITMAP_CACHE_BYTES: usize = 128 * 1024 * 1024;
pub const PDF_BASE_RASTER_WIDTH: f32 = 840.0;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum PdfRotation {
    Deg0,
    Deg90,
    Deg180,
    Deg270,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct PdfCacheKey {
    pub generation: u64,
    pub page_index: usize,
    pub zoom_milli: u32,
    pub rotation: PdfRotation,
}

#[derive(Debug, Clone)]
pub struct PdfPageBitmap {
    pub width: u32,
    pub height: u32,
    pub image: Arc<RenderImage>,
    byte_len: usize,
}

impl PdfPageBitmap {
    pub fn from_rgba(width: u32, height: u32, mut rgba: Vec<u8>) -> Option<Self> {
        let byte_len = (width as usize)
            .checked_mul(height as usize)?
            .checked_mul(4)?;
        if byte_len == 0 || byte_len != rgba.len() || byte_len > MAX_PDF_BITMAP_CACHE_BYTES {
            return None;
        }
        for pixel in rgba.chunks_exact_mut(4) {
            pixel.swap(0, 2);
        }
        let pixels = image::RgbaImage::from_raw(width, height, rgba)?;
        Some(Self {
            width,
            height,
            image: Arc::new(RenderImage::new(vec![image::Frame::new(pixels)])),
            byte_len,
        })
    }
}

#[derive(Debug, Clone)]
pub struct PdfOutlineItem {
    pub title: String,
    pub page_index: Option<usize>,
}

#[derive(Debug, Clone)]
pub struct PdfViewerState {
    pub path: PathBuf,
    pub fingerprint: String,
    pub page_count: usize,
    pub current_page: usize,
    pub zoom: f32,
    pub rotation: PdfRotation,
    pub outline: Vec<PdfOutlineItem>,
    pub search_query: String,
    pub search_hits: Vec<usize>,
    pub search_pending: bool,
    pub cache: HashMap<PdfCacheKey, PdfPageBitmap>,
    pending_pages: HashSet<PdfCacheKey>,
    pub cache_bytes: usize,
    pub generation: u64,
    pub error: Option<String>,
}

impl PdfViewerState {
    pub fn new(path: PathBuf, fingerprint: String, generation: u64) -> Self {
        Self {
            path,
            fingerprint,
            page_count: 0,
            current_page: 0,
            zoom: 1.0,
            rotation: PdfRotation::Deg0,
            outline: Vec::new(),
            search_query: String::new(),
            search_hits: Vec::new(),
            search_pending: false,
            cache: HashMap::new(),
            pending_pages: HashSet::new(),
            cache_bytes: 0,
            generation,
            error: None,
        }
    }

    pub fn queue_page(&mut self, key: PdfCacheKey) -> bool {
        !self.cache.contains_key(&key) && self.pending_pages.insert(key)
    }

    pub fn page_key(&self, page_index: usize) -> PdfCacheKey {
        PdfCacheKey {
            generation: self.generation,
            page_index,
            zoom_milli: (self.zoom * 1000.0) as u32,
            rotation: self.rotation,
        }
    }

    pub fn finish_page_request(&mut self, key: PdfCacheKey) {
        self.pending_pages.remove(&key);
    }

    pub fn accept_search_results(&mut self, query: &str, pages: Vec<usize>) -> bool {
        if !self.search_pending || self.search_query != query {
            return false;
        }
        self.search_pending = false;
        self.search_hits = pages;
        true
    }

    pub fn insert_cached_page(&mut self, key: PdfCacheKey, bitmap: PdfPageBitmap) {
        let byte_len = bitmap.byte_len;
        while self.cache_bytes + byte_len > MAX_PDF_BITMAP_CACHE_BYTES && !self.cache.is_empty() {
            let evict_key = self
                .cache
                .keys()
                .max_by_key(|k| k.page_index.abs_diff(self.current_page))
                .copied();
            if let Some(k) = evict_key
                && let Some(removed) = self.cache.remove(&k)
            {
                self.cache_bytes = self.cache_bytes.saturating_sub(removed.byte_len);
            } else {
                break;
            }
        }
        if let Some(prev) = self.cache.insert(key, bitmap) {
            self.cache_bytes = self.cache_bytes.saturating_sub(prev.byte_len);
        }
        self.cache_bytes += byte_len;
    }

    pub fn rotate_cw(&mut self) {
        self.rotation = match self.rotation {
            PdfRotation::Deg0 => PdfRotation::Deg90,
            PdfRotation::Deg90 => PdfRotation::Deg180,
            PdfRotation::Deg180 => PdfRotation::Deg270,
            PdfRotation::Deg270 => PdfRotation::Deg0,
        };
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn search_replies_cannot_replace_newer_results_or_restore_cleared_hits() {
        let mut viewer = PdfViewerState::new(PathBuf::from("example.pdf"), "fp".into(), 1);
        viewer.search_query = "new".into();
        viewer.search_pending = true;
        assert!(!viewer.accept_search_results("old", vec![0]));
        assert!(viewer.search_pending);
        assert!(viewer.accept_search_results("new", vec![18, 80]));
        assert_eq!(viewer.search_hits, [18, 80]);
        viewer.search_query.clear();
        viewer.search_hits.clear();
        assert!(!viewer.accept_search_results("new", vec![18, 80]));
        assert!(viewer.search_hits.is_empty());
    }

    #[test]
    fn requests_uncached_pages_once_until_the_renderer_replies() {
        let mut viewer = PdfViewerState::new(PathBuf::from("example.pdf"), "fp".into(), 1);
        let original = viewer.page_key(0);
        assert!(viewer.queue_page(original));
        assert!(!viewer.queue_page(original));

        viewer.zoom = 1.3;
        let zoomed = viewer.page_key(0);
        assert!(viewer.queue_page(zoomed));
        assert!(!viewer.queue_page(zoomed));

        viewer.finish_page_request(original);
        assert!(viewer.queue_page(original));
        assert!(!viewer.queue_page(zoomed));

        viewer.finish_page_request(zoomed);
        viewer.insert_cached_page(zoomed, PdfPageBitmap::from_rgba(1, 1, vec![0; 4]).unwrap());
        assert!(!viewer.queue_page(zoomed));
    }
}
