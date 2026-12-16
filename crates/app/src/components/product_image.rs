use crate::runtime::background::GlobalRuntime;
use crate::runtime::tokio_bridge::TokioBridge;
use crate::state::theme::Palette;
use gpui_kit::assets::IconName;
use gpui_kit::component::Icon;
use gpui_kit::*;
use std::collections::{HashMap, HashSet};
use std::path::PathBuf;

/// Global in-memory map of remote URL -> locally cached image path so
/// product thumbnails download once through `ImageCache` (with system-proxy)
/// and render directly from local disk via GPUI `img(PathBuf)`.
#[derive(Default)]
pub struct ImageFetchRegistry {
    pub resolved: HashMap<String, PathBuf>,
    pub in_flight: HashSet<String>,
}

#[derive(Clone)]
pub struct GlobalImageRegistry(pub Entity<ImageFetchRegistry>);
impl Global for GlobalImageRegistry {}

/// Resolves the best available local image path for a product, kicking off a
/// background `ImageCache::fetch_and_cache` download if only a remote URL is available.
pub fn resolve_product_image(
    cached_path: Option<&str>,
    remote_url: Option<&str>,
    cx: &mut App,
) -> Option<PathBuf> {
    let rt = cx.global::<GlobalRuntime>().0.clone();

    if let Some(c) = cached_path.filter(|s| !s.trim().is_empty()) {
        let p = rt
            .image_cache
            .as_ref()
            .map(|cache| cache.resolve_path(c))
            .unwrap_or_else(|| PathBuf::from(c));
        if p.exists() {
            return Some(p);
        }
    }

    let normalized = remote_url.map(str::trim).and_then(|s| {
        if s.starts_with("http://") || s.starts_with("https://") {
            Some(s.to_string())
        } else if s.starts_with("//") {
            Some(format!("https:{s}"))
        } else {
            None
        }
    })?;
    let url = normalized.as_str();

    let reg = cx.global::<GlobalImageRegistry>().0.clone();
    if let Some(existing) = reg.read(cx).resolved.get(url) {
        if existing.exists() {
            return Some(existing.clone());
        }
    }

    if !reg.read(cx).in_flight.contains(url) {
        let url_owned = url.to_string();
        reg.update(cx, |r, _| {
            r.in_flight.insert(url_owned.clone());
        });

        let tokio = cx.global::<TokioBridge>().clone();
        let cache_opt = rt.image_cache.clone();
        let url_fetch = url_owned.clone();
        let rx = tokio.spawn_for_ui(async move {
            let cache = cache_opt?;
            let filename = cache.fetch_and_cache(&url_fetch).await?;
            Some(cache.resolve_path(&filename))
        });

        let reg_done = reg.clone();
        cx.spawn(async move |cx| {
            let path_opt = rx.await.ok().flatten();
            reg_done.update(cx, |r, cx| {
                r.in_flight.remove(&url_owned);
                if let Some(p) = path_opt {
                    r.resolved.insert(url_owned, p);
                    cx.notify();
                }
            });
        })
        .detach();
    }

    None
}

pub fn render_product_thumb(
    path: Option<PathBuf>,
    width: Pixels,
    height: Pixels,
    fit: ObjectFit,
    pal: &Palette,
) -> Div {
    let mut box_el = div()
        .w(width)
        .h(height)
        .rounded_xl()
        .overflow_hidden()
        .bg(pal.media_bg)
        .border_1()
        .border_color(pal.border_subtle)
        .flex()
        .items_center()
        .justify_center()
        .flex_shrink_0();

    if let Some(p) = path {
        box_el = box_el.child(img(p).size_full().object_fit(fit));
    } else {
        box_el = box_el.child(
            Icon::new(IconName::ImageOff)
                .size(px(22.))
                .text_color(pal.text_muted),
        );
    }
    box_el
}
