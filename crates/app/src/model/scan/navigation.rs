//! 選取：看的是哪一組（或無法處理的檔案）、組內目前的圖片，以及預覽。
//!
//! 目前的圖片是鍵盤操作與預覽的對象，換組時回到第一張（建議保留的那張）。
//! 選取改變時載入需要的縮圖；預覽開啟時跟著目前的圖片換圖。

use std::path::{Path, PathBuf};

use gpui_kit::{Context, Entity};
use pxcheck_core::Group;

use super::{Scan, Selection};
use crate::model::preview::Preview;

impl Scan {
    pub fn selection(&self) -> Option<Selection> {
        self.selection
    }

    pub fn selected_group(&self) -> Option<&Group> {
        match self.selection? {
            Selection::Group(index) => self.results()?.group(index),
            Selection::Failures => None,
        }
    }

    /// 目前的圖片在選取的群組中的位置。
    pub fn current_member(&self) -> usize {
        self.member
    }

    /// 目前的圖片的路徑。
    pub fn current_path(&self) -> Option<&Path> {
        let member = self.selected_group()?.members.get(self.member)?;
        Some(&self.results()?.image(member.index).file.path)
    }

    pub fn preview(&self) -> &Entity<Preview> {
        &self.preview
    }

    pub fn select(&mut self, selection: Selection, cx: &mut Context<Self>) {
        if self.selection != Some(selection) {
            self.selection = Some(selection);
            self.member = 0;
            self.selection_changed(cx);
            cx.notify();
        }
    }

    /// 選前一組（`offset` 為 -1）或後一組（1）。看的是無法處理的檔案時選第一組。
    pub fn select_adjacent_group(&mut self, offset: isize, cx: &mut Context<Self>) {
        let count = match self.results() {
            Some(results) if !results.groups().is_empty() => results.groups().len(),
            _ => return,
        };
        let index = match self.selection {
            Some(Selection::Group(index)) => index.saturating_add_signed(offset).min(count - 1),
            _ => 0,
        };
        self.select(Selection::Group(index), cx);
    }

    /// 把組內的第 `member` 張設為目前的圖片。
    pub fn set_current_member(&mut self, member: usize, cx: &mut Context<Self>) {
        let Some(count) = self.selected_group().map(|group| group.members.len()) else {
            return;
        };
        let member = member.min(count.saturating_sub(1));
        if member != self.member {
            self.member = member;
            self.sync_preview(cx);
            cx.notify();
        }
    }

    /// 移到組內的前一張（`offset` 為 -1）或後一張（1）。
    pub fn move_current_member(&mut self, offset: isize, cx: &mut Context<Self>) {
        self.set_current_member(self.member.saturating_add_signed(offset), cx);
    }

    /// 預覽目前的圖片。
    pub fn open_preview(&mut self, cx: &mut Context<Self>) {
        if let Some(path) = self.current_path().map(Path::to_path_buf) {
            self.preview
                .update(cx, |preview, cx| preview.show(path, cx));
            cx.notify();
        }
    }

    /// 關閉預覽。回傳原本是否開著。
    pub fn close_preview(&mut self, cx: &mut Context<Self>) -> bool {
        let open = self.preview.read(cx).is_open();
        if open {
            self.preview.update(cx, |preview, cx| preview.close(cx));
            cx.notify();
        }
        open
    }

    pub fn toggle_preview(&mut self, cx: &mut Context<Self>) {
        if !self.close_preview(cx) {
            self.open_preview(cx);
        }
    }

    /// 選取或群組改變後：載入縮圖，預覽換成目前的圖片。
    pub(super) fn selection_changed(&mut self, cx: &mut Context<Self>) {
        self.load_thumbnails(cx);
        self.sync_preview(cx);
    }

    /// 選取包含 `image` 的群組；沒有時選第一組。看的是無法處理的檔案時不變。
    pub(super) fn select_first_group(&mut self, image: Option<usize>, cx: &mut Context<Self>) {
        if self.selection == Some(Selection::Failures) && self.results().is_some() {
            return;
        }
        self.selection = self.results().and_then(|results| {
            let index = image
                .and_then(|image| results.group_containing(image))
                .unwrap_or(0);
            (index < results.groups().len()).then_some(Selection::Group(index))
        });
        self.member = 0;
        self.selection_changed(cx);
    }

    /// 預覽開著時換成目前的圖片；沒有目前的圖片時關閉。
    fn sync_preview(&mut self, cx: &mut Context<Self>) {
        if !self.preview.read(cx).is_open() {
            return;
        }
        let path: Option<PathBuf> = self.current_path().map(Path::to_path_buf);
        self.preview.update(cx, |preview, cx| match path {
            Some(path) => preview.show(path, cx),
            None => preview.close(cx),
        });
    }

    /// 載入目前群組的縮圖，並預先載入下一組。
    fn load_thumbnails(&mut self, cx: &mut Context<Self>) {
        let mut paths = Vec::new();
        if let (Some(results), Some(Selection::Group(index))) = (self.results(), self.selection) {
            for group in [results.group(index), results.group(index + 1)]
                .into_iter()
                .flatten()
            {
                paths.extend(results.member_paths(group));
            }
        }
        self.thumbnails
            .update(cx, |thumbnails, cx| thumbnails.show(&paths, cx));
    }
}
