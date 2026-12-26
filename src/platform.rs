//! Platform pieces gpui does not provide: AppKit calls on macOS, the
//! freedesktop equivalents on Linux, and Win32 calls on Windows.

use gpui::Window;

/// Starts dragging the window from our custom title bar.
///
/// Call it on the first mouse move after a mouse down in the title bar, like
/// Zed does.
#[cfg(not(target_os = "windows"))]
pub fn start_window_drag(window: &Window) {
    window.start_window_move();
}

/// Windows: nothing to start. The title bar is a drag area for gpui's hit
/// test (`WindowControlArea::Drag`), so the system moves the window itself,
/// as it does for a native title bar.
#[cfg(target_os = "windows")]
pub fn start_window_drag(_window: &Window) {}

/// Tells macOS whether the app looks dark or light, so system-drawn parts
/// (traffic lights, menus, scroll bars, permission sheets) and other apps
/// asking for our appearance match the theme instead of the system setting.
#[cfg(target_os = "macos")]
pub fn set_app_appearance(dark: bool) {
    use std::ffi::CString;

    use objc2::runtime::AnyObject;
    use objc2::{class, msg_send};

    let name = if dark {
        "NSAppearanceNameDarkAqua"
    } else {
        "NSAppearanceNameAqua"
    };
    let Ok(name) = CString::new(name) else {
        return;
    };
    // SAFETY: called on the main thread after AppKit finished launching; all
    // messages are standard AppKit API and null results are checked.
    unsafe {
        let name: *mut AnyObject = msg_send![class!(NSString), stringWithUTF8String: name.as_ptr()];
        let appearance: *mut AnyObject = msg_send![class!(NSAppearance), appearanceNamed: name];
        if appearance.is_null() {
            return;
        }
        let app: *mut AnyObject = msg_send![class!(NSApplication), sharedApplication];
        let _: () = msg_send![app, setAppearance: appearance];
    }
}

#[cfg(not(target_os = "macos"))]
pub fn set_app_appearance(_dark: bool) {}

/// Moves a file to the Trash, so a deleted session can still be restored.
#[cfg(target_os = "macos")]
pub fn move_to_trash(path: &std::path::Path) -> Result<(), String> {
    use std::ffi::CString;
    use std::os::unix::ffi::OsStrExt as _;

    use objc2::runtime::{AnyObject, Bool};
    use objc2::{class, msg_send};

    let path_c = CString::new(path.as_os_str().as_bytes()).map_err(|error| error.to_string())?;
    // SAFETY: standard Foundation calls on the main thread; the out-pointers
    // are valid for the duration of the call and results are checked.
    unsafe {
        let string: *mut AnyObject =
            msg_send![class!(NSString), stringWithUTF8String: path_c.as_ptr()];
        let url: *mut AnyObject = msg_send![class!(NSURL), fileURLWithPath: string];
        let manager: *mut AnyObject = msg_send![class!(NSFileManager), defaultManager];
        let mut error: *mut AnyObject = std::ptr::null_mut();
        let ok: Bool = msg_send![
            manager,
            trashItemAtURL: url,
            resultingItemURL: std::ptr::null_mut::<*mut AnyObject>(),
            error: &mut error
        ];
        if ok.as_bool() {
            return Ok(());
        }
        if error.is_null() {
            return Err(t!("trash-failed"));
        }
        let description: *mut AnyObject = msg_send![error, localizedDescription];
        let utf8: *const std::os::raw::c_char = msg_send![description, UTF8String];
        Err(std::ffi::CStr::from_ptr(utf8)
            .to_string_lossy()
            .into_owned())
    }
}

/// Windows: the Recycle Bin, through the .NET API that knows about it.
#[cfg(target_os = "windows")]
pub fn move_to_trash(path: &std::path::Path) -> Result<(), String> {
    use std::os::windows::process::CommandExt as _;
    use std::process::Command;

    // Pass path through environment variable so quotes/special chars never inject into PowerShell,
    // and dispatch DeleteDirectory vs DeleteFile based on path type.
    let script = if path.is_dir() {
        "Add-Type -AssemblyName Microsoft.VisualBasic; \
         [Microsoft.VisualBasic.FileIO.FileSystem]::DeleteDirectory($env:PI_TRASH_PATH, \
         'OnlyErrorDialogs', 'SendToRecycleBin')"
    } else {
        "Add-Type -AssemblyName Microsoft.VisualBasic; \
         [Microsoft.VisualBasic.FileIO.FileSystem]::DeleteFile($env:PI_TRASH_PATH, \
         'OnlyErrorDialogs', 'SendToRecycleBin')"
    };
    let output = Command::new("powershell")
        .env("PI_TRASH_PATH", path)
        .args(["-NoProfile", "-NonInteractive", "-Command", script])
        .creation_flags(CREATE_NO_WINDOW)
        .output()
        .map_err(|error| error.to_string())?;
    if output.status.success() {
        Ok(())
    } else {
        let message = String::from_utf8_lossy(&output.stderr).trim().to_string();
        Err(if message.is_empty() {
            t!("trash-failed-recycle-bin")
        } else {
            message
        })
    }
}

