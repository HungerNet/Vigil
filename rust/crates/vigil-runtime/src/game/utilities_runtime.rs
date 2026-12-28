//! Auto Who, the party detectors and Fast Buy in the game. The
//! detectors run in the services library, reached through the caller the runtime passes in.

use super::alerts::chat_prefix;
use super::class_finder::find_class;
use super::context::ContextDetector;
use super::hookless::Chest;
use super::jvm::jstring_to_utf8;
use super::mc::{
    current_screen, display_screen, print_chat, resolve_field, resolve_field_flex, resolve_instance_method,
    send_chat_message,
};
use super::modern::input::from_the_game;
use super::modern::shop::{self, Shop};
use crate::registry::Settings;
use crate::services::{ServicesCaller, client};
use crate::utilities::{self, ActivityKind, LiveState};
use crate::{clock, log};
use std::ffi::CStr;
use std::sync::atomic::{AtomicBool, AtomicI32, AtomicI64, Ordering};
use vigil_jni::jni::{Arg, Fid, Jni, Mid, Obj, jni_failed};

const WM_LBUTTONDOWN: u32 = 0x0201;
const WM_LBUTTONUP: u32 = 0x0202;
const WM_LBUTTONDBLCLK: u32 = 0x0203;

type Caller<'a> = Option<&'a dyn ServicesCaller>;

fn tick_ms() -> i64 {
    clock::tick_count64() as i64
}

/// The Fast Buy state the window thread shares with the Minecraft thread.
#[derive(Debug, Default)]
pub struct FastBuyInput {
    quick_buy_open: AtomicBool,
    pending_clicks: AtomicI32,
    button_held: AtomicBool,
    last_queued_ms: AtomicI64,
}

impl FastBuyInput {
    /// Whether the Quick Buy page is open.
    pub fn page_is_open(&self) -> bool {
        self.quick_buy_open.load(Ordering::SeqCst)
    }

    /// `UtilitiesRuntime::onMouse`: true to swallow the message. `fast_buy` is the setting's value.
    pub fn on_mouse(&self, fast_buy: bool, msg: u32) -> bool {
        if !fast_buy || !self.quick_buy_open.load(Ordering::SeqCst) {
            self.button_held.store(false, Ordering::SeqCst);
            return false;
        }
        if msg == WM_LBUTTONDOWN || msg == WM_LBUTTONDBLCLK {
            self.button_held.store(true, Ordering::SeqCst);
            self.last_queued_ms.store(tick_ms(), Ordering::SeqCst);
            // A short queue when spam clicking; each click becomes an instant purchase on the game thread.
            if self.pending_clicks.fetch_add(1, Ordering::SeqCst) > 64 {
                self.pending_clicks.store(64, Ordering::SeqCst);
            }
            return true;
        }
        if msg == WM_LBUTTONUP {
            self.button_held.store(false, Ordering::SeqCst);
            return true;
        }
        false
    }
}

/// Fast Buy's line under "Utilities".
pub fn bought(slot: i32) {
    utilities::add(ActivityKind::FastBuy, format!("Bought from Quick Buy slot {slot}"), false);
}

/// `UtilitiesRuntime`.
#[derive(Debug, Default)]
pub struct UtilitiesRuntime {
    pub input: std::sync::Arc<FastBuyInput>,
    fail_streak: i32,
    shop_resolved: bool,
    shop_failed: bool,
    cls_chest: Obj,
    cls_container: Obj,
    f_lower_inv: Fid,
    f_the_slot: Fid,
    f_inv_slots: Fid,
    f_slot_number: Fid,
    f_window_id: Fid,
    f_controller: Fid,
    f_player: Fid,
    m_stack_in_slot: Mid,
    m_display_name: Mid,
    m_window_click: Mid,
    /// The same in 1.21.11.
    modern_shop: Option<Shop>,
    /// Vigil's chest in 1.8.9, where the game calls Vigil.
    own_chest: Option<Chest>,
}

/// `utilities::settings()` member values (false when the setting is not declared).
fn on(s: &Settings, key: &str) -> bool {
    s.get_bool(key, false)
}

fn announce(env: &dyn Jni, mc: Obj, s: &Settings, text: &[u8]) {
    if on(s, "utilities.announce") {
        let mut line = chat_prefix();
        line.extend_from_slice(b"\xC2\xA77");
        line.extend_from_slice(text);
        print_chat(env, mc, &line);
    }
}

