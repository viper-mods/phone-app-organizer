//! Phone App Organizer (`viper_phone_app_organizer`) for GTA VI (VIper).
//!
//! Organizes GTA VI in-game phone home screen app icons across multiple swipeable
//! pages, rearranges/hides apps, and automatically relocates colliding mod apps
//! (such as Panda Mart, Vice Hustle, Custom Radio, and VISF) so they never
//! overwrite each other's slots.

#![cfg_attr(not(test), no_std)]
#![cfg_attr(test, allow(dead_code))]

extern crate alloc;

pub mod hooks;
pub mod layout;

#[cfg(not(test))]
mod runtime {
    use alloc::format;
    use alloc::string::String;
    use alloc::vec;
    use alloc::vec::Vec;

    use viper::controls::{self, Control};
    use viper::menu::{Event, Menu, MenuHandler, Page, Row};
    use viper::pad::{self, PadButton};
    use viper::{Flow, Game, Mod, Result};

    use crate::hooks::{self, STATE};
    use crate::layout::{
        decode_hex_list, decode_page_assignments, encode_hex_list, encode_page_assignments,
        format_app_name, format_page_indicator, step_page, DiscoveredApp, LayoutConfig,
        SwipeContext, SwipeDecision, SwipeDetector, SwipeInputs, APPS_PER_PAGE_PRESETS,
        DEFAULT_APPS_PER_PAGE,
    };

    const PAGE_MAIN: u32 = 0;
    const PAGE_APPS: u32 = 1;
    const PAGE_APP_DETAIL: u32 = 2;

    const STORE_AUTO_RELOCATE: &str = "auto_relocate";
    const STORE_CUSTOM_ORDER: &str = "custom_order";
    const STORE_HIDDEN_APPS: &str = "hidden_apps";
    const STORE_APPS_PER_PAGE: &str = "apps_per_page";
    const STORE_APP_PAGES: &str = "app_pages";
    const STORE_PAGE_WRAP: &str = "page_wrap";
    const STORE_SWIPE_SWITCH: &str = "swipe_switch";

    const CTRL_FRONTEND_LB: Control = Control::named("INPUT_FRONTEND_LB");
    const CTRL_FRONTEND_RB: Control = Control::named("INPUT_FRONTEND_RB");
    const CTRL_PHONE_LEFT: Control = Control::named("INPUT_CELLPHONE_LEFT");
    const CTRL_PHONE_RIGHT: Control = Control::named("INPUT_CELLPHONE_RIGHT");
    const CTRL_PHONE_CANCEL: Control = Control::named("INPUT_CELLPHONE_CANCEL");

    // Win32 virtual keys sampled directly via `viper::host::async_key_state` (so Q/E, [/],
    // PageUp/PageDown, and Arrow keys work even while GTA VI's cellphone disables frontend controls).
    const VK_BACK: i32 = 0x08;
    const VK_ESCAPE: i32 = 0x1B;
    const VK_PRIOR: i32 = 0x21; // Page Up
    const VK_NEXT: i32 = 0x22; // Page Down
    const VK_LEFT: i32 = 0x25;
    const VK_RIGHT: i32 = 0x27;
    const VK_Q: i32 = 0x51;
    const VK_E: i32 = 0x45;
    const VK_OEM_4: i32 = 0xDB; // '['
    const VK_OEM_6: i32 = 0xDD; // ']'

    const PAGE_INDICATOR_MS: u32 = 2200;

    fn apps_per_page_preset_index(n: usize) -> usize {
        APPS_PER_PAGE_PRESETS
            .iter()
            .position(|&p| p == n)
            .unwrap_or(0)
    }

    fn apps_per_page_options() -> Vec<String> {
        vec![
            String::from("12 (3x4)"),
            String::from("9 (3x3)"),
            String::from("6 (3x2)"),
            String::from("16 (4x4)"),
            String::from("Off (Single Page)"),
        ]
    }

