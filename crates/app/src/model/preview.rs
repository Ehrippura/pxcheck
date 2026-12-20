//! 預覽大圖：在背景載入一張圖的較大版本。一次只保留一張。

use std::path::{Path, PathBuf};
use std::sync::Arc;

use gpui_kit::{Context, RenderImage, Task};
use pxcheck_core::load_thumbnail;

use super::thumbnails::to_render_image;

/// 預覽圖長邊的像素數上限。
///
/// 4K（3840×2160、3840×2400）的圖不必縮小就能顯示：把它縮到 3072px 要約 110 ms，是解碼的 5 倍，
/// 改成 4096 後開啟預覽從約 140 ms 變成約 30 ms。記憶體最多約 64 MB（正方形的圖），一次只保留一張。
const PREVIEW_SIZE: u32 = 4096;

#[derive(Clone)]
pub enum PreviewImage {
    Loading,
    Ready(Arc<RenderImage>),
    /// 無法讀取或解碼。
    Failed,
}

#[derive(Default)]
pub struct Preview {
    shown: Option<(PathBuf, PreviewImage)>,
    _task: Option<Task<()>>,
}

impl Preview {
    pub fn is_open(&self) -> bool {
        self.shown.is_some()
    }

    pub fn path(&self) -> Option<&Path> {
        self.shown.as_ref().map(|(path, _)| path.as_path())
    }

    pub fn image(&self) -> Option<&PreviewImage> {
        self.shown.as_ref().map(|(_, image)| image)
    }

    /// 顯示 `path`，換掉原本的圖。
    pub fn show(&mut self, path: PathBuf, cx: &mut Context<Self>) {
        if self.path() == Some(path.as_path()) {
            return;
        }
        self.release(cx);

        let job = cx.background_executor().spawn({
            let path = path.clone();
            async move { load_thumbnail(&path, PREVIEW_SIZE).map(to_render_image) }
        });
        let loading = path.clone();
        self._task = Some(cx.spawn(async move |this, cx| {
            let result = job.await;
            this.update(cx, |this, cx| {
                if let Some((shown, image)) = &mut this.shown
                    && *shown == loading
                {
                    *image = match result {
                        Ok(rendered) => PreviewImage::Ready(Arc::new(rendered)),
                        Err(_) => PreviewImage::Failed,
                    };
                    cx.notify();
                }
            })
            .ok();
        }));
        self.shown = Some((path, PreviewImage::Loading));
        cx.notify();
    }

    pub fn close(&mut self, cx: &mut Context<Self>) {
        if self.is_open() {
            self.release(cx);
            self._task = None;
            cx.notify();
        }
    }

    /// 釋放 GPU 上的影像。
    fn release(&mut self, cx: &mut Context<Self>) {
        if let Some((_, PreviewImage::Ready(image))) = self.shown.take() {
            cx.drop_image(image, None);
        }
    }
}
