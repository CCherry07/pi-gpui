// A release build is a window app: started from Explorer it must not open a
// console next to its window. Debug builds keep the console for their log.
#![cfg_attr(
    all(target_os = "windows", not(debug_assertions)),
    windows_subsystem = "windows"
)]

// First, so that every module after it can use the `t!` macro.
#[macro_use]
mod i18n;

mod app_bridge;
mod attachments;
#[cfg(all(debug_assertions, target_os = "macos"))]
mod automation;
mod chat;
mod diff;
mod dock;
mod drafts;
mod file_tree;
mod file_view;
mod highlight;
mod hub;
mod inspector;
mod jsonl;
mod keys;
mod machine;
mod markdown;
mod open_url;
mod pi;
mod pi_auth;
mod pi_config;
mod pi_updates;
mod place;
mod platform;
mod plugins;
mod pty;
mod release_signature;
mod remote_path;
mod selectable;
mod session_links;
mod session_search;
mod sessions;
mod settings;
mod settings_ui;
mod setups;
#[cfg(not(target_os = "macos"))]
mod single_instance;
mod terminal;
mod text_input;
mod trust;
mod ui;
mod updater;
mod window_frame;
mod worktree;

use std::path::PathBuf;

use futures::StreamExt;

use gpui::{
    App, Bounds, Focusable, KeyBinding, Menu, MenuItem, OsAction, SystemMenuType, TitlebarOptions,
    WindowBounds, WindowOptions, actions, prelude::*, px, size,
};

use crate::hub::HubView;
use crate::ui::Assets;

actions!(
    app,
    [Quit, CheckForUpdates, About, Hide, HideOthers, ShowAll]
);

