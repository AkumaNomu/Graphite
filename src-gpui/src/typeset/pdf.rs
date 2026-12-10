use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::Arc;

use gpui::RenderImage;

pub const MAX_PDF_BITMAP_CACHE_BYTES: usize = 128 * 1024 * 1024;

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
    pub cache: HashMap<PdfCacheKey, PdfPageBitmap>,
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
            cache: HashMap::new(),
            cache_bytes: 0,
            generation,
            error: None,
        }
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