    /// Loads saved config from `g.store()` (in-game store) and `g.settings()` (launcher TOML).
    /// Fully backwards-compatible with v0.1.0 configs that only have `auto_relocate`,
    /// `custom_order`, and `hidden_apps`.
    fn load_config(g: &Game<'_>) -> LayoutConfig {
        let settings = g.settings();
        let store = g.store();

        let auto_relocate = store
            .get_bool(STORE_AUTO_RELOCATE)
            .or_else(|| settings.get_bool(STORE_AUTO_RELOCATE))
            .unwrap_or(true);

        let custom_order_raw = store
            .get(STORE_CUSTOM_ORDER)
            .filter(|s| !s.trim().is_empty())
            .or_else(|| settings.get(STORE_CUSTOM_ORDER))
            .unwrap_or_default();

        let hidden_apps_raw = store
            .get(STORE_HIDDEN_APPS)
            .filter(|s| !s.trim().is_empty())
            .or_else(|| settings.get(STORE_HIDDEN_APPS))
            .unwrap_or_default();

        let apps_per_page = store
            .get_i64(STORE_APPS_PER_PAGE)
            .or_else(|| settings.get_i64(STORE_APPS_PER_PAGE))
            .map(|v| LayoutConfig::sanitize_apps_per_page(v.max(0) as usize))
            .unwrap_or(DEFAULT_APPS_PER_PAGE);

        let app_pages_raw = store
            .get(STORE_APP_PAGES)
            .filter(|s| !s.trim().is_empty())
            .or_else(|| settings.get(STORE_APP_PAGES))
            .unwrap_or_default();

        let page_wrap = store
            .get_bool(STORE_PAGE_WRAP)
            .or_else(|| settings.get_bool(STORE_PAGE_WRAP))
            .unwrap_or(true);

        let swipe_switch = store
            .get_bool(STORE_SWIPE_SWITCH)
            .or_else(|| settings.get_bool(STORE_SWIPE_SWITCH))
            .unwrap_or(true);

        LayoutConfig {
            auto_relocate,
            custom_order: decode_hex_list(&custom_order_raw),
            hidden_apps: decode_hex_list(&hidden_apps_raw),
            apps_per_page,
            page_assignments: decode_page_assignments(&app_pages_raw),
            page_wrap,
            swipe_switch,
        }
    }

    /// Persists the current `LayoutConfig` to both `g.store()` and `g.settings()`.
    fn save_config(g: &Game<'_>, cfg: &LayoutConfig) -> Result<()> {
        let order_str = encode_hex_list(&cfg.custom_order);
        let hidden_str = encode_hex_list(&cfg.hidden_apps);
        let pages_str = encode_page_assignments(&cfg.page_assignments);
        let apps_per_page = cfg.apps_per_page as i64;

        let store = g.store();
        store.set(STORE_AUTO_RELOCATE, cfg.auto_relocate)?;
        store.set(STORE_CUSTOM_ORDER, &order_str)?;
        store.set(STORE_HIDDEN_APPS, &hidden_str)?;
        store.set(STORE_APPS_PER_PAGE, apps_per_page)?;
        store.set(STORE_APP_PAGES, &pages_str)?;
        store.set(STORE_PAGE_WRAP, cfg.page_wrap)?;
        store.set(STORE_SWIPE_SWITCH, cfg.swipe_switch)?;
        let _ = store.save();

        let settings = g.settings();
        let _ = settings.set(STORE_AUTO_RELOCATE, cfg.auto_relocate);
        let _ = settings.set(STORE_CUSTOM_ORDER, &order_str);
        let _ = settings.set(STORE_HIDDEN_APPS, &hidden_str);
        let _ = settings.set(STORE_APPS_PER_PAGE, apps_per_page);
        let _ = settings.set(STORE_APP_PAGES, &pages_str);
        let _ = settings.set(STORE_PAGE_WRAP, cfg.page_wrap);
        let _ = settings.set(STORE_SWIPE_SWITCH, cfg.swipe_switch);
        let _ = settings.save();

        Ok(())
    }

    fn resolve_target_app(explicit_id: Option<u32>) -> Option<u32> {
        if let Some(id) = explicit_id {
            if id != 0 {
                return Some(id);
            }
        }
        let focused = hooks::focused_app_id();
        (focused != 0).then_some(focused)
    }

    fn action_switch_page(g: &Game<'_>, delta: isize, quiet_if_single: bool) -> Result<()> {
        let (switched, active, total) = {
            let mut st = STATE.lock();
            let total = st.page_count.max(1);
            if let Some(next) = step_page(st.active_page, total, delta, st.config.page_wrap) {
                st.active_page = next;
                (true, next, total)
            } else {
                (false, st.active_page.min(total - 1), total)
            }
        };

        if switched {
            let refreshed = hooks::trigger_home_refresh();
            viper::log!(
                "phone-app-organizer: switched to page {}/{} (refreshed={})",
                active + 1,
                total,
                refreshed
            );
            let indicator = if refreshed {
                format_page_indicator(active, total, false)
            } else {
                format!("{} (reopen phone)", format_page_indicator(active, total, false))
            };
            let _ = g.help_text(&indicator, PAGE_INDICATOR_MS);
            Ok(())
        } else if quiet_if_single {
            Ok(())
        } else if total <= 1 {
            g.notify("Only 1 phone page right now. Lower Apps Per Page or move an app to Page 2.")
        } else {
            g.notify(&format!(
                "Already on page {}/{} (enable Wrap Around Pages to loop).",
                active + 1,
                total
            ))
        }
    }