/// `gio trash` (GLib, on GNOME and most other desktops), then `kioclient`
/// (KDE), then `trash-put` (trash-cli). Never deletes for good: without any of
/// them the file stays where it is.
#[cfg(all(unix, not(target_os = "macos")))]
pub fn move_to_trash(path: &std::path::Path) -> Result<(), String> {
    use std::process::Command;

    let attempts: [(&str, &[&str]); 3] = [
        ("gio", &["trash", "--"]),
        ("kioclient", &["move"]),
        ("trash-put", &["--"]),
    ];
    for (program, args) in attempts {
        let mut command = Command::new(program);
        command.args(args).arg(path);
        if program == "kioclient" {
            command.arg("trash:/");
        }
        match command.output() {
            Ok(output) if output.status.success() => return Ok(()),
            Ok(output) => {
                let message = String::from_utf8_lossy(&output.stderr).trim().to_string();
                return Err(if message.is_empty() {
                    t!("trash-failed")
                } else {
                    message
                });
            }
            Err(_) => continue,
        }
    }
    Err(t!("trash-no-tool"))
}

/// Shows the file in Finder, Explorer or the Linux file manager.
pub fn reveal_in_file_manager(path: &std::path::Path) {
    use std::process::Command;

    let result = if cfg!(target_os = "macos") {
        Command::new("open").arg("-R").arg(path).spawn().map(drop)
    } else if cfg!(target_os = "windows") {
        // `/select,<path>` opens the folder with the file selected; Explorer
        // treats a folder as "open it".
        Command::new("explorer")
            .arg(format!("/select,{}", path.display()))
            .spawn()
            .map(drop)
    } else {
        // The freedesktop FileManager1 interface selects the file (Nautilus,
        // Dolphin, Nemo, Thunar…); otherwise just open its folder.
        let uri = file_uri(path);
        let selected = Command::new("gdbus")
            .args([
                "call",
                "--session",
                "--dest",
                "org.freedesktop.FileManager1",
                "--object-path",
                "/org/freedesktop/FileManager1",
                "--method",
                "org.freedesktop.FileManager1.ShowItems",
            ])
            .arg(format!("['{}']", uri.replace('\'', "%27")))
            .arg("")
            .output()
            .is_ok_and(|output| output.status.success());
        if selected {
            Ok(())
        } else {
            let folder = path.parent().unwrap_or(path);
            Command::new("xdg-open").arg(folder).spawn().map(drop)
        }
    };
    if let Err(error) = result {
        eprintln!("pi-gpui: could not reveal {}: {error}", path.display());
    }
}

/// An external editor discovered on this machine (or configured as a custom path).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ExternalEditorDescriptor {
    pub id: &'static str,
    pub label: &'static str,
    pub path: std::path::PathBuf,
}

/// Probes standard installation locations and `PATH` for known external editors,
/// plus a custom path entry when `custom` points to an existing local file/app.
pub fn installed_external_editors(custom: &str) -> Vec<ExternalEditorDescriptor> {
    let mut found = Vec::new();
    let specs: &[(&str, &str, &[&str], &[&str])] = &[
        (
            "zed",
            "Zed",
            &["/Applications/Zed.app"],
            &["zed", "zeditor"],
        ),
        (
            "cursor",
            "Cursor",
            &["/Applications/Cursor.app"],
            &["cursor"],
        ),
        (
            "vscode",
            "VS Code",
            &["/Applications/Visual Studio Code.app"],
            &["code"],
        ),
        ("trae", "Trae", &["/Applications/Trae.app"], &["trae"]),
        (
            "windsurf",
            "Windsurf",
            &["/Applications/Windsurf.app", "/Applications/Winc.app"],
            &["windsurf", "winc"],
        ),
        (
            "sublime",
            "Sublime Text",
            &["/Applications/Sublime Text.app"],
            &["subl"],
        ),
        ("xcode", "Xcode", &["/Applications/Xcode.app"], &[]),
    ];

    for &(id, label, mac_apps, binaries) in specs {
        let mut resolved = None;
        #[cfg(target_os = "macos")]
        {
            for app in mac_apps {
                let candidate = std::path::PathBuf::from(app);
                if candidate.exists() {
                    resolved = Some(candidate);
                    break;
                }
            }
            if resolved.is_none()
                && let Some(home) = crate::sessions::home_directory()
            {
                for app in mac_apps {
                    if let Some(name) = std::path::Path::new(app).file_name() {
                        let user_app = home.join("Applications").join(name);
                        if user_app.exists() {
                            resolved = Some(user_app);
                            break;
                        }
                    }
                }
            }
        }
        #[cfg(not(target_os = "macos"))]
        let _ = mac_apps;

        if resolved.is_none() {
            for bin in binaries {
                if let Some(path) = crate::pi::find_on_path(bin) {
                    resolved = Some(path);
                    break;
                }
            }
        }
        if let Some(path) = resolved {
            found.push(ExternalEditorDescriptor { id, label, path });
        }
    }

    let trimmed = custom.trim();
    if !trimmed.is_empty()
        && !trimmed.eq_ignore_ascii_case("auto")
        && !found.iter().any(|entry| {
            entry.id.eq_ignore_ascii_case(trimmed) || entry.label.eq_ignore_ascii_case(trimmed)
        })
    {
        let expanded = crate::setups::expand(trimmed);
        if expanded.exists() {
            found.push(ExternalEditorDescriptor {
                id: "custom",
                label: "Custom",
                path: expanded,
            });
        }
    }
    found
}

