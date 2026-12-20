//! 切換淺色／深色。

use gpui_kit::{App, Entity, Window};

use crate::model::{Appearance, Scan};
use crate::theme;

/// 記下設定並立即套用。
pub fn set_appearance(
    scan: &Entity<Scan>,
    appearance: Appearance,
    window: &mut Window,
    cx: &mut App,
) {
    scan.update(cx, |scan, cx| scan.set_appearance(appearance, cx));
    theme::apply(appearance, window, cx);
}