    fn action_move_up(g: &Game<'_>, app_id: Option<u32>) -> Result<()> {
        let Some(target) = resolve_target_app(app_id) else {
            return g.notify("No focused phone app yet. Open your phone and highlight an app.");
        };
        let (changed, cfg_copy) = {
            let mut st = STATE.lock();
            let discovered = st.discovered.clone();
            let changed = st.config.move_up(target, &discovered);
            (changed, st.config.clone())
        };
        if changed {
            save_config(g, &cfg_copy)?;
            let refreshed = hooks::trigger_home_refresh();
            let name = format_app_name(target);
            if refreshed {
                g.notify(&format!("Moved {name} earlier."))
            } else {
                g.notify(&format!("Moved {name} earlier (reopen phone to apply)."))
            }
        } else {
            g.notify(&format!("{} is already at the top.", format_app_name(target)))
        }
    }

    fn action_move_down(g: &Game<'_>, app_id: Option<u32>) -> Result<()> {
        let Some(target) = resolve_target_app(app_id) else {
            return g.notify("No focused phone app yet. Open your phone and highlight an app.");
        };
        let (changed, cfg_copy) = {
            let mut st = STATE.lock();
            let discovered = st.discovered.clone();
            let changed = st.config.move_down(target, &discovered);
            (changed, st.config.clone())
        };
        if changed {
            save_config(g, &cfg_copy)?;
            let refreshed = hooks::trigger_home_refresh();
            let name = format_app_name(target);
            if refreshed {
                g.notify(&format!("Moved {name} later."))
            } else {
                g.notify(&format!("Moved {name} later (reopen phone to apply)."))
            }
        } else {
            g.notify(&format!("{} is already at the end.", format_app_name(target)))
        }
    }

    fn action_move_to_top(g: &Game<'_>, app_id: Option<u32>) -> Result<()> {
        let Some(target) = resolve_target_app(app_id) else {
            return g.notify("No focused phone app yet. Open your phone and highlight an app.");
        };
        let (changed, cfg_copy) = {
            let mut st = STATE.lock();
            let discovered = st.discovered.clone();
            let changed = st.config.move_to_top(target, &discovered);
            if changed {
                st.active_page = 0;
            }
            (changed, st.config.clone())
        };
        if changed {
            save_config(g, &cfg_copy)?;
            let refreshed = hooks::trigger_home_refresh();
            let name = format_app_name(target);
            if refreshed {
                g.notify(&format!("Moved {name} to Page 1, slot #1."))
            } else {
                g.notify(&format!(
                    "Moved {name} to Page 1, slot #1 (reopen phone to apply)."
                ))
            }
        } else {
            g.notify(&format!(
                "{} is already at Page 1, slot #1.",
                format_app_name(target)
            ))
        }
    }

    fn action_move_next_page(g: &Game<'_>, app_id: Option<u32>) -> Result<()> {
        let Some(target) = resolve_target_app(app_id) else {
            return g.notify("No focused phone app yet. Open your phone and highlight an app.");
        };
        let (moved_to, cfg_copy) = {
            let mut st = STATE.lock();
            let discovered = st.discovered.clone();
            let moved_to = st.config.move_to_next_page(target, &discovered);
            if let Some(p) = moved_to {
                st.active_page = p as usize;
            }
            (moved_to, st.config.clone())
        };
        if let Some(new_page) = moved_to {
            save_config(g, &cfg_copy)?;
            let refreshed = hooks::trigger_home_refresh();
            let name = format_app_name(target);
            if refreshed {
                g.notify(&format!("Moved {name} to Page {}.", new_page + 1))
            } else {
                g.notify(&format!(
                    "Moved {name} to Page {} (reopen phone to apply).",
                    new_page + 1
                ))
            }
        } else {
            g.notify(&format!(
                "{} is already alone on the last page.",
                format_app_name(target)
            ))
        }
    }