/// Resolves an external editor preference (`"auto"`, preset id/label, or custom
/// path) against a discovered catalog. Returns `None` to signal OS default.
pub fn resolve_external_editor_in(
    pref: &str,
    catalog: &[ExternalEditorDescriptor],
) -> Option<std::path::PathBuf> {
    let trimmed = pref.trim();
    if trimmed.is_empty() || trimmed.eq_ignore_ascii_case("auto") {
        return catalog
            .iter()
            .find(|entry| entry.id == "zed")
            .map(|entry| entry.path.clone());
    }
    if let Some(entry) = catalog.iter().find(|entry| {
        entry.id.eq_ignore_ascii_case(trimmed) || entry.label.eq_ignore_ascii_case(trimmed)
    }) {
        return Some(entry.path.clone());
    }
    let expanded = crate::setups::expand(trimmed);
    if expanded.exists() {
        return Some(expanded);
    }
    crate::pi::find_on_path(trimmed)
}

/// Opens a file in the configured external editor (or OS default if unset /
/// unavailable). Preserves `zed://ssh/` remote links for `"auto"` and `"zed"`.
pub fn open_in_configured_editor(path: &std::path::Path, pref: &str) {
    use std::process::Command;

    let trimmed = pref.trim();
    if let Some((host, there)) = crate::remote_path::split(path) {
        if trimmed.is_empty()
            || trimmed.eq_ignore_ascii_case("auto")
            || trimmed.eq_ignore_ascii_case("zed")
        {
            let mut link = format!("zed://ssh/{host}");
            push_percent_encoded(&mut link, there.to_string_lossy().as_bytes(), b"/-._~");
            if let Err(error) = open_link(&link) {
                eprintln!("pi-gpui: could not open {link}: {error}");
            }
        }
        return;
    }

    let catalog = installed_external_editors(trimmed);
    let editor = resolve_external_editor_in(trimmed, &catalog);
    let result = match editor {
        Some(editor_path) => {
            #[cfg(target_os = "macos")]
            {
                if editor_path
                    .extension()
                    .is_some_and(|ext| ext.eq_ignore_ascii_case("app"))
                {
                    Command::new("open")
                        .arg("-a")
                        .arg(&editor_path)
                        .arg(path)
                        .spawn()
                        .map(drop)
                } else {
                    Command::new(&editor_path).arg(path).spawn().map(drop)
                }
            }
            #[cfg(not(target_os = "macos"))]
            {
                let mut command = Command::new(&editor_path);
                command.arg(path);
                hide_console(&mut command);
                command.spawn().map(drop)
            }
        }
        None => {
            if cfg!(target_os = "macos") {
                Command::new("open").arg("-t").arg(path).spawn().map(drop)
            } else if cfg!(target_os = "windows") {
                let mut command = Command::new("cmd");
                command.args(["/C", "start", ""]).arg(path);
                hide_console(&mut command);
                command.spawn().map(drop)
            } else {
                Command::new("xdg-open").arg(path).spawn().map(drop)
            }
        }
    };
    if let Err(error) = result {
        eprintln!("pi-gpui: could not open {}: {error}", path.display());
    }
}

/// Opens a file in Zed when it is installed, otherwise in the default editor.
pub fn open_in_editor(path: &std::path::Path) {
    open_in_configured_editor(path, "auto");
}

/// Sends a best-effort non-blocking desktop notification on macOS, Windows, or Linux.
pub fn send_desktop_notification(title: &str, body: &str) {
    let title = title.to_string();
    let body = body.to_string();
    std::thread::spawn(move || {
        use std::process::Command;

        #[cfg(target_os = "macos")]
        {
            // Pass title and body through argv so arbitrary quotes/newlines can never inject script syntax.
            let _ = Command::new("osascript")
                .args([
                    "-e",
                    "on run argv\n  display notification (item 2 of argv) with title (item 1 of argv)\nend run",
                    "--",
                    &title,
                    &body,
                ])
                .status();
        }
        #[cfg(all(unix, not(target_os = "macos")))]
        {
            let _ = Command::new("notify-send")
                .args(["--app-name", "Pi Code", "--", &title, &body])
                .status();
        }
        #[cfg(target_os = "windows")]
        {
            let clean_title = sanitize_notification_text(&title);
            let clean_body = sanitize_notification_text(&body);
            let mut command = Command::new("powershell");
            command
                .env("PI_NOTIFY_TITLE", &clean_title)
                .env("PI_NOTIFY_BODY", &clean_body)
                .args(["-NoProfile", "-NonInteractive", "-Command", windows_toast_script()]);
            hide_console(&mut command);
            let _ = command.status();
        }
    });
}

/// Strips XML 1.0 invalid control characters before sending notification text.
#[cfg(any(test, target_os = "windows"))]
pub(crate) fn sanitize_notification_text(raw: &str) -> String {
    raw.chars()
        .filter(|&c| {
            matches!(c, '\t' | '\n' | '\r') || (!c.is_control() && c != '\u{FFFE}' && c != '\u{FFFF}')
        })
        .collect()
}

/// PowerShell script that reads title/body strictly from environment variables
/// and escapes XML via `SecurityElement::Escape`, preventing PowerShell quote
/// injection (including Unicode smart quotes in PowerShell 5.1).
#[cfg(any(test, target_os = "windows"))]
pub(crate) fn windows_toast_script() -> &'static str {
    "[Windows.UI.Notifications.ToastNotificationManager, Windows.UI.Notifications, ContentType = WindowsRuntime] > $null; \
     $t = [System.Security.SecurityElement]::Escape($env:PI_NOTIFY_TITLE); \
     $b = [System.Security.SecurityElement]::Escape($env:PI_NOTIFY_BODY); \
     $xml = [Windows.Data.Xml.Dom.XmlDocument, Windows.Data.Xml.Dom.XmlDocument, ContentType = WindowsRuntime]::new(); \
     $xml.LoadXml('<toast><visual><binding template=\"ToastText02\"><text id=\"1\">' + $t + '</text><text id=\"2\">' + $b + '</text></binding></visual></toast>'); \
     $toast = [Windows.UI.Notifications.ToastNotification]::new($xml); \
     [Windows.UI.Notifications.ToastNotificationManager]::CreateToastNotifier('Pi Code').Show($toast)"
}

