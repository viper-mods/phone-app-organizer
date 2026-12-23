# Phone App Organizer (`viper_phone_app_organizer`)

Organize GTA VI in-game phone home screen app icons across **multiple swipeable pages**, hide unused apps, and automatically relocate colliding phone-app mods (such as **Panda Mart**, **Vice Hustle**, **Custom Radio**, and **VISF**) so they work together without overwriting each other's slots.

## Features

- **Multi-Page Home Screen**: Automatically splits overflowing apps across Page 1, Page 2, Page 3... (default `9` apps per page; configurable to `6`, `9`, `12`, `16`, or `Off`) and lets you intentionally move any app onto its own page.
- **Intuitive In-Game Page Switching**: While on the phone home screen, press **LB / RB** (controller) or **Q / E** (keyboard), or press **Left / Right** past the first/last app on the page to swipe pages — with a live HUD page indicator (`Phone Page 1/2  [1] 2`).
- **Automatic Collision Relocation (ON by default)**: Detects when two mods request the same phone home screen slot and automatically relocates colliding or newly added mod apps into free slots.
- **Custom Slot Order & Hide/Show**: Move any stock or mod app earlier, later, to Page 1 slot #1, or to another page, or hide unused stock apps.
- **Chained, Signature-Verified Hooks**: Chains cleanly onto existing detours placed by VISE, Panda Mart, Vice Hustle, or BBC-mods (`OnFullRefresh`, `CreateAndInsertUIItem`, `UIScriptEventMgr::PushEvent`) on build `1.0.2.1`.
- **In-Game Mod Menu & Optional Quick Actions**: Open via the auto-assigned key in the VIper Launcher **Key Bindings** tab, and optionally bind `next_page`, `prev_page`, `move_next_page`, `move_prev_page`, `move_up`, `move_down`, `toggle_hide`, or `reset_order`.
- **Persistent Layout & Launcher UI**: Saves your custom order, per-app page assignments, hidden apps, and multi-page preferences across restarts and exposes them in the Launcher's Installed Mods settings panel.