    fn action_move_prev_page(g: &Game<'_>, app_id: Option<u32>) -> Result<()> {
        let Some(target) = resolve_target_app(app_id) else {
            return g.notify("No focused phone app yet. Open your phone and highlight an app.");
        };
        let (moved_to, cfg_copy) = {
            let mut st = STATE.lock();
            let discovered = st.discovered.clone();
            let moved_to = st.config.move_to_prev_page(target, &discovered);
            if let Some(p) = moved_to {
                st.active_page = p as usize;
            }
            (moved_to, st.config.clone())
        };
        if let Some(new_page) = moved_to {
            save_config(g, &cfg_copy)?;
            let refreshed = hooks::trigger_home_refresh();
            let name = format_app_name(target);
            if refreshed {
                g.notify(&format!("Moved {name} to Page {}.", new_page + 1))
            } else {
                g.notify(&format!(
                    "Moved {name} to Page {} (reopen phone to apply).",
                    new_page + 1
                ))
            }
        } else {
            g.notify(&format!("{} is already on Page 1.", format_app_name(target)))
        }
    }

    fn action_toggle_hide(g: &Game<'_>, app_id: Option<u32>) -> Result<()> {
        let Some(target) = resolve_target_app(app_id) else {
            return g.notify("No focused phone app yet. Open your phone and highlight an app.");
        };
        let (now_hidden, cfg_copy) = {
            let mut st = STATE.lock();
            let hidden = st.config.toggle_hidden(target);
            (hidden, st.config.clone())
        };
        save_config(g, &cfg_copy)?;
        let refreshed = hooks::trigger_home_refresh();
        let name = format_app_name(target);
        let verb = if now_hidden { "Hidden" } else { "Shown" };
        if refreshed {
            g.notify(&format!("{verb} {name}."))
        } else {
            g.notify(&format!("{verb} {name} (reopen phone to apply)."))
        }
    }

    fn action_reset_order(g: &Game<'_>) -> Result<()> {
        let cfg_copy = {
            let mut st = STATE.lock();
            st.config.reset();
            st.active_page = 0;
            st.config.clone()
        };
        save_config(g, &cfg_copy)?;
        let refreshed = hooks::trigger_home_refresh();
        if refreshed {
            g.notify("Phone app order and page assignments reset to stock.")
        } else {
            g.notify("Phone app order and page assignments reset to stock (reopen phone to apply).")
        }
    }

    // =========================================================================
    // In-Game Swipe / LB-RB / Q-E Page Switch Poller
    // =========================================================================

    #[inline]
    fn sample_vk(focused: bool, vk: i32) -> (bool, bool) {
        if !focused || viper::input::chord_held(vk as u8) {
            return (false, false);
        }
        viper::host::async_key_state(vk)
    }

    struct SwipePoller {
        detector: SwipeDetector,
        last_epoch: u32,
    }

    impl SwipePoller {
        fn new() -> Self {
            Self {
                detector: SwipeDetector::new(),
                last_epoch: 0,
            }
        }

