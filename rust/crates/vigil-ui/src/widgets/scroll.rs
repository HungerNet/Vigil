//! Scrolling areas.

use super::{Id, Ui, mix_id};
use crate::anim::motion;
use crate::cpp::{clampf, maxf};
use crate::gfx::{Color, Rect};

/// Begins a clipped, vertically scrolling region. Returns the y-offset to add to content.
pub fn begin_scroll(ui: &mut Ui, id: Id, view: Rect) -> f32 {
    ui.push_scroll_region(id);
    let wheel = ui.input.wheel;
    let hovered = ui.hover(&view);
    let popup = ui.popup;
    let dt = ui.dt;
    let st = ui.scroll_state(id);
    st.view = view.h;
    let mut consumed = false;
    if hovered && wheel != 0.0 && popup == 0 {
        st.target -= wheel * 80.0;
        consumed = true;
    }
    let max_scroll = maxf(0.0, st.content - st.view);
    st.target = clampf(st.target, 0.0, max_scroll);
    let target = st.target;
    let pos = st.pos.step(target, dt, motion::SCROLL.stiffness, motion::SCROLL.damping);
    if consumed {
        ui.input.wheel = 0.0;
    }
    ui.r.push_clip(view);
    -pos
}

pub fn end_scroll(ui: &mut Ui, id: Id, view: Rect, content_height: f32) {
    ui.scroll_state(id).content = content_height;
    ui.pop_scroll_region();
    ui.r.pop_clip();
    if content_height <= view.h + 1.0 {
        return;
    }
    let t = ui.th();
    let hovered = ui.hover(&view);
    let vis = ui.anim(mix_id(id, 77), if hovered { 1.0 } else { 0.35 }, motion::FADE);
    let ratio = view.h / content_height;
    let bar_h = maxf(28.0, view.h * ratio);
    let max_scroll = content_height - view.h;
    let pos_x = ui.scroll_state(id).pos.x;
    let f = if max_scroll > 0.0 { clampf(pos_x / max_scroll, 0.0, 1.0) } else { 0.0 };
    let bar = Rect::new(view.r() - 5.0, view.y + 3.0 + (view.h - bar_h - 6.0) * f, 3.0, bar_h);
    ui.r.round_rect(
        bar,
        1.5,
        (if t.light { Color::new(0.0, 0.0, 0.0, 0.25) } else { Color::new(1.0, 1.0, 1.0, 0.22) }).alpha(vis),
    );
}

pub fn scroll_to(ui: &mut Ui, id: Id, y: f32) {
    ui.scroll_state(id).target = maxf(0.0, y);
}

/// Scrolls `id` so a flashed setting row drawn this frame is visible.
pub fn scroll_to_flash(ui: &mut Ui, id: Id, view: Rect, content_top: f32) {
    if ui.flash_y < 0.0 || ui.time - ui.flash_at > 0.6 {
        return;
    }
    let content_y = ui.flash_y - content_top;
    let st = ui.scroll_state(id);
    if content_y < st.target || content_y > st.target + view.h - 90.0 {
        st.target = maxf(0.0, content_y - 90.0);
    }
}
