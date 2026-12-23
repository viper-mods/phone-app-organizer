# Changelog

## v0.2.0-beta.1

- **Multi-Page Phone Home Screen**: Automatically paginates overflowing phone apps across multiple pages (configurable `Apps Per Page`: `9 (3x3)`, `12 (3x4)`, `6 (3x2)`, `16 (4x4)`, or `Off (Single Page)`) AND lets you intentionally spread apps across pages with per-app page assignments (`app_pages`).
- **In-Game Page Switching & HUD Indicator**: Swipe between pages while on the phone home screen using **LB / RB** (or **Q / E**), **Left / Right** past the first/last app on the page, optional rebindable hotkeys (`next_page`, `prev_page`, `move_next_page`, `move_prev_page`), or the Mod Menu — with a live HUD page indicator (`Phone Page 1/2  [1] 2`).
- **Updated Mod Menu & Launcher UI**: Added page switching rows, Apps Per Page selector, Swipe & Wrap toggles, Move to Next/Previous Page actions, and per-app page assignment editor in `viper_phone_app_organizer.ui.html`.
- **100% Backwards-Compatible**: Existing `v0.1.0` saved layouts (`auto_relocate`, `custom_order`, `hidden_apps`) load seamlessly.

## v0.1.0

- Initial release of Phone App Organizer for GTA VI (`1.0.2.1`) on VIper.
- Signature-verified chained detours for `fwuiUIItemCreatorConversion::OnFullRefresh`, `CreateAndInsertUIItem`, and `UIScriptEventMgr::PushEvent` (`CELLPHONE` focus tracking).
- Automatic deduplication and collision relocation for mod phone apps (Panda Mart, Vice Hustle, Custom Radio, VISF, etc.).
- Interactive VIper Mod Menu with focused-app controls, discovered-app list (Move Up / Move Down / Move to Top / Hide / Show), and Reset to Stock Order.
- Unbound rebindable actions (`move_up`, `move_down`, `toggle_hide`, `reset_order`), persistent storage, and custom Launcher settings UI (`viper_phone_app_organizer.ui.html`).