impl UtilitiesRuntime {
    /// `onChat`.
    pub fn on_chat(
        &mut self,
        c: Caller<'_>,
        s: &Settings,
        line: &[u8],
        bedwars_pregame: bool,
        hypixel: bool,
        now: f64,
    ) {
        client::aw_enable(c, on(s, "utilities.autoWho"));
        if !hypixel {
            return;
        }
        client::aw_chat(c, line, now, s.get_number("utilities.autoWho.delay", 400.0));
        if on(s, "utilities.partyChat") && bedwars_pregame {
            client::pc_chat(c, line, now);
        }
    }

    /// `onSpawns`.
    pub fn on_spawns(&mut self, c: Caller<'_>, ids: &[i32], now: f64) {
        for &id in ids {
            client::qp_spawn(c, id, now);
        }
    }

    /// `onWorldChanged`.
    pub fn on_world_changed(&mut self, c: Caller<'_>) {
        client::pc_reset(c);
        client::qp_reset(c);
        client::aw_reset(c);
    }

    /// `onHotkey`: toggles the utility bound to `vk`; its setting index.
    pub fn on_hotkey(&mut self, s: &mut Settings, vk: i32) -> Option<usize> {
        if vk == 0 {
            return None;
        }
        for (key, enabled) in [
            ("utilities.autoWho.key", "utilities.autoWho"),
            ("utilities.fastBuy.key", "utilities.fastBuy"),
            ("utilities.partyChat.key", "utilities.partyChat"),
            ("utilities.partyQueue.key", "utilities.partyQueue"),
            ("utilities.autoGg.key", "utilities.autoGg"),
            ("utilities.autoGlhf.key", "utilities.autoGlhf"),
        ] {
            let (Some(k), Some(e)) = (s.index(key), s.index(enabled)) else { continue };
            if s.get(k).i() == vk {
                let v = if s.get(e).b() { 0.0 } else { 1.0 };
                s.set(e, v);
                return Some(e);
            }
        }
        None
    }

    fn resolve_shop(&mut self, env: &dyn Jni, mc: Obj) -> bool {
        if crate::names::is_modern() {
            return self.modern_shop.get_or_insert_with(|| Shop::look_up(env, find_class)).complete();
        }
        if self.shop_resolved {
            return true;
        }
        if self.shop_failed {
            return false;
        }
        let global = |name: &CStr| {
            let l = find_class(env, name);
            if l.is_null() {
                return Obj::NULL;
            }
            let g = env.new_global_ref(l);
            env.delete_local_ref(l);
            g
        };
        self.cls_chest = global(c"net/minecraft/client/gui/inventory/GuiChest");
        self.cls_container = global(c"net/minecraft/client/gui/inventory/GuiContainer");
        if !self.cls_chest.is_null() {
            self.f_lower_inv = resolve_field(
                env,
                self.cls_chest,
                c"Lnet/minecraft/inventory/IInventory;",
                Some(c"lowerChestInventory"),
                Some(c"w"),
            );
        }
        if !self.cls_container.is_null() {
            let cont = self.cls_container;
            self.f_the_slot = resolve_field(env, cont, c"Lnet/minecraft/inventory/Slot;", Some(c"theSlot"), Some(c"u"));
            self.f_inv_slots =
                resolve_field(env, cont, c"Lnet/minecraft/inventory/Container;", Some(c"inventorySlots"), Some(c"h"));
        }
        let with_class = |name: &CStr, f: &mut dyn FnMut(Obj)| {
            let cls = find_class(env, name);
            if !cls.is_null() {
                f(cls);
                env.delete_local_ref(cls);
            }
        };
        with_class(c"net/minecraft/inventory/IInventory", &mut |inv| {
            self.m_stack_in_slot = resolve_instance_method(
                env,
                inv,
                c"(I)Lnet/minecraft/item/ItemStack;",
                Some(c"getStackInSlot"),
                Some(c"a"),
            );
        });
        with_class(c"net/minecraft/item/ItemStack", &mut |stack| {
            self.m_display_name =
                resolve_instance_method(env, stack, c"()Ljava/lang/String;", Some(c"getDisplayName"), Some(c"q"));
        });
        with_class(c"net/minecraft/inventory/Slot", &mut |slot| {
            self.f_slot_number = resolve_field(env, slot, c"I", Some(c"slotNumber"), Some(c"e"));
        });
        with_class(c"net/minecraft/inventory/Container", &mut |cont| {
            self.f_window_id = resolve_field(env, cont, c"I", Some(c"windowId"), Some(c"d"));
        });
        let mc_class = env.get_object_class(mc);
        self.f_controller = resolve_field(
            env,
            mc_class,
            c"Lnet/minecraft/client/multiplayer/PlayerControllerMP;",
            Some(c"playerController"),
            Some(c"c"),
        );
        self.f_player = resolve_field_flex(
            env,
            mc_class,
            Some(c"thePlayer"),
            Some(c"h"),
            &[c"Lnet/minecraft/client/entity/EntityPlayerSP;"],
        );
        env.delete_local_ref(mc_class);
        with_class(c"net/minecraft/client/multiplayer/PlayerControllerMP", &mut |pc| {
            self.m_window_click = resolve_instance_method(
                env,
                pc,
                c"(IIIILnet/minecraft/entity/player/EntityPlayer;)Lnet/minecraft/item/ItemStack;",
                Some(c"windowClick"),
                Some(c"a"),
            );
        });
        jni_failed(env);
        self.shop_resolved = !self.cls_chest.is_null()
            && !self.cls_container.is_null()
            && [self.f_lower_inv, self.f_the_slot, self.f_inv_slots, self.f_slot_number, self.f_window_id]
                .iter()
                .all(|f| !f.is_null())
            && !self.f_controller.is_null()
            && !self.f_player.is_null()
            && [self.m_stack_in_slot, self.m_display_name, self.m_window_click].iter().all(|m| !m.is_null());
        if !self.shop_resolved {
            self.shop_failed = true;
        }
        log::write(b"runtime", format!("fast buy: shop members resolved={}", i32::from(self.shop_resolved)).as_bytes());
        self.shop_resolved
    }