        fn tick(&mut self, g: &Game<'_>) -> Result<Flow> {
            let now = g.now_ms();
            let focused_win = viper::host::focused_window().is_some();

            // Physical controller (XInput + DualSense/GameInput via VIper bus) — works even when
            // GTA VI's cellphone script disables `INPUT_FRONTEND_LB` / `INPUT_FRONTEND_RB`.
            let pad_state = pad::read_game_pad(now);

            // Physical keyboard (`GetAsyncKeyState` with tap-latch low bit — never misses quick taps).
            let (q_d, q_t) = sample_vk(focused_win, VK_Q);
            let (lbk_d, lbk_t) = sample_vk(focused_win, VK_OEM_4);
            let (pu_d, pu_t) = sample_vk(focused_win, VK_PRIOR);

            let (e_d, e_t) = sample_vk(focused_win, VK_E);
            let (rbk_d, rbk_t) = sample_vk(focused_win, VK_OEM_6);
            let (pd_d, pd_t) = sample_vk(focused_win, VK_NEXT);

            let (kl_d, kl_t) = sample_vk(focused_win, VK_LEFT);
            let (kr_d, kr_t) = sample_vk(focused_win, VK_RIGHT);
            let (esc_d, _) = sample_vk(focused_win, VK_ESCAPE);
            let (bs_d, _) = sample_vk(focused_win, VK_BACK);

            // Game-control fallback for custom remappers / virtual pads.
            let ctrl_lb = controls::pressed(g, CTRL_FRONTEND_LB);
            let ctrl_rb = controls::pressed(g, CTRL_FRONTEND_RB);
            let ctrl_left = controls::pressed(g, CTRL_PHONE_LEFT);
            let ctrl_right = controls::pressed(g, CTRL_PHONE_RIGHT);
            let ctrl_cancel = controls::pressed(g, CTRL_PHONE_CANCEL);

            let inputs = SwipeInputs {
                prev_down: pad_state.is_button_down(PadButton::Lb) || q_d || lbk_d || pu_d || ctrl_lb,
                prev_tapped: q_t || lbk_t || pu_t,
                next_down: pad_state.is_button_down(PadButton::Rb) || e_d || rbk_d || pd_d || ctrl_rb,
                next_tapped: e_t || rbk_t || pd_t,
                left_down: pad_state.is_down(PadButton::Left) || kl_d || ctrl_left,
                left_tapped: kl_t,
                right_down: pad_state.is_down(PadButton::Right) || kr_d || ctrl_right,
                right_tapped: kr_t,
                cancel_down: pad_state.is_button_down(PadButton::B) || esc_d || bs_d || ctrl_cancel,
            };

            let menu_blocking = viper::host::any_menu_blocking();
            let on_home = hooks::is_on_home_screen();
            let epoch = hooks::home_refresh_epoch();
            let (swipe_enabled, active_page, page_count, active_page_len, first_app, last_app) = {
                let st = STATE.lock();
                (
                    st.config.swipe_switch,
                    st.active_page,
                    st.page_count,
                    st.active_page_apps.len(),
                    st.active_page_apps.first().copied().unwrap_or(0),
                    st.active_page_apps.last().copied().unwrap_or(0),
                )
            };

            // Show subtle page indicator when the phone home screen opens with >1 page.
            if on_home && !menu_blocking && epoch != self.last_epoch {
                self.last_epoch = epoch;
                if page_count > 1 && now.saturating_sub(self.detector.last_switch_ms()) > 400 {
                    let indicator = format_page_indicator(active_page, page_count, swipe_enabled);
                    let _ = g.help_text(&indicator, PAGE_INDICATOR_MS);
                }
            }

            let decision = self.detector.poll(
                inputs,
                SwipeContext {
                    now_ms: now,
                    menu_blocking,
                    on_home_screen: on_home,
                    swipe_enabled,
                    page_count,
                    active_page_len,
                    first_app,
                    last_app,
                    focused_app: hooks::focused_app_id(),
                    focused_slot: hooks::focused_slot(),
                },
            );

            match decision {
                SwipeDecision::None => {}
                SwipeDecision::CancelHome => {
                    hooks::set_on_home_screen(false);
                }
                SwipeDecision::SwitchPage(delta) => {
                    let _ = action_switch_page(g, delta, true);
                }
            }

            Ok(Flow::Continue)
        }
    }

    // =========================================================================
    // VIper Mod Menu
    // =========================================================================

    struct OrganizerMenu {
        selected_app_id: u32,
        apps_snapshot: Vec<DiscoveredApp>,
    }

    impl OrganizerMenu {
        fn new() -> Self {
            Self {
                selected_app_id: 0,
                apps_snapshot: Vec::new(),
            }
        }

