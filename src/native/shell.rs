//! Windows notification area. Keep all shell and window handles on the UI
//! thread. The subclass only forwards messages, never borrows the renderer.
use super::{EventLoopProxy, HasWindowHandle, RawWindowHandle, Wake, Window, moon};
use std::{
    cell::RefCell,
    collections::hash_map::DefaultHasher,
    hash::{Hash, Hasher},
    ptr::null,
};
use windows_sys::{
    Win32::{
        Foundation::{HWND, LPARAM, LRESULT, POINT, RECT, WPARAM},
        Graphics::Gdi::{GetMonitorInfoW, MONITOR_DEFAULTTONEAREST, MONITORINFO, MonitorFromPoint},
        UI::{Shell::*, WindowsAndMessaging::*},
    },
    core::w,
};

const CALLBACK: u32 = WM_APP + 0x501;
const RESTORE: u32 = WM_APP + 0x502;
const ID: u32 = 1;
const KEY_SELECT: u32 = NIN_SELECT | NINF_KEY;
const SUBCLASS: usize = 0x4c55;
thread_local! {
    static PROXY: RefCell<Option<EventLoopProxy<Wake>>> = const { RefCell::new(None) };
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Command {
    Open,
    Mini,
    Double,
    Settings,
    Context,
    Mute,
    Exit,
    Restart,
}

fn icon_command(l: LPARAM) -> Option<Command> {
    let event = l as u32;
    if event >> 16 != ID {
        return None;
    }
    match event & 0xffff {
        WM_LBUTTONUP | NIN_SELECT | KEY_SELECT | NIN_BALLOONUSERCLICK => Some(Command::Mini),
        WM_LBUTTONDBLCLK => Some(Command::Double),
        WM_CONTEXTMENU => Some(Command::Context),
        _ => None,
    }
}

unsafe extern "system" fn subclass(
    hwnd: HWND,
    msg: u32,
    w: WPARAM,
    l: LPARAM,
    _id: usize,
    restart: usize,
) -> LRESULT {
    let action = if msg == CALLBACK {
        #[cfg(feature = "qa")]
        if l as u32 == ((ID << 16) | NIN_BALLOONSHOW) {
            crate::qa::mark("shell notification shown");
        }
        icon_command(l)
    } else if msg == RESTORE {
        Some(Command::Open)
    } else if msg != 0 && msg as usize == restart {
        Some(Command::Restart)
    } else {
        None
    };
    if let Some(cmd) = action {
        let _ = PROXY.try_with(|proxy| {
            if let Some(tx) = proxy.borrow().as_ref() {
                let _ = tx.send_event(Wake::Shell(cmd));
            }
        });
        return 0;
    }
    // SAFETY: all unhandled messages must continue through the subclass chain.
    unsafe { DefSubclassProc(hwnd, msg, w, l) }
}

fn wide(text: &str) -> Vec<u16> {
    text.encode_utf16().chain([0]).collect()
}

/// Leave space for the terminator. Never truncate inside a surrogate pair.
fn copy_text(buf: &mut [u16], s: &str) {
    let mut pos = 0;
    for ch in s.chars().filter(|c| !c.is_control() || *c == '\n') {
        if pos + ch.len_utf16() >= buf.len() {
            break;
        }
        pos += ch.encode_utf16(&mut buf[pos..]).len();
    }
    buf[pos] = 0;
}

fn handle(window: &Window) -> Option<HWND> {
    if let RawWindowHandle::Win32(raw) = window.window_handle().ok()?.as_raw() {
        Some(raw.hwnd.get() as _)
    } else {
        None
    }
}

/// A second launch of the same installed copy should reveal its hidden window.
/// Different portable copies and test workspaces must stay independent.
pub(super) fn class_name() -> String {
    let mut key = DefaultHasher::new();
    std::env::current_exe().ok().hash(&mut key);
    std::env::var_os("LOCALAPPDATA").hash(&mut key);
    #[cfg(feature = "qa")]
    std::env::var_os("GITLUNEO_QA").hash(&mut key);
    format!("GitLuneo-{:016x}", key.finish())
}

pub(super) fn show_existing() -> bool {
    if std::env::args_os().len() != 1 {
        return false;
    }
    // SAFETY: looking up a top-level window by its null-terminated class name.
    // The posted message carries no data and can only show the main window.
    unsafe {
        let hwnd = FindWindowW(wide(&class_name()).as_ptr(), null());
        if hwnd.is_null() {
            return false;
        }
        let mut pid = 0;
        GetWindowThreadProcessId(hwnd, &mut pid);
        AllowSetForegroundWindow(pid);
        PostMessageW(hwnd, RESTORE, 0, 0) != 0
    }
}

pub(super) fn foreground(window: &Window) {
    if let Some(hwnd) = handle(window) {
        // SAFETY: the target window is owned by this UI thread.
        unsafe {
            SetForegroundWindow(hwnd);
        }
    }
    window.focus_window();
}

pub(super) struct Tray {
    hwnd: HWND,
    installed: bool,
    state: Option<(usize, bool)>,
    icons: [HICON; 2],
}

impl Tray {
    pub fn new(win: &Window, proxy: EventLoopProxy<Wake>) -> Option<Self> {
        let hwnd = handle(win)?;
        // SAFETY: the callback lives for the process. No application pointer
        // is stored in the HWND, and the hook is removed before Window drops.
        unsafe {
            let restart = RegisterWindowMessageW(w!("TaskbarCreated"));
            if SetWindowSubclass(hwnd, Some(subclass), SUBCLASS, restart as usize) == 0 {
                return None;
            }
        }
        PROXY.with(|p| p.replace(Some(proxy)));
        Some(Self {
            hwnd,
            installed: false,
            state: None,
            icons: [std::ptr::null_mut(); 2],
        })
    }

    fn data(&self) -> NOTIFYICONDATAW {
        NOTIFYICONDATAW {
            cbSize: size_of::<NOTIFYICONDATAW>() as u32,
            hWnd: self.hwnd,
            uID: ID,
            ..Default::default()
        }
    }

    pub fn restart(&mut self) {
        // Modify first. If Explorer really lost the icon, sync falls back
        // to registering it again. A repeated broadcast is harmless.
        self.state = None;
    }

    pub fn remove(&mut self) {
        if self.installed {
            // SAFETY: the identity fields refer to this window's icon.
            unsafe {
                Shell_NotifyIconW(NIM_DELETE, &self.data());
            }
            self.installed = false;
        }
        self.state = None;
    }

    pub fn sync(&mut self, unread: usize) -> bool {
        let french = crate::Language::current() == crate::Language::French;
        if self.state == Some((unread, french)) {
            return self.installed;
        }
        self.state = Some((unread, french));
        let mut data = self.data();
        let index = usize::from(unread > 0);
        if self.icons[index].is_null() {
            let image = moon::icon(32, index != 0);
            // SAFETY: image contains the validated icon resource layout built
            // by the app. No LR_SHARED flag, so the handle belongs to Tray.
            self.icons[index] = unsafe {
                CreateIconFromResourceEx(
                    image.as_ptr(),
                    image.len() as u32,
                    1,
                    0x00030000,
                    32,
                    32,
                    LR_DEFAULTCOLOR,
                )
            };
        }
        data.hIcon = self.icons[index];
        if data.hIcon.is_null() {
            self.remove();
            return false;
        }
        data.uFlags = NIF_ICON | NIF_TIP | NIF_MESSAGE | NIF_SHOWTIP;
        data.uCallbackMessage = CALLBACK;
        let tip = if unread == 0 {
            tr!(
                "GitLuneo   Open mini dashboard",
                "GitLuneo   Ouvrir le mini-tableau de bord"
            )
            .to_owned()
        } else if unread == 1 {
            tr!(
                "GitLuneo   1 unread notification",
                "GitLuneo   1 notification non lue"
            )
            .to_owned()
        } else {
            tr_format!(
                "GitLuneo   {unread} unread notifications",
                "GitLuneo   {unread} notifications non lues"
            )
        };
        copy_text(&mut data.szTip, &tip);
        // SAFETY: the icon, callback target and stack-allocated struct are
        // valid for the duration of these synchronous Shell calls.
        unsafe {
            if self.installed && Shell_NotifyIconW(NIM_MODIFY, &data) != 0 {
                return true;
            }
            self.installed = Shell_NotifyIconW(NIM_ADD, &data) != 0;
            if self.installed {
                data.Anonymous.uVersion = NOTIFYICON_VERSION_4;
                if Shell_NotifyIconW(NIM_SETVERSION, &data) == 0 {
                    self.remove();
                }
            }
        }
        self.installed
    }

    pub fn notify(&self, body: &str) -> bool {
        let mut data = self.data();
        data.uFlags = NIF_INFO;
        data.dwInfoFlags = NIIF_INFO | NIIF_RESPECT_QUIET_TIME | NIIF_NOSOUND;
        copy_text(&mut data.szInfoTitle, "GitLuneo");
        copy_text(&mut data.szInfo, body);
        // SAFETY: the message buffers live in data until the call returns.
        self.installed && unsafe { Shell_NotifyIconW(NIM_MODIFY, &data) != 0 }
    }

    pub fn anchor(&self) -> POINT {
        let icon = NOTIFYICONIDENTIFIER {
            cbSize: size_of::<NOTIFYICONIDENTIFIER>() as u32,
            hWnd: self.hwnd,
            uID: ID,
            ..Default::default()
        };
        let mut area = RECT::default();
        // SAFETY: the output rect is writable for the duration of the call.
        if self.installed && unsafe { Shell_NotifyIconGetRect(&icon, &mut area) } >= 0 {
            POINT {
                x: area.left + (area.right - area.left) / 2,
                y: area.top + (area.bottom - area.top) / 2,
            }
        } else {
            cursor()
        }
    }

    pub fn menu(&self, desktop: bool) -> Option<Command> {
        let pt = cursor();
        // SAFETY: we own the menu until DestroyMenu. AppendMenuW copies its
        // strings. TrackPopupMenu returns the selection without a WM_COMMAND.
        let result = unsafe {
            let menu = CreatePopupMenu();
            if menu.is_null() {
                return None;
            }
            for (id, label) in [
                (1, tr!("Open GitLuneo", "Ouvrir GitLuneo")),
                (2, tr!("Mini dashboard", "Mini-tableau de bord")),
                (
                    3,
                    tr!("Notification settings", "Réglages des notifications"),
                ),
                (
                    4,
                    if desktop {
                        tr!("Mute Windows alerts", "Couper les alertes Windows")
                    } else {
                        tr!("Enable Windows alerts", "Activer les alertes Windows")
                    },
                ),
                (0, ""),
                (5, tr!("Quit GitLuneo", "Quitter GitLuneo")),
            ] {
                AppendMenuW(
                    menu,
                    if id == 0 { MF_SEPARATOR } else { MF_STRING },
                    id,
                    wide(label).as_ptr(),
                );
            }
            SetForegroundWindow(self.hwnd);
            let chosen = TrackPopupMenu(
                menu,
                TPM_RETURNCMD | TPM_RIGHTBUTTON | TPM_NONOTIFY | TPM_RIGHTALIGN,
                pt.x,
                pt.y,
                0,
                self.hwnd,
                null(),
            );
            PostMessageW(self.hwnd, WM_NULL, 0, 0);
            DestroyMenu(menu);
            chosen
        };
        match result {
            1 => Some(Command::Open),
            2 => Some(Command::Mini),
            3 => Some(Command::Settings),
            4 => Some(Command::Mute),
            5 => Some(Command::Exit),
            _ => None,
        }
    }
}

impl Drop for Tray {
    fn drop(&mut self) {
        self.remove();
        PROXY.with(|p| p.replace(None));
        // SAFETY: releases only this window's subclass and non-shared icons.
        unsafe {
            RemoveWindowSubclass(self.hwnd, Some(subclass), SUBCLASS);
            for h in self.icons {
                if !h.is_null() {
                    DestroyIcon(h);
                }
            }
        }
    }
}

pub(super) fn cursor() -> POINT {
    let mut p = POINT::default();
    // SAFETY: valid output pointer on the desktop thread.
    unsafe {
        GetCursorPos(&mut p);
    }
    p
}

pub(super) fn work_area(pt: POINT) -> Option<RECT> {
    let mut info = MONITORINFO {
        cbSize: size_of::<MONITORINFO>() as u32,
        ..Default::default()
    };
    // SAFETY: the nearest monitor is queried with a correctly sized buffer.
    (unsafe { GetMonitorInfoW(MonitorFromPoint(pt, MONITOR_DEFAULTTONEAREST), &mut info) } != 0)
        .then_some(info.rcWork)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn version_four_routes_only_our_icon_and_expected_events() {
        let msg = |event: u32| icon_command(((ID << 16) | event) as LPARAM);
        for event in [WM_LBUTTONUP, NIN_SELECT, KEY_SELECT, NIN_BALLOONUSERCLICK] {
            assert_eq!(msg(event), Some(Command::Mini));
        }
        assert_eq!(msg(WM_LBUTTONDBLCLK), Some(Command::Double));
        assert_eq!(msg(WM_CONTEXTMENU), Some(Command::Context));
        assert_eq!(msg(WM_MOUSEMOVE), None);
        assert_eq!(icon_command(WM_CONTEXTMENU as LPARAM), None);
    }
    #[test]
    fn shell_strings_end_at_whole_codepoints() {
        let mut buf = [1; 5];
        copy_text(&mut buf, "é\0星🌙yz");
        assert_eq!(String::from_utf16(&buf[..4]).unwrap(), "é星🌙");
        assert_eq!(buf[4], 0);
        copy_text(&mut buf, "abc🌙");
        assert_eq!(buf[3], 0);
    }
}
