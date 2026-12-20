//! Phone App Organizer (`viper_phone_app_organizer`) for GTA VI (VIper).
//!
//! Rearranges, hides, and automatically relocates colliding in-game phone home screen
//! app icons so multiple phone-app mods (such as Panda Mart, Vice Hustle, Custom Radio,
//! and VISF) can coexist without overwriting each other's slots.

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

    use viper::menu::{Event, Menu, MenuHandler, Page, Row};
    use viper::{Game, Mod, Result};

    use crate::hooks::{self, STATE};
    use crate::layout::{
        decode_hex_list, encode_hex_list, format_app_name, DiscoveredApp, LayoutConfig,
    };

    const PAGE_MAIN: u32 = 0;
    const PAGE_APPS: u32 = 1;
    const PAGE_APP_DETAIL: u32 = 2;

    const STORE_AUTO_RELOCATE: &str = "auto_relocate";
    const STORE_CUSTOM_ORDER: &str = "custom_order";
    const STORE_HIDDEN_APPS: &str = "hidden_apps";

    /// Loads saved config from `g.settings()` (launcher TOML) and `g.store()` (in-game store).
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

        LayoutConfig {
            auto_relocate,
            custom_order: decode_hex_list(&custom_order_raw),
            hidden_apps: decode_hex_list(&hidden_apps_raw),
        }
    }

    /// Persists the current `LayoutConfig` to both `g.store()` and `g.settings()`.
    fn save_config(g: &Game<'_>, cfg: &LayoutConfig) -> Result<()> {
        let order_str = encode_hex_list(&cfg.custom_order);
        let hidden_str = encode_hex_list(&cfg.hidden_apps);

        let store = g.store();
        store.set(STORE_AUTO_RELOCATE, cfg.auto_relocate)?;
        store.set(STORE_CUSTOM_ORDER, &order_str)?;
        store.set(STORE_HIDDEN_APPS, &hidden_str)?;
        let _ = store.save();

        let settings = g.settings();
        let _ = settings.set(STORE_AUTO_RELOCATE, cfg.auto_relocate);
        let _ = settings.set(STORE_CUSTOM_ORDER, &order_str);
        let _ = settings.set(STORE_HIDDEN_APPS, &hidden_str);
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
            (changed, st.config.clone())
        };
        if changed {
            save_config(g, &cfg_copy)?;
            let refreshed = hooks::trigger_home_refresh();
            let name = format_app_name(target);
            if refreshed {
                g.notify(&format!("Moved {name} to slot #1."))
            } else {
                g.notify(&format!("Moved {name} to slot #1 (reopen phone to apply)."))
            }
        } else {
            g.notify(&format!("{} is already at slot #1.", format_app_name(target)))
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
            st.config.clone()
        };
        save_config(g, &cfg_copy)?;
        let refreshed = hooks::trigger_home_refresh();
        if refreshed {
            g.notify("Phone app order reset to stock.")
        } else {
            g.notify("Phone app order reset to stock (reopen phone to apply).")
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

            let apps_detail = if reloc > 0 {
                format!("{app_count} apps · {reloc} relocated")
            } else {
                format!("{app_count} apps")
            };

            vec![
                Row::toggle("Auto-Relocate Colliding Mod Apps", auto_reloc)
                    .id("auto_relocate")
                    .description("Automatically places colliding or newly installed mod apps (e.g. Panda Mart + Vice Hustle) into free slots instead of overwriting."),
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
                    .description("Moves the currently focused phone app to slot #1."),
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
                        "Browse, reorder, or hide any discovered phone app. Hooks active: {hooks_ok}/3."
                    )),
                Row::action("Reset to Stock Order")
                    .id("reset_order")
                    .description("Clears custom slot ordering and un-hides all apps."),
            ]
        }

        fn build_apps_page(&mut self) -> Page {
            let st = STATE.lock();
            self.apps_snapshot = st.discovered.clone();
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
                            format!("#{} ", app.slot + 1)
                        } else {
                            String::from("[Hidden] ")
                        };
                        let status = if !app.visible {
                            String::from("Hidden")
                        } else if app.relocated {
                            String::from("Visible · Relocated")
                        } else if app.is_custom {
                            String::from("Visible · Mod")
                        } else {
                            String::from("Visible")
                        };
                        Row::submenu(format!("{slot_prefix}{}", app.label))
                            .detail(status)
                            .description(format!(
                                "App ID: {:#010X} · Requested slot #{} · Select to Move Up / Down / Hide",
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
            let slot_text = st
                .discovered
                .iter()
                .find(|a| a.app_id == app_id)
                .map(|a| {
                    if a.visible {
                        format!("Slot #{}", a.slot + 1)
                    } else {
                        String::from("Hidden")
                    }
                })
                .unwrap_or_else(|| String::from("Unplaced"));
            drop(st);

            let name = format_app_name(app_id);
            let rows = vec![
                Row::action("Move Up (Earlier)")
                    .id("detail_up")
                    .detail(slot_text.clone())
                    .description("Move this app one slot earlier on the phone home screen."),
                Row::action("Move Down (Later)")
                    .id("detail_down")
                    .detail(slot_text.clone())
                    .description("Move this app one slot later on the phone home screen."),
                Row::action("Move to Top (Slot #1)")
                    .id("detail_top")
                    .detail(slot_text)
                    .description("Pin this app to the first slot on the phone home screen."),
                Row::action(if hidden { "Show App" } else { "Hide App" })
                    .id("detail_toggle_hide")
                    .detail(if hidden { "Currently Hidden" } else { "Currently Visible" })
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
                Event::Toggled { page: PAGE_MAIN, on, .. }
                    if event.is(menu, "auto_relocate") =>
                {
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
                Event::Selected { page: PAGE_MAIN, .. } => match event.row_id(menu) {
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
                Event::Selected { page: PAGE_APPS, row } => {
                    if let Some(app) = self.apps_snapshot.get(row) {
                        self.selected_app_id = app.app_id;
                        let detail_page = self.build_app_detail_page(app.app_id);
                        menu.push(detail_page);
                    }
                }
                Event::Selected { page: PAGE_APP_DETAIL, .. } => {
                    let id = self.selected_app_id;
                    match event.row_id(menu) {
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
            .description("Rearrange, hide, and auto-relocate GTA VI in-game phone app icons")
            .url("https://viper-mods.com");

        // Standardized Mod Menu (auto-assigned F5-F12 in Key Bindings; zero hardcoded F-keys).
        m.mod_menu(OrganizerMenu::new());

        // Rebindable unbound quick actions (bind optionally in Key Bindings).
        m.unbound_action("move_up", |g| action_move_up(g, None));
        m.unbound_action("move_down", |g| action_move_down(g, None));
        m.unbound_action("toggle_hide", |g| action_toggle_hide(g, None));
        m.unbound_action("reset_order", |g| action_reset_order(g));

        m.on_start(|g| {
            let cfg = load_config(g);
            {
                let mut st = STATE.lock();
                st.config = cfg;
            }
            match hooks::install() {
                Ok((count, summary)) => {
                    viper::log!("phone-app-organizer: ready ({count}/3 hooks: {summary})");
                }
                Err(e) => {
                    viper::log!("phone-app-organizer: hook init failed: {e}");
                }
            }
            Ok(())
        });

        m.on_unload(|_g| {
            hooks::deactivate();
            Ok(())
        });
    }

    viper::register!(register);
}