        fn build_main_rows(&self) -> Vec<Row> {
            let st = STATE.lock();
            let auto_reloc = st.config.auto_relocate;
            let apps_per_page = st.config.apps_per_page;
            let swipe_switch = st.config.swipe_switch;
            let page_wrap = st.config.page_wrap;
            let active_page = st.active_page;
            let page_count = st.page_count.max(1);
            let app_count = st.discovered.len();
            let reloc = st.last_relocated_count;
            let hooks_ok = st.hooks_installed;
            let focused = hooks::focused_app_id();
            let focused_label = if focused != 0 {
                format_app_name(focused)
            } else {
                String::from("None (open phone)")
            };
            let focused_hidden = focused != 0 && st.config.is_hidden(focused);
            drop(st);

            let page_detail = if hooks::is_deferring_to_vise() {
                String::from("VISE phone_grid_v1")
            } else {
                format!("Page {}/{}", active_page + 1, page_count)
            };
            let apps_detail = if reloc > 0 {
                format!("{app_count} apps · {page_count}p · {reloc} reloc")
            } else {
                format!("{app_count} apps · {page_count}p")
            };

            vec![
                Row::action("Next Phone Page")
                    .id("next_page")
                    .detail(page_detail.clone())
                    .description("Switch to the next phone home screen page (in-game: RB / E or swipe Right past last app)."),
                Row::action("Previous Phone Page")
                    .id("prev_page")
                    .detail(page_detail)
                    .description("Switch to the previous phone home screen page (in-game: LB / Q or swipe Left past first app)."),
                Row::list(
                    "Apps Per Page",
                    apps_per_page_options(),
                    apps_per_page_preset_index(apps_per_page),
                )
                .id("apps_per_page")
                .description("How many auto-placed apps fit on one phone page before overflowing to the next page."),
                Row::toggle("Swipe & LB/RB Page Switch", swipe_switch)
                    .id("swipe_switch")
                    .description("Switch phone pages directly while on the home screen using LB/RB, Q/E, or swiping Left/Right past the first/last app."),
                Row::toggle("Wrap Around Pages", page_wrap)
                    .id("page_wrap")
                    .description("Loop back to Page 1 when swiping past the last page (and vice versa)."),
                Row::toggle("Auto-Relocate Colliding Mod Apps", auto_reloc)
                    .id("auto_relocate")
                    .description("Automatically places colliding or newly installed mod apps (e.g. Panda Mart + Vice Hustle) into free slots instead of overwriting."),
                Row::action("Move Focused App to Next Page")
                    .id("focused_next_page")
                    .detail(focused_label.clone())
                    .description("Moves the currently focused phone app to the next page (creates a new page if needed)."),
                Row::action("Move Focused App to Previous Page")
                    .id("focused_prev_page")
                    .detail(focused_label.clone())
                    .description("Moves the currently focused phone app to the previous page."),
                Row::action("Move Focused App Earlier")
                    .id("focused_up")
                    .detail(focused_label.clone())
                    .description("Swaps the currently focused phone app one slot earlier."),
                Row::action("Move Focused App Later")
                    .id("focused_down")
                    .detail(focused_label.clone())
                    .description("Swaps the currently focused phone app one slot later."),
                Row::action("Move Focused App to Top")
                    .id("focused_top")
                    .detail(focused_label.clone())
                    .description("Moves the currently focused phone app to Page 1, slot #1."),
                Row::action(if focused_hidden {
                    "Show Focused App"
                } else {
                    "Hide / Show Focused App"
                })
                .id("focused_hide")
                .detail(focused_label)
                .description("Hides or restores the currently focused phone app on the home screen."),
                Row::submenu("Discovered Phone Apps")
                    .id("discovered_apps")
                    .detail(apps_detail)
                    .description(format!(
                        "Browse, reorder, move between pages, or hide any discovered phone app. Hooks active: {hooks_ok}/3."
                    )),
                Row::action("Reset to Stock Order")
                    .id("reset_order")
                    .description("Clears custom slot ordering, per-app page assignments, and un-hides all apps."),
            ]
        }

        fn build_apps_page(&mut self) -> Page {
            let st = STATE.lock();
            self.apps_snapshot = st.discovered.clone();
            let page_count = st.page_count.max(1);
            drop(st);

            let rows = if self.apps_snapshot.is_empty() {
                vec![Row::action("No phone apps discovered yet")
                    .id("empty")
                    .description("Open your in-game phone once so the organizer can capture the home screen apps.")]
            } else {
                self.apps_snapshot
                    .iter()
                    .map(|app| {
                        let slot_prefix = if app.visible {
                            if page_count > 1 {
                                format!("P{} #{} ", app.page + 1, app.slot + 1)
                            } else {
                                format!("#{} ", app.slot + 1)
                            }
                        } else {
                            String::from("[Hidden] ")
                        };
                        let status = if !app.visible {
                            String::from("Hidden")
                        } else if app.relocated {
                            format!("Page {} · Reloc", app.page + 1)
                        } else if app.is_custom {
                            format!("Page {} · Mod", app.page + 1)
                        } else {
                            format!("Page {}", app.page + 1)
                        };
                        Row::submenu(format!("{slot_prefix}{}", app.label))
                            .detail(status)
                            .description(format!(
                                "App ID: {:#010X} · Requested slot #{} · Select to Move Page / Up / Down / Hide",
                                app.app_id,
                                app.requested_slot + 1
                            ))
                    })
                    .collect()
            };

            Page::new(PAGE_APPS, "Discovered Phone Apps", rows).key("apps")
        }