/// Opens OS notification settings when supported (macOS).
#[cfg(target_os = "macos")]
pub fn open_notification_settings() {
    let _ = open_link("x-apple.systempreferences:com.apple.Notifications-Settings.extension");
}

/// Hands a link to the program registered for it.
fn open_link(link: &str) -> std::io::Result<()> {
    use std::process::Command;

    let mut command = if cfg!(target_os = "macos") {
        Command::new("open")
    } else if cfg!(target_os = "windows") {
        let mut command = Command::new("cmd");
        command.args(["/C", "start", ""]);
        hide_console(&mut command);
        command
    } else {
        Command::new("xdg-open")
    };
    command.arg(link).spawn().map(drop)
}

/// `file://` URI with the bytes that need it percent-encoded.
#[cfg(not(target_os = "windows"))]
fn file_uri(path: &std::path::Path) -> String {
    use std::os::unix::ffi::OsStrExt as _;

    let mut uri = String::from("file://");
    push_percent_encoded(&mut uri, path.as_os_str().as_bytes(), b"/-._~");
    uri
}

/// `C:\Users\me\my app` → `file:///C:/Users/me/my%20app`.
#[cfg(target_os = "windows")]
fn file_uri(path: &std::path::Path) -> String {
    let text = path.to_string_lossy();
    // `canonicalize` returns `\\?\C:\…`; the prefix is not part of the path.
    let text = text.strip_prefix(r"\\?\").unwrap_or(&text);
    let text = text.replace('\\', "/");
    if let Some(unc) = text.strip_prefix("//") {
        // `\\server\share\file` → `file://server/share/file`.
        let mut uri = String::from("file://");
        push_percent_encoded(&mut uri, unc.as_bytes(), b"/-._~");
        uri
    } else {
        let mut uri = String::from("file:///");
        push_percent_encoded(&mut uri, text.trim_start_matches('/').as_bytes(), b"/-._~:");
        uri
    }
}

fn push_percent_encoded(uri: &mut String, bytes: &[u8], safe: &[u8]) {
    for &byte in bytes {
        if byte.is_ascii_alphanumeric() || safe.contains(&byte) {
            uri.push(byte as char);
        } else {
            uri.push_str(&format!("%{byte:02X}"));
        }
    }
}

/// Puts text on the clipboard. On Wayland gpui 0.2.2 sets the selection with
/// the last key press serial, which wlroots rejects after a mouse click, so
/// `wl-copy` takes the text when it is installed. It runs off the UI thread;
/// when it is missing or fails, the text goes to the gpui clipboard after all.
pub fn write_clipboard(cx: &mut gpui::App, text: String) {
    #[cfg(all(unix, not(target_os = "macos")))]
    if should_use_wl_copy(std::env::var_os("WAYLAND_DISPLAY").as_deref()) {
        cx.spawn(async move |cx| {
            let (copied, text) = cx
                .background_executor()
                .spawn(async move { (wl_copy(&text), text) })
                .await;
            if !copied {
                cx.update(|cx| cx.write_to_clipboard(gpui::ClipboardItem::new_string(text)))
                    .ok();
            }
        })
        .detach();
        return;
    }
    cx.write_to_clipboard(gpui::ClipboardItem::new_string(text));
}

/// Files copied in Finder (file URLs on the general pasteboard).
#[cfg(target_os = "macos")]
pub fn clipboard_file_paths() -> Vec<std::path::PathBuf> {
    use std::ffi::{CStr, CString};

    use objc2::runtime::{AnyClass, AnyObject, Bool};
    use objc2::{class, msg_send};

    let Ok(key) = CString::new("NSPasteboardURLReadingFileURLsOnlyKey") else {
        return Vec::new();
    };
    let mut paths = Vec::new();
    // SAFETY: standard AppKit/Foundation calls on the main thread; every
    // returned object is checked for null before use.
    unsafe {
        let pasteboard: *mut AnyObject = msg_send![class!(NSPasteboard), generalPasteboard];
        if pasteboard.is_null() {
            return paths;
        }
        let url_class: *const AnyClass = class!(NSURL);
        let classes: *mut AnyObject = msg_send![class!(NSArray), arrayWithObject: url_class];
        let key: *mut AnyObject = msg_send![class!(NSString), stringWithUTF8String: key.as_ptr()];
        let yes: *mut AnyObject = msg_send![class!(NSNumber), numberWithBool: Bool::YES];
        let options: *mut AnyObject =
            msg_send![class!(NSDictionary), dictionaryWithObject: yes, forKey: key];
        let urls: *mut AnyObject =
            msg_send![pasteboard, readObjectsForClasses: classes, options: options];
        if urls.is_null() {
            return paths;
        }
        let count: usize = msg_send![urls, count];
        for index in 0..count {
            let url: *mut AnyObject = msg_send![urls, objectAtIndex: index];
            let path: *mut AnyObject = msg_send![url, path];
            if path.is_null() {
                continue;
            }
            let utf8: *const std::os::raw::c_char = msg_send![path, UTF8String];
            if !utf8.is_null() {
                paths.push(std::path::PathBuf::from(
                    CStr::from_ptr(utf8).to_string_lossy().into_owned(),
                ));
            }
        }
    }
    paths
}

/// Files copied in Explorer (a `CF_HDROP` on the clipboard).
#[cfg(target_os = "windows")]
pub fn clipboard_file_paths() -> Vec<std::path::PathBuf> {
    use windows::Win32::System::DataExchange::{
        CloseClipboard, GetClipboardData, IsClipboardFormatAvailable, OpenClipboard,
    };
    use windows::Win32::System::Ole::CF_HDROP;
    use windows::Win32::UI::Shell::{DragQueryFileW, HDROP};

    // `DragQueryFileW` asks for the count with this index.
    const FILES_COUNT: u32 = 0xFFFF_FFFF;
    let mut paths = Vec::new();
    // SAFETY: standard clipboard API. The clipboard is closed on every path,
    // and the returned handles are only read while it stays open.
    unsafe {
        if OpenClipboard(None).is_err() {
            return paths;
        }
        if IsClipboardFormatAvailable(CF_HDROP.0 as u32).is_ok()
            && let Ok(data) = GetClipboardData(CF_HDROP.0 as u32)
        {
            let hdrop = HDROP(data.0);
            for index in 0..DragQueryFileW(hdrop, FILES_COUNT, None) {
                let length = DragQueryFileW(hdrop, index, None) as usize;
                let mut buffer = vec![0u16; length + 1];
                if DragQueryFileW(hdrop, index, Some(&mut buffer)) == 0 {
                    continue;
                }
                buffer.truncate(length);
                paths.push(std::path::PathBuf::from(String::from_utf16_lossy(&buffer)));
            }
        }
        let _ = CloseClipboard();
    }
    paths
}

/// Files copied in a Linux file manager (`text/uri-list` on the clipboard).
/// Needs `wl-paste` on Wayland or `xclip` on X11.
#[cfg(all(unix, not(target_os = "macos")))]
pub fn clipboard_file_paths() -> Vec<std::path::PathBuf> {
    use std::time::Duration;

    let attempts: [(&str, &str, &[&str]); 2] = [
        ("WAYLAND_DISPLAY", "wl-paste", &["--type", "text/uri-list"]),
        (
            "DISPLAY",
            "xclip",
            &["-selection", "clipboard", "-t", "text/uri-list", "-o"],
        ),
    ];
    for (display_var, program, args) in attempts {
        if std::env::var_os(display_var).is_none_or(|value| value.is_empty()) {
            continue;
        }
        let Some(bytes) = command_stdout(program, args, Duration::from_millis(500)) else {
            continue;
        };
        let paths: Vec<std::path::PathBuf> = parse_uri_list(&bytes)
            .into_iter()
            .filter(|path| std::fs::symlink_metadata(path).is_ok())
            .collect();
        if !paths.is_empty() {
            return paths;
        }
    }
    Vec::new()
}

/// Wayland only; false elsewhere so the gpui clipboard is used.
#[cfg(all(unix, not(target_os = "macos")))]
fn should_use_wl_copy(wayland_display: Option<&std::ffi::OsStr>) -> bool {
    wayland_display.is_some_and(|display| !display.is_empty())
}

/// Copies through `wl-copy` (from `wl-clipboard`) without a shell. Blocks for
/// up to a second, so it runs on a background thread. A missing, failing or
/// stuck tool returns false so the caller falls back to gpui. The type is
/// given because `wl-copy` otherwise guesses it from the content and offers
/// text starting with `%PDF-` only as `application/pdf`.
#[cfg(all(unix, not(target_os = "macos")))]
fn wl_copy(text: &str) -> bool {
    use std::io::Write as _;
    use std::process::{Command, Stdio};
    use std::time::{Duration, Instant};

    const TIMEOUT: Duration = Duration::from_millis(1000);

    let Ok(mut child) = Command::new("wl-copy")
        .args(["--type", "text/plain;charset=utf-8"])
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
    else {
        return false;
    };
    let Some(mut stdin) = child.stdin.take() else {
        let _ = child.kill();
        let _ = child.wait();
        return false;
    };
    std::thread::scope(|scope| {
        let writer = scope.spawn(move || {
            let written = stdin.write_all(text.as_bytes()).is_ok();
            drop(stdin);
            written
        });
        let started = Instant::now();
        loop {
            match child.try_wait() {
                Ok(Some(status)) => {
                    let written = writer.join().unwrap_or(false);
                    return written && status.success();
                }
                Ok(None) if started.elapsed() >= TIMEOUT => {
                    let _ = child.kill();
                    let _ = child.wait();
                    let _ = writer.join();
                    return false;
                }
                Ok(None) => std::thread::sleep(Duration::from_millis(10)),
                Err(_) => {
                    let _ = child.kill();
                    let _ = child.wait();
                    let _ = writer.join();
                    return false;
                }
            }
        }
    })
}

#[cfg(all(unix, not(target_os = "macos")))]
const MAX_URI_LIST_BYTES: usize = 1024 * 1024;

/// Runs `program` with `args` and returns its stdout when it finishes within
/// `timeout` and succeeds. Output larger than `MAX_URI_LIST_BYTES` is dropped.
#[cfg(all(unix, not(target_os = "macos")))]
fn command_stdout(program: &str, args: &[&str], timeout: std::time::Duration) -> Option<Vec<u8>> {
    use std::io::Read as _;
    use std::process::{Command, Stdio};
    use std::time::Instant;

    let mut child = Command::new(program)
        .args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .ok()?;
    let mut stdout = child.stdout.take()?;
    let reader = std::thread::spawn(move || {
        let mut bytes = Vec::new();
        // One byte past the limit tells us the list is too large to be a copy.
        stdout
            .by_ref()
            .take(MAX_URI_LIST_BYTES as u64 + 1)
            .read_to_end(&mut bytes)
            .ok()?;
        (bytes.len() <= MAX_URI_LIST_BYTES).then_some(bytes)
    });

    let started = Instant::now();
    let status = loop {
        match child.try_wait() {
            Ok(Some(status)) => break status,
            Ok(None) if started.elapsed() >= timeout => {
                let _ = child.kill();
                let _ = child.wait();
                let _ = reader.join();
                return None;
            }
            Ok(None) => std::thread::sleep(std::time::Duration::from_millis(20)),
            Err(_) => {
                let _ = child.kill();
                let _ = child.wait();
                let _ = reader.join();
                return None;
            }
        }
    };
    let bytes = reader.join().ok().flatten()?;
    status.success().then_some(bytes)
}

/// The local `file://` paths in a `text/uri-list` clipboard payload, in order
/// and without duplicates. Other URLs and malformed lines are skipped.
#[cfg(all(unix, not(target_os = "macos")))]
fn parse_uri_list(bytes: &[u8]) -> Vec<std::path::PathBuf> {
    use std::collections::HashSet;
    use std::ffi::OsString;
    use std::os::unix::ffi::OsStringExt as _;

    let mut seen = HashSet::new();
    let mut paths = Vec::new();
    for line in bytes.split(|&byte| byte == b'\n') {
        let line = line.strip_suffix(b"\r").unwrap_or(line);
        if line.is_empty() || line.starts_with(b"#") {
            continue;
        }
        let Some(decoded) = parse_file_uri(line) else {
            continue;
        };
        let path = std::path::PathBuf::from(OsString::from_vec(decoded));
        if seen.insert(path.clone()) {
            paths.push(path);
        }
    }
    paths
}

/// `file:///tmp/a%20b` → `/tmp/a b` as raw bytes. Rejects remote hosts,
/// queries, fragments and invalid percent escapes.
#[cfg(all(unix, not(target_os = "macos")))]
fn parse_file_uri(uri: &[u8]) -> Option<Vec<u8>> {
    if !uri.get(..7)?.eq_ignore_ascii_case(b"file://") {
        return None;
    }
    let rest = &uri[7..];
    let slash = rest.iter().position(|&byte| byte == b'/')?;
    let (authority, path) = rest.split_at(slash);
    if !authority.is_empty() && !authority.eq_ignore_ascii_case(b"localhost") {
        return None;
    }
    if path.contains(&b'?') || path.contains(&b'#') {
        return None;
    }

    let mut decoded = Vec::with_capacity(path.len());
    let mut index = 0;
    while index < path.len() {
        if path[index] == b'%' {
            let high = hex_value(*path.get(index + 1)?)?;
            let low = hex_value(*path.get(index + 2)?)?;
            let byte = high << 4 | low;
            // A NUL ends the path in C APIs; drop the line instead.
            if byte == 0 {
                return None;
            }
            decoded.push(byte);
            index += 3;
        } else {
            decoded.push(path[index]);
            index += 1;
        }
    }
    Some(decoded)
}

#[cfg(all(unix, not(target_os = "macos")))]
fn hex_value(byte: u8) -> Option<u8> {
    match byte {
        b'0'..=b'9' => Some(byte - b'0'),
        b'a'..=b'f' => Some(byte - b'a' + 10),
        b'A'..=b'F' => Some(byte - b'A' + 10),
        _ => None,
    }
}

/// A timestamp as the local clock shows it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct LocalTime {
    pub year: i32,
    /// 1–12.
    pub month: u32,
    pub day: u32,
    pub hour: u32,
    pub minute: u32,
    pub second: u32,
}

