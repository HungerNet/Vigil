//! `src/ui/page_players.cpp`: the investigation experience — one roster, one profile per player:
//! Summary (confidence over the session, what drives it, milestones, strongest evidence), Evidence
//! (`evidence.rs`), Behavior (how the player fights, clicks and moves) and Identity (account, nick
//! status and the denickers).

mod behavior;
mod header;
mod identity;
mod popovers;
mod roster;
mod summary;

use crate::common::{page_header, page_purpose, sorted_players};
use crate::host;
use crate::pages::records::action_banner;
use crate::state::{Ctx, Page, ProfileTab};
pub use behavior::draw_behavior_tab;
use header::profile_header;
use identity::identity_tab;
pub use popovers::{ConfirmPopover, MoreMenu, draw_confirm, draw_more};
use roster::roster;
pub use summary::draw_summary_tab;
use vigil_detection::evidence::Text;
use vigil_ui::anim::{ease, motion};
use vigil_ui::gfx::Rect;
use vigil_ui::icons::Icon;
use vigil_ui::widgets::{card, divider, empty_state, hash_id, tabs};

fn is_nicked(ctx: &mut Ctx<'_>, key: &[u8]) -> bool {
    host::identity_find(ctx.host, key).is_some_and(|p| p.nicked)
}

fn cat(parts: &[&[u8]]) -> Text {
    parts.concat()
}

pub fn draw(ctx: &mut Ctx<'_>, area: Rect) {
    let top = page_header(ctx.ui, area, "Players", page_purpose(Page::Players));
    let list = Rect::new(area.x, top, 286.0, area.b() - top);
    roster(ctx, list);
    let main = Rect::new(list.r() + 14.0, top, area.r() - list.r() - 14.0, area.b() - top);
    let e = ctx.e;
    let mut p = if ctx.state.selected_player.is_empty() {
        None
    } else {
        e.session().find(&ctx.state.selected_player).map(|i| e.session().player(i))
    };
    if p.is_none() {
        let players = sorted_players(e, 0, "", false);
        p = players.iter().find(|c| e.in_this_game(c)).copied();
        if p.is_none() {
            p = players.first().copied();
        }
        if let Some(pp) = p {
            ctx.state.selected_player = pp.key.clone();
        }
    }
    let Some(p) = p else {
        card(ctx.ui, main, false, -1.0);
        empty_state(
            ctx.ui,
            main,
            Icon::Players,
            "Nobody to investigate yet",
            "When Vigil observes players in a game or replay, they appear on the left. Select one to see their confidence, evidence, behavior and identity.",
        );
        return;
    };
    let head = Rect::new(main.x, main.y, main.w, 88.0);
    profile_header(ctx, p, head);

    let tab_labels =
        vec!["Summary".to_string(), "Evidence".to_string(), "Behavior".to_string(), "Identity".to_string()];
    let mut tab = ctx.state.profile_tab as i32;
    tabs(ctx.ui, hash_id("profile-tabs"), main.x + 6.0, head.b() + 16.0, &tab_labels, &mut tab);
    ctx.state.profile_tab = ProfileTab::from_index(tab);
    divider(ctx.ui, main.x, main.r(), head.b() + 44.0);

    if ctx.state.profile_tab_shown != ctx.state.profile_tab {
        ctx.state.profile_tab_shown = ctx.state.profile_tab;
        ctx.state.profile_tab_changed_at = ctx.ui.time;
    }
    let k = ease::out_cubic(motion::progress(ctx.ui.time, ctx.state.profile_tab_changed_at, motion::TAB));
    let content = Rect::new(main.x, head.b() + 56.0, main.w, main.b() - head.b() - 56.0);
    ctx.ui.r.push_alpha(k);
    ctx.ui.r.push_offset(0.0, (1.0 - k) * motion::travel(motion::TAB_TRAVEL));
    match ctx.state.profile_tab {
        ProfileTab::Summary => draw_summary_tab(ctx, p, content),
        ProfileTab::Evidence => crate::pages::evidence::draw_evidence_tab(ctx, p, content),
        ProfileTab::Behavior => draw_behavior_tab(ctx, p, content),
        ProfileTab::Identity => identity_tab(ctx, p, content),
    }
    ctx.ui.r.pop_offset();
    ctx.ui.r.pop_alpha();
    action_banner(ctx, main);
}