fn main() {
    #[cfg(target_os = "macos")]
    migrate_data_directory();
    if matches!(std::env::args().nth(1).as_deref(), Some("--version" | "-V")) {
        println!("pi-code {}", env!("CARGO_PKG_VERSION"));
        return;
    }
    // Release tooling: the pi versions this build supports, as JSON.
    if std::env::args().nth(1).as_deref() == Some("--pi-compat") {
        println!("{}", pi::compatibility_json());
        return;
    }
    // Release tooling: licenses of the syntax definitions bundled for code
    // highlighting, appended to THIRD_PARTY_LICENSES.txt.
    if std::env::args().nth(1).as_deref() == Some("--syntax-licenses") {
        print!("{}", two_face::acknowledgement::listing().to_md());
        return;
    }
    // Usage: pi-code [workspace | pi-code://link | pi-gpui://link]. A workspace is
    // added to the sidebar and a new session is opened in it.
    let initial_link = std::env::args()
        .nth(1)
        .filter(|argument| argument.starts_with("pi-code:") || argument.starts_with("pi-gpui:"));
    let initial_workspace = std::env::args_os()
        .nth(1)
        .filter(|_| initial_link.is_none())
        .map(PathBuf::from)
        .map(|path| match platform::canonical(&path) {
            Ok(path) if path.is_dir() => path,
            Ok(path) => {
                eprintln!("pi-code: {} is not a directory", path.display());
                std::process::exit(1);
            }
            Err(error) => {
                eprintln!("pi-code: {}: {error}", path.display());
                std::process::exit(1);
            }
        });

    // pi-gpui:// links (Info.plist registers the scheme). macOS can deliver
    // them before the window exists, so they wait in a channel.
    let (url_sender, mut url_receiver) = futures::channel::mpsc::unbounded::<Vec<String>>();
    #[cfg(not(target_os = "macos"))]
    {
        let message = match (&initial_link, &initial_workspace) {
            (Some(link), _) => link.clone(),
            (None, Some(workspace)) => open_url::workspace_link(workspace),
            (None, None) => single_instance::ACTIVATE.to_string(),
        };
        if single_instance::forward(&message) {
            return;
        }
        let sender = url_sender.clone();
        single_instance::listen(move |message| {
            sender.unbounded_send(vec![message]).ok();
        });
    }
    if let Some(link) = &initial_link {
        url_sender.unbounded_send(vec![link.clone()]).ok();
    }
    let app = gpui_platform::application().with_assets(Assets);
    app.on_open_urls(move |urls| {
        url_sender.unbounded_send(urls).ok();
    });
    app.run(move |cx: &mut App| {
        if let Err(error) = cx.text_system().add_fonts(gpuicn::app::bundled_fonts()) {
            eprintln!("pi-code: could not load bundled Geist fonts: {error}");
        }
        gpuicn::init(cx);
        settings::init(cx);
        drafts::init(cx);
        app_bridge::AppBridge::init(cx);
        // gpui's built-in prompt overlay clips long text instead of wrapping
        // it; macOS and Windows keep their native prompts.
        #[cfg(target_os = "linux")]
        ui::prompt::install(cx);
        rebind_all_keys(cx);
        cx.on_action(|_: &Hide, cx| cx.hide());
        cx.on_action(|_: &HideOthers, cx| cx.hide_other_apps());
        cx.on_action(|_: &ShowAll, cx| cx.unhide_other_apps());
        cx.on_action(|_: &About, cx| {
            cx.open_url("https://github.com/bytesbay/pi-gpui");
        });
        // pi on other machines goes on when the app ends.
        cx.on_app_quit(|_| {
            machine::quitting();
            async {}
        })
        .detach();
        cx.on_action(|_: &Quit, cx| cx.quit());
        cx.on_action(|_: &app_bridge::OpenSettings, cx| {
            app_bridge::AppBridge::open_settings(None, None, cx);
        });
        cx.on_action(|action: &app_bridge::OpenSettingsTab, cx| {
            app_bridge::AppBridge::open_settings(
                Some(action.tab),
                action.focus_key.clone(),
                cx,
            );
        });
        updater::AutoUpdater::init(cx);
        highlight::preload();
        cx.on_action(|_: &CheckForUpdates, cx| {
            updater::AutoUpdater::global(cx).update(cx, |updater, cx| updater.check(true, cx));
        });
        cx.set_menus(app_menus());
        // The menus are in the language of the interface.
        cx.observe_global::<i18n::UserLanguages>(|cx| cx.set_menus(app_menus()))
            .detach();
        cx.on_window_closed(|cx, _| {
            app_bridge::AppBridge::handle_window_closed(cx);
            if cx.windows().is_empty() {
                cx.quit();
            }
        })
        .detach();

        let bounds = Bounds::centered(None, size(px(1180.), px(800.)), cx);
        let options = WindowOptions {
            window_bounds: Some(WindowBounds::Windowed(bounds)),
            // Draw our own title bar; macOS keeps the traffic lights.
            titlebar: Some(TitlebarOptions {
                title: Some("Pi Code".into()),
                appears_transparent: true,
                traffic_light_position: Some(hub::traffic_light_position(settings::Settings::get(
                    cx,
                ))),
            }),
            // Linux: draw the frame ourselves where the compositor allows it
            // (window_frame.rs); app_id matches the .desktop file for the icon.
            window_decorations: (!cfg!(target_os = "macos"))
                .then_some(gpui::WindowDecorations::Client),
            app_id: Some("pi-code".into()),
            ..Default::default()
        };

        cx.spawn(async move |cx| {
            let window = match cx
                .open_window(options, move |window, cx| {
                    cx.new(|cx| HubView::new(initial_workspace.clone(), window, cx))
                })
                .await
            {
                Ok(window) => window,
                Err(error) => {
                    eprintln!("pi-code: failed to open a window: {error:#}");
                    cx.update(|cx| cx.quit());
                    return;
                }
            };
            cx.update(|cx| app_bridge::AppBridge::register_main_window(window, cx));

            // A window driven by automation stays behind the user's work.
            #[cfg(all(debug_assertions, target_os = "macos"))]
            let activate = automation::folder().is_none();
            #[cfg(not(all(debug_assertions, target_os = "macos")))]
            let activate = true;
            let focused = window.update(cx, |view, window, cx| {
                window.focus(&view.focus_handle(cx), cx);
                if activate {
                    cx.activate(true);
                }
            });
            if let Err(error) = focused {
                eprintln!("pi-code: failed to focus the window: {error:#}");
            }
            #[cfg(all(debug_assertions, target_os = "macos"))]
            cx.update(|cx| automation::start(window.into(), cx));

            while let Some(urls) = url_receiver.next().await {
                let opened = window.update(cx, |view, window, cx| {
                    // "activate" (single_instance.rs) only brings the window forward.
                    for url in urls.iter().filter(|url| url.as_str() != "activate") {
                        view.open_url(url, cx);
                    }
                    window.activate_window();
                });
                if opened.is_err() {
                    break;
                }
                cx.update(|cx| cx.activate(true));
            }
        })
        .detach();
    });
}

/// Clears and re-registers all application, module, and plugin keybindings
/// from the latest `Settings::keybindings`, then refreshes OS menu hints.
pub fn rebind_all_keys(cx: &mut App) {
    cx.clear_key_bindings();
    #[cfg(target_os = "linux")]
    ui::prompt::bind_keys(cx);
    text_input::bind_keys(cx);
    chat::bind_keys(cx);
    file_tree::bind_keys(cx);
    file_view::bind_keys(cx);
    diff::bind_keys(cx);
    hub::bind_keys(cx);
    settings_ui::bind_keys(cx);
    cx.bind_keys([
        crate::keys::key_binding("cmd-q", Quit, None, cx),
        crate::keys::key_binding_for(
            "open_settings",
            "cmd-,",
            app_bridge::OpenSettings,
            None,
            cx,
        ),
    ]);
    // Windows users close a window with Alt+F4; the custom title bar does
    // not leave that to the system.
    #[cfg(target_os = "windows")]
    cx.bind_keys([KeyBinding::new("alt-f4", Quit, None)]);
    #[cfg(target_os = "macos")]
    cx.bind_keys([
        KeyBinding::new("cmd-h", Hide, None),
        KeyBinding::new("alt-cmd-h", HideOthers, None),
    ]);
    if let Some(plugins) = cx
        .try_global::<app_bridge::AppBridge>()
        .and_then(|bridge| bridge.runtime.read(cx).plugins.as_ref().and_then(|w| w.upgrade()))
    {
        let plugin_bindings = plugins.read(cx).command_key_bindings(cx);
        cx.bind_keys(plugin_bindings);
    }
    cx.set_menus(app_menus());
}