#[cfg(unix)]
pub fn local_time(ms: i64) -> LocalTime {
    let seconds = (ms / 1000) as libc::time_t;
    // SAFETY: localtime_r only writes into the struct we pass.
    let tm = unsafe {
        let mut tm: libc::tm = std::mem::zeroed();
        libc::localtime_r(&seconds, &mut tm);
        tm
    };
    LocalTime {
        year: 1900 + tm.tm_year,
        month: (tm.tm_mon + 1).clamp(1, 12) as u32,
        day: tm.tm_mday.clamp(1, 31) as u32,
        hour: tm.tm_hour.clamp(0, 23) as u32,
        minute: tm.tm_min.clamp(0, 59) as u32,
        second: tm.tm_sec.clamp(0, 60) as u32,
    }
}

#[cfg(target_os = "windows")]
pub fn local_time(ms: i64) -> LocalTime {
    use windows::Win32::Foundation::{FILETIME, SYSTEMTIME};
    use windows::Win32::System::Time::{FileTimeToSystemTime, SystemTimeToTzSpecificLocalTime};

    // FILETIME counts 100 ns ticks since 1601; Unix time counts seconds since 1970.
    const UNIX_EPOCH_TICKS: i128 = 116_444_736_000_000_000;
    let ticks = (ms.max(0) as i128 * 10_000 + UNIX_EPOCH_TICKS).min(u64::MAX as i128) as u64;
    let file_time = FILETIME {
        dwLowDateTime: ticks as u32,
        dwHighDateTime: (ticks >> 32) as u32,
    };
    let mut utc: SYSTEMTIME = unsafe { std::mem::zeroed() };
    let mut local: SYSTEMTIME = unsafe { std::mem::zeroed() };
    // SAFETY: both calls only write into SYSTEMTIME values we own; passing no
    // time zone means the current one, with its daylight saving rule.
    let converted = unsafe {
        FileTimeToSystemTime(&file_time, &mut utc).is_ok()
            && SystemTimeToTzSpecificLocalTime(None, &utc, &mut local).is_ok()
    };
    if !converted {
        return LocalTime {
            year: 1970,
            month: 1,
            day: 1,
            hour: 0,
            minute: 0,
            second: 0,
        };
    }
    LocalTime {
        year: local.wYear as i32,
        month: local.wMonth as u32,
        day: local.wDay as u32,
        hour: local.wHour as u32,
        minute: local.wMinute as u32,
        second: local.wSecond as u32,
    }
}