    /// `quickBuyVisible`: whether the shop on `screen` is the Quick Buy page, by its first slot's name.
    fn quick_buy_visible(&self, c: Caller<'_>, env: &dyn Jni, screen: Obj) -> bool {
        if let Some(shop) = &self.modern_shop {
            return shop.first_name(env, screen).is_some_and(|name| client::is_quick_buy_menu(c, &name));
        }
        if screen.is_null() || !env.is_instance_of(screen, self.cls_chest) {
            return false;
        }
        let mut found = false;
        let inv = env.get_object_field(screen, self.f_lower_inv);
        if !inv.is_null() && !jni_failed(env) {
            let stack = env.call_object_method(inv, self.m_stack_in_slot, &[Arg::I(0)]);
            if !stack.is_null() && !jni_failed(env) {
                let name = env.call_object_method(stack, self.m_display_name, &[]);
                if !name.is_null() && !jni_failed(env) {
                    found = client::is_quick_buy_menu(c, &jstring_to_utf8(env, name));
                }
                if !name.is_null() {
                    env.delete_local_ref(name);
                }
                env.delete_local_ref(stack);
            }
            env.delete_local_ref(inv);
        }
        jni_failed(env);
        found
    }

    /// The chest on `screen` becomes Vigil's, which asks about each click (`Runtime::on_shop_click`).
    fn hear_clicks(&mut self, env: &dyn Jni, mc: Obj, screen: Obj) {
        let own = if let Some(shop) = &mut self.modern_shop {
            shop.own_chest(env, mc, screen)
        } else {
            let player = env.get_object_field(mc, self.f_player);
            let chest = self.own_chest.get_or_insert_with(|| Chest::new(env, find_class, shop::native()));
            let own = chest.own(env, player, screen);
            if !player.is_null() {
                env.delete_local_ref(player);
            }
            own
        };
        if !own.is_null() {
            display_screen(env, mc, own);
            env.delete_local_ref(own);
        }
    }

    /// `replayClick`: the queued click as the shop's middle-click purchase; the slot (-1: none).
    fn replay_click(&self, env: &dyn Jni, mc: Obj, screen: Obj) -> Option<i32> {
        if let Some(shop) = &self.modern_shop {
            return shop.buy(env, mc, screen);
        }
        let mut ok = None;
        let slot = env.get_object_field(screen, self.f_the_slot);
        let container = env.get_object_field(screen, self.f_inv_slots);
        let controller = env.get_object_field(mc, self.f_controller);
        let player = env.get_object_field(mc, self.f_player);
        if !jni_failed(env) && !container.is_null() && !controller.is_null() && !player.is_null() {
            if slot.is_null() {
                ok = Some(-1);
            } else {
                let slot_number = env.get_int_field(slot, self.f_slot_number);
                let window_id = env.get_int_field(container, self.f_window_id);
                if !jni_failed(env) {
                    let args = [Arg::I(window_id), Arg::I(slot_number), Arg::I(2), Arg::I(3), Arg::L(player)];
                    let result = env.call_object_method(controller, self.m_window_click, &args);
                    let clicked = !jni_failed(env);
                    if !result.is_null() {
                        env.delete_local_ref(result);
                    }
                    // The slot is told even when the click failed (the caller ignores it then).
                    ok = clicked.then_some(slot_number);
                }
            }
        }
        for o in [slot, container, controller, player] {
            if !o.is_null() {
                env.delete_local_ref(o);
            }
        }
        ok
    }

