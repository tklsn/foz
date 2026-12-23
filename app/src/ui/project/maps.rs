use gpui_kit::component::{Disableable as _, checkbox::Checkbox, v_flex};
use gpui_kit::prelude::*;
use gpui_kit::{Context, SharedString};

use super::ProjectView;
use crate::ui::widgets::section;

impl ProjectView {
    pub(super) fn maps(&self, busy: bool, cx: &mut Context<Self>) -> impl IntoElement {
        let maps = self.selection.maps.iter().flatten().enumerate().map(|(ix, map)| {
            let id = map.id.clone();
            Checkbox::new(("map", ix))
                .label(SharedString::from(&map.title))
                .checked(self.selection.chosen.contains(&map.id))
                .disabled(busy)
                .on_change(cx.listener(move |this, checked: &bool, _, cx| {
                    if *checked {
                        this.selection.chosen.insert(id.clone());
                    } else {
                        this.selection.chosen.remove(&id);
                    }
                    cx.notify();
                }))
        });
        section("Mapas incluídos").child(v_flex().gap_2().children(maps))
    }
}