/// Ensure legacy data migration stays isolated; `pi-code` uses its own
/// Application Support directory so upstream `pi-gpui` remains untouched.
#[cfg(target_os = "macos")]
fn migrate_data_directory() {}

/// The macOS menu bar, laid out like Zed's.
fn app_menus() -> Vec<Menu> {
    use crate::text_input::{Copy, Cut, Paste, Redo, SelectAll, Undo};
    vec![
        Menu {
            name: "Pi Code".into(),
            items: vec![
                MenuItem::action(t!("menu-about"), About),
                MenuItem::action(t!("menu-check-for-updates"), CheckForUpdates),
                MenuItem::separator(),
                MenuItem::action(t!("menu-settings"), app_bridge::OpenSettings),
                MenuItem::separator(),
                MenuItem::os_submenu(t!("menu-services"), SystemMenuType::Services),
                MenuItem::separator(),
                MenuItem::action(t!("menu-hide"), Hide),
                MenuItem::action(t!("menu-hide-others"), HideOthers),
                MenuItem::action(t!("menu-show-all"), ShowAll),
                MenuItem::separator(),
                MenuItem::action(t!("menu-quit"), Quit),
            ],
            disabled: false,
        },
        Menu {
            name: t!("menu-file").into(),
            items: vec![
                MenuItem::action(t!("menu-new-session"), hub::NewChat),
                MenuItem::action(t!("menu-close-session"), hub::CloseChat),
                MenuItem::action(t!("menu-reload-sessions"), hub::ReloadSessions),
                MenuItem::action(t!("menu-reload-all-sessions"), hub::ReloadAllSessions),
                MenuItem::action(t!("menu-add-project"), hub::AddWorkspace),
                MenuItem::separator(),
                MenuItem::action(t!("menu-search-sessions"), hub::SearchSessions),
            ],
            disabled: false,
        },
        Menu {
            name: t!("menu-edit").into(),
            items: vec![
                MenuItem::os_action(t!("menu-undo"), Undo, OsAction::Undo),
                MenuItem::os_action(t!("menu-redo"), Redo, OsAction::Redo),
                MenuItem::separator(),
                MenuItem::os_action(t!("menu-cut"), Cut, OsAction::Cut),
                MenuItem::os_action(t!("menu-copy"), Copy, OsAction::Copy),
                MenuItem::os_action(t!("menu-paste"), Paste, OsAction::Paste),
                MenuItem::os_action(t!("menu-select-all"), SelectAll, OsAction::SelectAll),
                MenuItem::separator(),
                MenuItem::action(t!("menu-find"), chat::FindInSession),
                MenuItem::action(t!("menu-find-next"), chat::FindNext),
                MenuItem::action(t!("menu-find-previous"), chat::FindPrevious),
            ],
            disabled: false,
        },
        Menu {
            name: t!("menu-view").into(),
            items: vec![
                MenuItem::action(t!("menu-left-panel"), hub::ToggleLeftDock),
                MenuItem::action(t!("menu-right-panel"), hub::ToggleRightDock),
                MenuItem::action(t!("menu-files"), hub::ToggleFiles),
                MenuItem::action(t!("menu-changes"), hub::ToggleChanges),
                MenuItem::action(t!("menu-terminal"), hub::ToggleTerminal),
                MenuItem::action(t!("menu-sidecar"), hub::ToggleSidecar),
                MenuItem::separator(),
                MenuItem::action(t!("menu-session-tree"), chat::ToggleTree),
                MenuItem::action(t!("menu-change-model"), chat::ToggleModelPicker),
                MenuItem::action(t!("menu-toggle-details"), hub::ToggleDetails),
                MenuItem::separator(),
                MenuItem::action(t!("menu-bigger-text"), hub::IncreaseTextSize),
                MenuItem::action(t!("menu-smaller-text"), hub::DecreaseTextSize),
                MenuItem::action(t!("menu-default-text-size"), hub::ResetTextSize),
                MenuItem::separator(),
                MenuItem::action(t!("menu-enter-full-screen"), hub::ToggleFullScreen),
            ],
            disabled: false,
        },
        Menu {
            name: t!("menu-window").into(),
            items: vec![
                MenuItem::action(t!("menu-minimize"), hub::Minimize),
                MenuItem::action(t!("menu-zoom"), hub::Zoom),
            ],
            disabled: false,
        },
    ]
}