    /// `update`: runs the utilities once per client tick.
    #[allow(clippy::too_many_arguments)]
    pub fn update(
        &mut self,
        c: Caller<'_>,
        s: &Settings,
        env: &dyn Jni,
        mc: Obj,
        ctx: &ContextDetector,
        hypixel: bool,
        chat_available: bool,
        now: f64,
    ) {
        let pregame = hypixel && ctx.bedwars_pregame();
        client::aw_enable(c, on(s, "utilities.autoWho"));
        if client::aw_due(c, now) {
            if send_chat_message(env, mc, b"/who") {
                client::aw_sent(c);
                utilities::add(ActivityKind::AutoWho, "Sent /who as the game started".into(), false);
            } else {
                client::aw_failed(c, now);
            }
        }
        if on(s, "utilities.partyChat") && pregame {
            for a in client::pc_poll(c, now) {
                let names = a.names.iter().map(|n| String::from_utf8_lossy(n)).collect::<Vec<_>>().join(", ");
                let verb = if a.joined { " joined: " } else { " quit: " };
                utilities::add(ActivityKind::PartyChat, format!("Party of {}{verb}{names}", a.size), true);
                let tail = if a.joined { " joined." } else { " quit." };
                announce(env, mc, s, format!("Party of \u{a7}c{}\u{a7}7{tail}", a.size).as_bytes());
            }
        } else {
            client::pc_reset(c);
        }
        let max_party = client::max_party_size_from_mode(c, ctx.mode());
        client::qp_set_active(c, on(s, "utilities.partyQueue") && pregame, now);
        if client::qp_active(c) {
            if max_party != client::qp_max(c) && !ctx.mode().is_empty() {
                client::qp_set_max(c, max_party, now);
            }
            let r = client::qp_poll(c, now);
            if r.requeue_suggested {
                let text = "Fresh server: ids are too low to read parties";
                utilities::add(ActivityKind::PartyQueue, text.into(), false);
                announce(env, mc, s, "New server \u{b7} \u{a7}erequeue to read parties".as_bytes());
            }
            for p in &r.parties {
                let text = format!("Queue party of {} (ids {}\u{2013}{})", p.size, p.min_id, p.max_id);
                utilities::add(ActivityKind::PartyQueue, text, true);
                let line = format!(
                    "Queue party of \u{a7}c{} \u{a7}7(ids \u{a7}e{}\u{a7}7-\u{a7}e{}\u{a7}7)",
                    p.size, p.min_id, p.max_id
                );
                announce(env, mc, s, line.as_bytes());
            }
        }
        let input = std::sync::Arc::clone(&self.input);
        let mut shop_open = false;
        if on(s, "utilities.fastBuy") && (hypixel || shop::anywhere()) && self.resolve_shop(env, mc) {
            let screen = current_screen(env, mc);
            if !screen.is_null() {
                shop_open = self.quick_buy_visible(c, env, screen);
                if shop_open && from_the_game() {
                    self.hear_clicks(env, mc, screen);
                }
                if shop_open {
                    while input.pending_clicks.load(Ordering::SeqCst) > 0 {
                        if let Some(slot) = self.replay_click(env, mc, screen) {
                            input.pending_clicks.fetch_sub(1, Ordering::SeqCst);
                            self.fail_streak = 0;
                            if slot >= 0 {
                                bought(slot);
                            }
                        } else {
                            self.fail_streak += 1;
                            if self.fail_streak < 8 {
                                break;
                            }
                            // Never leave the queue stuck.
                            input.pending_clicks.fetch_sub(1, Ordering::SeqCst);
                            self.fail_streak = 0;
                        }
                    }
                }
                env.delete_local_ref(screen);
            }
        }
        input.quick_buy_open.store(shop_open, Ordering::SeqCst);
        if !shop_open
            && input.pending_clicks.load(Ordering::SeqCst) > 0
            && !input.button_held.load(Ordering::SeqCst)
            && tick_ms() - input.last_queued_ms.load(Ordering::SeqCst) > 350
        {
            input.pending_clicks.store(0, Ordering::SeqCst);
        }
        let mut mode = String::from_utf8_lossy(ctx.mode()).into_owned();
        if let Some(first) = mode.get_mut(0..1) {
            first.make_ascii_uppercase();
        }
        utilities::set_live_state(LiveState {
            hosted: true,
            hypixel,
            chat_reader: chat_available,
            bedwars_pregame: pregame,
            mode,
            queue_max_party: max_party,
            quick_buy_open: shop_open,
        });
    }
}
