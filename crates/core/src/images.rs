use crate::error::CoreResult;
use reqwest::Client;
use sha2::{Digest, Sha256};
use std::fs;
use std::path::{Path, PathBuf};
use std::time::Duration;

#[derive(Clone)]
pub struct ImageCache {
    cache_dir: PathBuf,
    http: Client,
}

impl ImageCache {
    pub fn new(cache_dir: impl AsRef<Path>) -> CoreResult<Self> {
        let dir = cache_dir.as_ref().to_path_buf();
        fs::create_dir_all(&dir)?;
        let http = Client::builder()
            .timeout(Duration::from_secs(15))
            .user_agent("OzonSelectionToolbox/1.0")
            .build()
            .unwrap_or_else(|_| Client::new());
        Ok(Self {
            cache_dir: dir,
            http,
        })
    }

    pub fn cache_dir(&self) -> &Path {
        &self.cache_dir
    }

    /// Downloads an image URL, computes its SHA-256 content hash, saves to local cache,
    /// and returns the cached filename (content-addressed, deduplicated).
    pub async fn fetch_and_cache(&self, url: &str) -> Option<String> {
        if !url.starts_with("http://") && !url.starts_with("https://") {
            return None;
        }

        let resp = self.http.get(url).send().await.ok()?;
        if !resp.status().is_success() {
            return None;
        }
        let content_type = resp
            .headers()
            .get(reqwest::header::CONTENT_TYPE)
            .and_then(|v| v.to_str().ok())
            .unwrap_or("")
            .to_lowercase();

        let bytes = resp.bytes().await.ok()?;
        if bytes.len() < 128 || bytes.len() > 15 * 1024 * 1024 {
            return None;
        }

        let ext = guess_extension(&content_type, url, &bytes);
        let hash = hex::encode(Sha256::digest(&bytes));
        let filename = format!("{hash}.{ext}");
        let dest = self.cache_dir.join(&filename);
        if !dest.exists() {
            let tmp = self.cache_dir.join(format!("{hash}.{ext}.tmp"));
            if fs::write(&tmp, &bytes).is_ok() {
                let _ = fs::rename(&tmp, &dest);
            }
        }
        Some(filename)
    }

    /// Downloads up to `max_images` URLs for a product and returns cached absolute file paths.
    pub async fn cache_product_images(&self, urls: &[String], max_images: usize) -> Vec<String> {
        let mut results = Vec::new();
        for url in urls.iter().take(max_images) {
            if let Some(filename) = self.fetch_and_cache(url).await {
                let full_path = self.cache_dir.join(&filename);
                results.push(full_path.to_string_lossy().to_string());
            }
        }
        results
    }

    pub fn resolve_path(&self, filename_or_path: &str) -> PathBuf {
        let p = PathBuf::from(filename_or_path);
        if p.is_absolute() {
            p
        } else {
            self.cache_dir.join(p)
        }
    }
}

fn guess_extension(content_type: &str, url: &str, bytes: &[u8]) -> &'static str {
    if bytes.starts_with(&[0x89, 0x50, 0x4E, 0x47]) || content_type.contains("png") {
        return "png";
    }
    if bytes.starts_with(b"RIFF") && bytes.len() > 12 && &bytes[8..12] == b"WEBP"
        || content_type.contains("webp")
    {
        return "webp";
    }
    if bytes.starts_with(&[0xFF, 0xD8, 0xFF]) || content_type.contains("jpeg") || content_type.contains("jpg") {
        return "jpg";
    }
    if url.to_lowercase().ends_with(".png") {
        return "png";
    }
    if url.to_lowercase().ends_with(".webp") {
        return "webp";
    }
    "jpg"
}
