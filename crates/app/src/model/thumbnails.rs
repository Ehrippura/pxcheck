//! 縮圖快取：在背景載入目前要顯示的縮圖，並限制保留的數量。

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::Arc;

use gpui_kit::{Context, RenderImage, Task};
use image::{Frame, RgbaImage};
use pxcheck_core::load_thumbnail;

/// 縮圖長邊的像素數。卡片約 240px 寬，留給高 DPI 螢幕放大的空間。
pub const THUMBNAIL_SIZE: u32 = 384;

/// 最多保留幾張已載入的縮圖（每張約 0.5 MB）。
const CAPACITY: usize = 160;

#[derive(Clone)]
pub enum Thumbnail {
    Loading,
    Ready(Arc<RenderImage>),
    /// 無法讀取或解碼。原因已在分析時列入無法處理的檔案，這裡不重複保存。
    Failed,
}

struct Entry {
    thumbnail: Thumbnail,
    /// 最後一次被要求顯示的序號，數量超過上限時先移除最久沒用到的。
    last_used: u64,
    _task: Option<Task<()>>,
}

#[derive(Default)]
pub struct Thumbnails {
    entries: HashMap<PathBuf, Entry>,
    clock: u64,
}

impl Thumbnails {
    pub fn get(&self, path: &Path) -> Option<&Thumbnail> {
        self.entries.get(path).map(|entry| &entry.thumbnail)
    }

    /// 要顯示 `paths` 這些縮圖：載入還沒有的，並取消不在其中、尚未完成的載入。
    /// 依 `paths` 的順序開始載入，要先顯示的放前面。
    pub fn show(&mut self, paths: &[PathBuf], cx: &mut Context<Self>) {
        self.clock += 1;
        let wanted: HashSet<&PathBuf> = paths.iter().collect();
        self.entries.retain(|path, entry| {
            !matches!(entry.thumbnail, Thumbnail::Loading) || wanted.contains(path)
        });

        for path in paths {
            if let Some(entry) = self.entries.get_mut(path) {
                entry.last_used = self.clock;
                continue;
            }
            let task = self.load(path.clone(), cx);
            self.entries.insert(
                path.clone(),
                Entry {
                    thumbnail: Thumbnail::Loading,
                    last_used: self.clock,
                    _task: Some(task),
                },
            );
        }
    }

    /// 清除所有縮圖。重新分析時呼叫，因為檔案內容可能已經改變。
    pub fn clear(&mut self, cx: &mut Context<Self>) {
        for (_, entry) in self.entries.drain() {
            if let Thumbnail::Ready(image) = entry.thumbnail {
                cx.drop_image(image, None);
            }
        }
        cx.notify();
    }

    fn load(&self, path: PathBuf, cx: &mut Context<Self>) -> Task<()> {
        let job = cx.background_executor().spawn({
            let path = path.clone();
            async move { load_thumbnail(&path, THUMBNAIL_SIZE).map(to_render_image) }
        });
        cx.spawn(async move |this, cx| {
            let result = job.await;
            this.update(cx, |this, cx| {
                if let Some(entry) = this.entries.get_mut(&path) {
                    entry.thumbnail = match result {
                        Ok(image) => Thumbnail::Ready(Arc::new(image)),
                        Err(_) => Thumbnail::Failed,
                    };
                    entry._task = None;
                    this.evict(cx);
                    cx.notify();
                }
            })
            .ok();
        })
    }

    /// 已載入的縮圖超過上限時，移除最久沒用到的，並釋放 GPU 上的影像。
    fn evict(&mut self, cx: &mut Context<Self>) {
        let ready = self
            .entries
            .values()
            .filter(|entry| matches!(entry.thumbnail, Thumbnail::Ready(_)))
            .count();
        if ready <= CAPACITY {
            return;
        }
        let mut candidates: Vec<(u64, PathBuf)> = self
            .entries
            .iter()
            .filter(|(_, entry)| {
                matches!(entry.thumbnail, Thumbnail::Ready(_)) && entry.last_used < self.clock
            })
            .map(|(path, entry)| (entry.last_used, path.clone()))
            .collect();
        candidates.sort();
        for (_, path) in candidates.into_iter().take(ready - CAPACITY) {
            if let Some(Entry {
                thumbnail: Thumbnail::Ready(image),
                ..
            }) = self.entries.remove(&path)
            {
                cx.drop_image(image, None);
            }
        }
    }
}

/// 轉成 GPUI 的影像（BGRA 排列）。
pub(super) fn to_render_image(mut image: RgbaImage) -> RenderImage {
    for pixel in image.as_chunks_mut::<4>().0 {
        pixel.swap(0, 2);
    }
    RenderImage::new(vec![Frame::new(image)])
}