        fn build_app_detail_page(&self, app_id: u32) -> Page {
            let st = STATE.lock();
            let hidden = st.config.is_hidden(app_id);
            let page_count = st.page_count.max(1);
            let (page_text, slot_text) = st
                .discovered
                .iter()
                .find(|a| a.app_id == app_id)
                .map(|a| {
                    if a.visible {
                        (
                            format!("Page {}/{}", a.page + 1, page_count),
                            format!("P{} #{}", a.page + 1, a.slot + 1),
                        )
                    } else {
                        (String::from("Hidden"), String::from("Hidden"))
                    }
                })
                .unwrap_or_else(|| (String::from("Unplaced"), String::from("Unplaced")));
            drop(st);

            let name = format_app_name(app_id);
            let rows = vec![
                Row::action("Move to Next Page")
                    .id("detail_next_page")
                    .detail(page_text.clone())
                    .description("Move this app to the next phone page (creates a new page if needed)."),
                Row::action("Move to Previous Page")
                    .id("detail_prev_page")
                    .detail(page_text)
                    .description("Move this app to the previous phone page."),
                Row::action("Move Up (Earlier)")
                    .id("detail_up")
                    .detail(slot_text.clone())
                    .description("Move this app one slot earlier on the phone home screen."),
                Row::action("Move Down (Later)")
                    .id("detail_down")
                    .detail(slot_text.clone())
                    .description("Move this app one slot later on the phone home screen."),
                Row::action("Move to Top (Page 1, #1)")
                    .id("detail_top")
                    .detail(slot_text)
                    .description("Pin this app to the first slot of Page 1."),
                Row::action(if hidden { "Show App" } else { "Hide App" })
                    .id("detail_toggle_hide")
                    .detail(if hidden {
                        "Currently Hidden"
                    } else {
                        "Currently Visible"
                    })
                    .description("Toggle whether this app appears on the phone home screen."),
            ];
            Page::new(PAGE_APP_DETAIL, name, rows).key("app_detail")
        }
    }

    impl MenuHandler for OrganizerMenu {
        fn open(&mut self, _g: &Game<'_>) -> Result<Page> {
            Ok(Page::new(PAGE_MAIN, "Phone App Organizer", self.build_main_rows()).key("main"))
        }