#[cfg(target_os = "windows")]
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

/// Keeps a console window from appearing when a GUI app starts a console
/// program. On other systems there is nothing to hide.
pub fn hide_console(command: &mut std::process::Command) {
    #[cfg(target_os = "windows")]
    {
        use std::os::windows::process::CommandExt as _;
        command.creation_flags(CREATE_NO_WINDOW);
    }
    #[cfg(not(target_os = "windows"))]
    {
        let _ = command;
    }
}

/// Stops a child and, on Windows, the processes it started. `cmd /c pi.cmd`
/// leaves node as a grandchild, which a plain `kill` would keep running.
pub fn kill_process_tree(child: &mut std::process::Child) -> std::io::Result<()> {
    #[cfg(target_os = "windows")]
    {
        use std::process::Command;

        let mut command = Command::new("taskkill");
        command.args(["/PID", &child.id().to_string(), "/T", "/F"]);
        hide_console(&mut command);
        if command.status().is_ok_and(|status| status.success()) {
            return Ok(());
        }
    }
    child.kill()
}

/// Asks for one or more folders, or with `files` for files too, with the
/// system open panel.
///
/// gpui builds a new `NSOpenPanel` for every prompt, and building one blocks
/// the main thread while AppKit connects to its out-of-process panel service
/// (about half a second the first time, 150 ms after that). We build the panel
/// once and reuse it, so only the first prompt pays that cost.
///
/// Must not be polled while gpui is mid-update: call it from a spawned task.
#[cfg(target_os = "macos")]
pub async fn pick_paths(
    prompt: String,
    files: bool,
) -> Result<Option<Vec<std::path::PathBuf>>, String> {
    use std::cell::{Cell, RefCell};
    use std::ffi::{CStr, CString};

    use block2::RcBlock;
    use futures::channel::oneshot;
    use objc2::runtime::{AnyObject, Bool};
    use objc2::{class, msg_send};

    thread_local! {
        static PANEL: Cell<*mut AnyObject> = const { Cell::new(std::ptr::null_mut()) };
    }
    const MODAL_RESPONSE_OK: isize = 1;

    let prompt = CString::new(prompt).map_err(|error| error.to_string())?;
    let (done_tx, done_rx) = oneshot::channel::<Option<Vec<std::path::PathBuf>>>();
    // SAFETY: runs on the main thread (gpui's foreground executor). The panel
    // is retained for the life of the app, so the pointer the completion block
    // captures stays valid; all other messages are standard AppKit API.
    unsafe {
        let mut panel = PANEL.with(Cell::get);
        if panel.is_null() {
            panel = msg_send![class!(NSOpenPanel), openPanel];
            if panel.is_null() {
                return Err("NSOpenPanel is unavailable".to_string());
            }
            let _: *mut AnyObject = msg_send![panel, retain];
            PANEL.with(|cell| cell.set(panel));
        }
        let visible: Bool = msg_send![panel, isVisible];
        if visible.as_bool() {
            // Already asking; bring it forward instead of starting a second prompt.
            let _: () = msg_send![panel, makeKeyAndOrderFront: std::ptr::null_mut::<AnyObject>()];
            return Ok(None);
        }
        let _: () = msg_send![panel, setCanChooseDirectories: Bool::YES];
        let _: () = msg_send![panel, setCanChooseFiles: if files { Bool::YES } else { Bool::NO }];
        let _: () = msg_send![panel, setAllowsMultipleSelection: Bool::YES];
        let _: () = msg_send![panel, setCanCreateDirectories: Bool::YES];
        let _: () = msg_send![panel, setResolvesAliases: Bool::NO];
        let prompt: *mut AnyObject =
            msg_send![class!(NSString), stringWithUTF8String: prompt.as_ptr()];
        let _: () = msg_send![panel, setPrompt: prompt];

        let done_tx = RefCell::new(Some(done_tx));
        let block = RcBlock::new(move |response: isize| {
            let mut paths = Vec::new();
            if response == MODAL_RESPONSE_OK {
                let urls: *mut AnyObject = msg_send![panel, URLs];
                let count: usize = if urls.is_null() {
                    0
                } else {
                    msg_send![urls, count]
                };
                for index in 0..count {
                    let url: *mut AnyObject = msg_send![urls, objectAtIndex: index];
                    let path: *mut AnyObject = msg_send![url, path];
                    if path.is_null() {
                        continue;
                    }
                    let utf8: *const std::os::raw::c_char = msg_send![path, UTF8String];
                    if !utf8.is_null() {
                        paths.push(std::path::PathBuf::from(
                            CStr::from_ptr(utf8).to_string_lossy().into_owned(),
                        ));
                    }
                }
            }
            if let Some(done_tx) = done_tx.borrow_mut().take() {
                let _ = done_tx.send((response == MODAL_RESPONSE_OK).then_some(paths));
            }
        });
        let _: () = msg_send![panel, beginWithCompletionHandler: &*block];
    }
    Ok(done_rx.await.unwrap_or(None))
}

