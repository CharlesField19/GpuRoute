//! One native worker, bounded request/result channels and generation-keyed bounded LRU.
//! CPU results only cross the thread boundary; TextureHandle lives/drops on UI thread.
use eframe::egui;
use gpuroute::scanner::CancelToken;
use std::{
    collections::{HashMap, HashSet},
    sync::mpsc,
    thread,
};
const QUEUE: usize = 32;
const CACHE: usize = 96;
struct Request {
    generation: u64,
    path: String,
}
struct ResultIcon {
    generation: u64,
    path: String,
    rgba: Option<gpuroute::windows::icons::IconRgba>,
}
pub struct Icons {
    tx: Option<mpsc::SyncSender<Request>>,
    rx: mpsc::Receiver<ResultIcon>,
    handle: Option<thread::JoinHandle<()>>,
    cancel: CancelToken,
    generation: u64,
    pending: HashSet<String>,
    // Failed results are cached as None, not retried on every frame.
    cache: HashMap<String, (Option<egui::TextureHandle>, u64)>,
    tick: u64,
}
impl Icons {
    #[cfg(test)]
    pub fn inert() -> Self {
        let (_tx, rx) = mpsc::sync_channel(1);
        Self {
            tx: None,
            rx,
            handle: None,
            cancel: CancelToken::default(),
            generation: 0,
            pending: HashSet::new(),
            cache: HashMap::new(),
            tick: 0,
        }
    }
    pub fn new(ctx: egui::Context) -> std::io::Result<Self> {
        let (tx, requests) = mpsc::sync_channel::<Request>(QUEUE);
        let (results, rx) = mpsc::sync_channel(QUEUE);
        let cancel = CancelToken::default();
        let token = cancel.clone();
        let handle = thread::Builder::new()
            .name("gpuroute-icons".into())
            .spawn(move || {
                while let Ok(request) = requests.recv() {
                    if token.check().is_err() {
                        break;
                    }
                    let rgba = gpuroute::windows::icons::extract_icon(&request.path, 24);
                    // Bounded blocking send is safe: shutdown drains rx until the worker exits.
                    if results
                        .send(ResultIcon {
                            generation: request.generation,
                            path: request.path,
                            rgba,
                        })
                        .is_err()
                    {
                        break;
                    }
                    ctx.request_repaint();
                }
                ctx.request_repaint();
            })?;
        Ok(Self {
            tx: Some(tx),
            rx,
            handle: Some(handle),
            cancel,
            generation: 0,
            pending: HashSet::new(),
            cache: HashMap::new(),
            tick: 0,
        })
    }
    pub fn refresh(&mut self) {
        self.generation += 1;
        self.cache.clear();
        self.pending.clear();
    }
    pub fn drain(&mut self, ctx: &egui::Context) {
        while let Ok(result) = self.rx.try_recv() {
            self.accept(ctx, result);
        }
    }
    fn accept(&mut self, ctx: &egui::Context, result: ResultIcon) {
        if result.generation != self.generation {
            return;
        }
        self.pending.remove(&result.path);
        let texture = result.rgba.map(|rgba| {
            ctx.load_texture(
                format!("icon:{}:{}", self.generation, result.path),
                egui::ColorImage::from_rgba_unmultiplied(
                    [rgba.width as usize, rgba.height as usize],
                    &rgba.pixels,
                ),
                egui::TextureOptions::LINEAR,
            )
        });
        if self.cache.len() >= CACHE {
            if let Some(old) = self
                .cache
                .iter()
                .min_by_key(|(_, (_, tick))| *tick)
                .map(|(key, _)| key.clone())
            {
                self.cache.remove(&old);
            }
        }
        self.tick += 1;
        self.cache.insert(result.path, (texture, self.tick));
    }
    pub fn get(&mut self, path: &str) -> Option<egui::TextureId> {
        self.tick += 1;
        if let Some((texture, tick)) = self.cache.get_mut(path) {
            *tick = self.tick;
            return texture.as_ref().map(|t| t.id());
        }
        if self.pending.len() < QUEUE + 1
            && !self.pending.contains(path)
            && self.tx.as_ref().is_some_and(|tx| {
                tx.try_send(Request {
                    generation: self.generation,
                    path: path.into(),
                })
                .is_ok()
            })
        {
            self.pending.insert(path.into());
        }
        None
    }
    pub fn shutdown(&mut self) {
        self.cancel.cancel();
        self.tx.take();
    }
    pub fn join_if_finished(&mut self) -> bool {
        // Drain even on close so a full result channel cannot prevent joining.
        for _ in self.rx.try_iter() {}
        if self.handle.as_ref().is_some_and(|h| !h.is_finished()) {
            return false;
        }
        if let Some(h) = self.handle.take() {
            let _ = h.join();
        }
        true
    }
}
impl Drop for Icons {
    fn drop(&mut self) {
        self.shutdown();
        debug_assert!(
            self.handle.is_none(),
            "icon worker must join before UI destruction"
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn bounded_requests_failed_cache_generation_and_join() {
        let ctx = egui::Context::default();
        let mut icons = Icons::new(ctx.clone()).unwrap();
        for i in 0..5000 {
            icons.get(&format!("nonexistent-preview-{i}"));
        }
        assert!(icons.pending.len() <= QUEUE + 1);
        // Inject ordinary result data directly to exercise eviction and negative caching without native I/O.
        icons.cache.insert("failure".into(), (None, 0));
        let before = icons.pending.len();
        assert!(icons.get("failure").is_none());
        assert_eq!(icons.pending.len(), before);
        let generation = icons.generation;
        icons.refresh();
        assert!(icons.generation > generation);
        assert!(icons.cache.is_empty());
        icons.shutdown();
        while !icons.join_if_finished() {
            icons.drain(&ctx);
            thread::yield_now();
        }
    }
    #[test]
    fn lru_negative_entries_and_late_results_are_bounded_and_invalidated() {
        let ctx = egui::Context::default();
        let mut icons = Icons::new(ctx.clone()).unwrap();
        for i in 0..CACHE + 10 {
            icons.accept(
                &ctx,
                ResultIcon {
                    generation: 0,
                    path: format!("fixture-{i}"),
                    rgba: None,
                },
            );
        }
        assert_eq!(icons.cache.len(), CACHE);
        assert!(!icons.cache.contains_key("fixture-0"));
        icons.refresh();
        icons.pending.insert("same-path".into());
        icons.accept(
            &ctx,
            ResultIcon {
                generation: 0,
                path: "same-path".into(),
                rgba: None,
            },
        );
        assert!(icons.pending.contains("same-path"));
        assert!(icons.cache.is_empty());
        icons.accept(
            &ctx,
            ResultIcon {
                generation: 1,
                path: "same-path".into(),
                rgba: None,
            },
        );
        assert!(!icons.pending.contains("same-path"));
        assert!(icons.cache.contains_key("same-path"));
        for _ in 0..100 {
            icons.get("same-path");
        }
        assert!(icons.pending.is_empty());
        icons.shutdown();
        while !icons.join_if_finished() {
            std::thread::yield_now();
        }
    }
    #[test]
    fn texture_eviction_releases_resources_not_just_keys() {
        let ctx = egui::Context::default();
        let mut icons = Icons::new(ctx.clone()).unwrap();
        let baseline = ctx.tex_manager().read().num_allocated();
        for i in 0..CACHE + 10 {
            icons.accept(
                &ctx,
                ResultIcon {
                    generation: 0,
                    path: format!("pixel-{i}"),
                    rgba: Some(gpuroute::windows::icons::IconRgba {
                        width: 1,
                        height: 1,
                        pixels: vec![255, 0, 0, 255],
                    }),
                },
            );
        }
        assert_eq!(ctx.tex_manager().read().num_allocated(), baseline + CACHE);
        icons.refresh();
        assert_eq!(ctx.tex_manager().read().num_allocated(), baseline);
        assert!(ctx.tex_manager().write().take_delta().free.len() >= CACHE + 10);
        icons.shutdown();
        while !icons.join_if_finished() {
            std::thread::yield_now();
        }
    }
}