        fn event(&mut self, g: &Game<'_>, menu: &mut Menu, event: Event) -> Result<()> {
            match event {
                Event::Toggled {
                    page: PAGE_MAIN,
                    on,
                    ..
                } => match event.row_id(menu) {
                    Some("auto_relocate") => {
                        let cfg_copy = {
                            let mut st = STATE.lock();
                            st.config.auto_relocate = on;
                            st.config.clone()
                        };
                        save_config(g, &cfg_copy)?;
                        let _ = hooks::trigger_home_refresh();
                        g.notify(if on {
                            "Auto-Relocate Colliding Mod Apps: ON"
                        } else {
                            "Auto-Relocate Colliding Mod Apps: OFF"
                        })?;
                    }
                    Some("swipe_switch") => {
                        let cfg_copy = {
                            let mut st = STATE.lock();
                            st.config.swipe_switch = on;
                            st.config.clone()
                        };
                        save_config(g, &cfg_copy)?;
                        g.notify(if on {
                            "Swipe & LB/RB Page Switch: ON"
                        } else {
                            "Swipe & LB/RB Page Switch: OFF"
                        })?;
                    }
                    Some("page_wrap") => {
                        let cfg_copy = {
                            let mut st = STATE.lock();
                            st.config.page_wrap = on;
                            st.config.clone()
                        };
                        save_config(g, &cfg_copy)?;
                        g.notify(if on {
                            "Wrap Around Pages: ON"
                        } else {
                            "Wrap Around Pages: OFF"
                        })?;
                    }
                    _ => {}
                },
                Event::Changed {
                    page: PAGE_MAIN,
                    value,
                    ..
                } if event.is(menu, "apps_per_page") => {
                    if let Some(idx) = value.as_index() {
                        let per_page = APPS_PER_PAGE_PRESETS
                            .get(idx)
                            .copied()
                            .unwrap_or(DEFAULT_APPS_PER_PAGE);
                        let cfg_copy = {
                            let mut st = STATE.lock();
                            st.config.apps_per_page = per_page;
                            st.active_page = 0;
                            st.config.clone()
                        };
                        save_config(g, &cfg_copy)?;
                        let _ = hooks::trigger_home_refresh();
                        if per_page == 0 {
                            g.notify("Apps Per Page: Off (Single Page)")?;
                        } else {
                            g.notify(&format!("Apps Per Page: {per_page}"))?;
                        }
                        if let Some(p) = menu.page_mut() {
                            p.set_rows(self.build_main_rows());
                        }
                    }
                }
                Event::Selected {
                    page: PAGE_MAIN, ..
                } => match event.row_id(menu) {
                    Some("next_page") => {
                        action_switch_page(g, 1, false)?;
                        if let Some(p) = menu.page_mut() {
                            p.set_rows(self.build_main_rows());
                        }
                    }
                    Some("prev_page") => {
                        action_switch_page(g, -1, false)?;
                        if let Some(p) = menu.page_mut() {
                            p.set_rows(self.build_main_rows());
                        }
                    }
                    Some("focused_next_page") => {
                        action_move_next_page(g, None)?;
                        if let Some(p) = menu.page_mut() {
                            p.set_rows(self.build_main_rows());
                        }
                    }
                    Some("focused_prev_page") => {
                        action_move_prev_page(g, None)?;
                        if let Some(p) = menu.page_mut() {
                            p.set_rows(self.build_main_rows());
                        }
                    }
                    Some("focused_up") => action_move_up(g, None)?,
                    Some("focused_down") => action_move_down(g, None)?,
                    Some("focused_top") => action_move_to_top(g, None)?,
                    Some("focused_hide") => action_toggle_hide(g, None)?,
                    Some("discovered_apps") => {
                        let page = self.build_apps_page();
                        menu.push(page);
                    }
                    Some("reset_order") => {
                        action_reset_order(g)?;
                        if let Some(p) = menu.page_mut() {
                            p.set_rows(self.build_main_rows());
                        }
                    }
                    _ => {}
                },
                Event::Selected {
                    page: PAGE_APPS,
                    row,
                } => {
                    if let Some(app) = self.apps_snapshot.get(row) {
                        self.selected_app_id = app.app_id;
                        let detail_page = self.build_app_detail_page(app.app_id);
                        menu.push(detail_page);
                    }
                }
                Event::Selected {
                    page: PAGE_APP_DETAIL,
                    ..
                } => {
                    let id = self.selected_app_id;
                    match event.row_id(menu) {
                        Some("detail_next_page") => action_move_next_page(g, Some(id))?,
                        Some("detail_prev_page") => action_move_prev_page(g, Some(id))?,
                        Some("detail_up") => action_move_up(g, Some(id))?,
                        Some("detail_down") => action_move_down(g, Some(id))?,
                        Some("detail_top") => action_move_to_top(g, Some(id))?,
                        Some("detail_toggle_hide") => action_toggle_hide(g, Some(id))?,
                        _ => {}
                    }
                    let refreshed_page = self.build_app_detail_page(id);
                    if let Some(p) = menu.page_mut() {
                        p.set_rows(refreshed_page.rows);
                    }
                }
                _ => {}
            }
            Ok(())
        }
    }

    pub fn register(m: &mut Mod) {
        m.author("VIper Community")
            .description("Multi-page GTA VI in-game phone home screen organizer, app hider, and collision auto-relocator")
            .url("https://viper-mods.com");

        // Standardized Mod Menu (auto-assigned F5-F12 in Key Bindings; zero hardcoded F-keys).
        m.mod_menu(OrganizerMenu::new());

        // Rebindable unbound quick actions (bind optionally in Key Bindings).
        m.unbound_action("next_page", |g| action_switch_page(g, 1, false));
        m.unbound_action("prev_page", |g| action_switch_page(g, -1, false));
        m.unbound_action("move_next_page", |g| action_move_next_page(g, None));
        m.unbound_action("move_prev_page", |g| action_move_prev_page(g, None));
        m.unbound_action("move_up", |g| action_move_up(g, None));
        m.unbound_action("move_down", |g| action_move_down(g, None));
        m.unbound_action("toggle_hide", |g| action_toggle_hide(g, None));
        m.unbound_action("reset_order", |g| action_reset_order(g));

        m.on_start(|g| {
            let cfg = load_config(g);
            {
                let mut st = STATE.lock();
                st.config = cfg;
                st.active_page = 0;
            }
            match hooks::install() {
                Ok((count, summary)) => {
                    viper::log!("phone-app-organizer: ready ({count}/3 hooks: {summary})");
                }
                Err(e) => {
                    viper::log!("phone-app-organizer: hook init failed: {e}");
                }
            }
            let mut poller = SwipePoller::new();
            g.every(25, move |g| poller.tick(g));
            Ok(())
        });

        m.on_unload(|_g| {
            hooks::deactivate();
            Ok(())
        });
    }

    viper::register!(register);
}