pub use pi_gpui_host::sessions::{canonical, without_verbatim_prefix};

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn external_editor_resolution_handles_auto_preset_and_missing_custom_path() {
        let catalog = vec![
            ExternalEditorDescriptor {
                id: "cursor",
                label: "Cursor",
                path: std::path::PathBuf::from("/Applications/Cursor.app"),
            },
            ExternalEditorDescriptor {
                id: "zed",
                label: "Zed",
                path: std::path::PathBuf::from("/Applications/Zed.app"),
            },
        ];

        assert_eq!(
            resolve_external_editor_in("auto", &catalog).as_deref(),
            Some(std::path::Path::new("/Applications/Zed.app"))
        );
        assert_eq!(
            resolve_external_editor_in("cursor", &catalog).as_deref(),
            Some(std::path::Path::new("/Applications/Cursor.app"))
        );
        assert_eq!(
            resolve_external_editor_in("Cursor", &catalog).as_deref(),
            Some(std::path::Path::new("/Applications/Cursor.app"))
        );
        // Non-existent custom path falls back cleanly instead of returning a broken path.
        assert_eq!(
            resolve_external_editor_in("/definitely/missing/editor-bin", &catalog),
            None
        );

        let existing = std::env::temp_dir();
        assert_eq!(
            resolve_external_editor_in(&existing.display().to_string(), &catalog).as_deref(),
            Some(existing.as_path())
        );

        // `installed_external_editors` includes a valid custom path if provided.
        let with_custom = installed_external_editors(&existing.display().to_string());
        assert!(with_custom.iter().any(|e| e.id == "custom" && e.path == existing));
    }

    #[cfg(all(unix, not(target_os = "macos")))]
    #[test]
    fn wl_copy_is_only_tried_on_wayland() {
        assert!(!should_use_wl_copy(None));
        assert!(!should_use_wl_copy(Some(std::ffi::OsStr::new(""))));
        assert!(should_use_wl_copy(Some(std::ffi::OsStr::new("wayland-0"))));
    }

    #[cfg(all(unix, not(target_os = "macos")))]
    #[test]
    fn uri_list_keeps_local_file_paths_in_order() {
        let list = b"# a comment\r\n\r\nfile:///tmp/a%20b.txt\r\n\
                     FILE://localhost/tmp/caf%C3%A9.txt\n\
                     file:///tmp/a%20b.txt\n";
        assert_eq!(
            parse_uri_list(list),
            [
                std::path::PathBuf::from("/tmp/a b.txt"),
                std::path::PathBuf::from("/tmp/caf\u{e9}.txt"),
            ]
        );
    }

    #[cfg(all(unix, not(target_os = "macos")))]
    #[test]
    fn uri_list_keeps_non_utf8_file_names() {
        use std::ffi::OsString;
        use std::os::unix::ffi::OsStringExt as _;

        assert_eq!(
            parse_uri_list(b"file:///tmp/%FF.txt\n"),
            [std::path::PathBuf::from(OsString::from_vec(
                b"/tmp/\xFF.txt".to_vec()
            ))]
        );
    }

    #[cfg(all(unix, not(target_os = "macos")))]
    #[test]
    fn uri_list_dedupes_a_large_list() {
        let mut list = String::new();
        for index in (0..10_000).chain((0..10_000).rev()) {
            list.push_str(&format!("file:///tmp/{index}.txt\n"));
        }
        let paths = parse_uri_list(list.as_bytes());
        assert_eq!(paths.len(), 10_000);
        assert_eq!(paths[0], std::path::PathBuf::from("/tmp/0.txt"));
        assert_eq!(paths[9_999], std::path::PathBuf::from("/tmp/9999.txt"));
    }

    #[cfg(all(unix, not(target_os = "macos")))]
    #[test]
    fn uri_list_skips_remote_malformed_and_non_file_lines() {
        let list = b"\
            file://remote/tmp/a.txt\n\
            https://example.com/a.txt\n\
            file:///tmp/%00.txt\n\
            file:///tmp/%2\n\
            file:///tmp/%GG.txt\n\
            file:///tmp/a?b.txt\n\
            file:///tmp/a#b.txt\n\
            file:relative.txt\n\
            file://\n\
            /tmp/plain.txt\n";
        assert!(parse_uri_list(list).is_empty());
    }

    #[test]
    fn windows_toast_sanitizer_strips_control_chars_and_uses_env_vars() {
        let cleaned = sanitize_notification_text("Proj\x00\x07\x1b ‘Bob’s’\nDone");
        assert_eq!(cleaned, "Proj ‘Bob’s’\nDone");
        let script = windows_toast_script();
        assert!(script.contains("$env:PI_NOTIFY_TITLE"));
        assert!(script.contains("$env:PI_NOTIFY_BODY"));
        assert!(script.contains("SecurityElement]::Escape"));
    }
}
