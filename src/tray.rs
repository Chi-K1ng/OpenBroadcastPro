//! Windows touches: dark rounded window frame, icon next to the clock, hide and show.
use egui::{Context, IconData};
use std::sync::atomic::{AtomicU8, Ordering::*};

pub enum Cmd {
    Show,
    Exit,
}
static CMD: AtomicU8 = AtomicU8::new(0);
pub fn poll() -> Option<Cmd> {
    match CMD.swap(0, AcqRel) {
        1 => Some(Cmd::Show),
        2 => Some(Cmd::Exit),
        _ => None,
    }
}

/// The studio's own mark: a disc with three signal arcs.
pub fn mark(n: u32) -> Vec<u8> {
    let mut v = vec![];
    for y in 0..n {
        for x in 0..n {
            let (fx, fy) = ((x as f32 + 0.5) / n as f32 * 2.0 - 1.0, (y as f32 + 0.5) / n as f32 * 2.0 - 1.0);
            let d = (fx * fx + fy * fy).sqrt();
            let t = (fx + fy + 2.0) / 4.0;
            let c = [38.0 + (255.0 - 38.0) * t, 222.0 + (62.0 - 222.0) * t, 255.0 + (208.0 - 255.0) * t];
            let aa = 2.4 / n as f32;
            let ring = |r: f32, w: f32| (1.0 - ((d - r).abs() - w) / aa).clamp(0.0, 1.0);
            let arc = fy.abs() < fx.abs() * 0.9;
            let mut k = ring(0.9, 0.045).max(((0.2 - d) / aa).clamp(0.0, 1.0));
            if arc {
                k = k.max(ring(0.42, 0.06)).max(ring(0.65, 0.06));
            }
            let bg = ((0.95 - d) / aa).clamp(0.0, 1.0);
            let base = [7.0, 14.0, 26.0];
            for i in 0..3 {
                v.push((base[i] + (c[i] - base[i]) * k) as u8);
            }
            v.push((bg * 255.0) as u8);
        }
    }
    v
}
pub fn icon_data() -> IconData {
    IconData { rgba: mark(64), width: 64, height: 64 }
}

#[cfg(windows)]
mod win {
    use super::*;
    use raw_window_handle::{HasWindowHandle, RawWindowHandle};
    use tray_icon::menu::{Menu, MenuEvent, MenuItem};
    use tray_icon::{TrayIcon, TrayIconBuilder, TrayIconEvent};
    use windows_sys::Win32::Foundation::HWND;
    use windows_sys::Win32::Graphics::Dwm::DwmSetWindowAttribute;
    use windows_sys::Win32::UI::WindowsAndMessaging::*;

    fn hwnd(cc: &eframe::CreationContext) -> Option<isize> {
        match cc.window_handle().ok()?.as_raw() {
            RawWindowHandle::Win32(h) => Some(h.hwnd.get()),
            _ => None,
        }
    }
    /// Dark title bar, dark caption colour and rounded corners (ignored where not supported).
    pub fn dark_frame(cc: &eframe::CreationContext) {
        if let Some(h) = hwnd(cc) {
            let set = |attr: u32, v: u32| unsafe {
                DwmSetWindowAttribute(h as HWND, attr, &v as *const u32 as *const _, 4);
            };
            set(20, 1); // immersive dark mode
            set(33, 2); // round corners
            set(35, 0x00140B06); // caption colour (BGR)
            set(34, 0x00604020); // border colour
            set(36, 0x00FCE8D6); // title text
        }
    }
    pub struct Tray {
        _icon: TrayIcon,
        hwnd: isize,
    }
    fn show(h: isize) {
        unsafe {
            ShowWindow(h as HWND, SW_SHOW);
            if IsIconic(h as HWND) != 0 {
                ShowWindow(h as HWND, SW_RESTORE);
            }
            SetForegroundWindow(h as HWND);
        }
    }
    impl Tray {
        pub fn new(cc: &eframe::CreationContext) -> Option<Tray> {
            let h = hwnd(cc)?;
            let menu = Menu::new();
            let open = MenuItem::new("Show studio", true, None);
            let exit = MenuItem::new("Exit", true, None);
            menu.append(&open).ok()?;
            menu.append(&exit).ok()?;
            let icon = tray_icon::Icon::from_rgba(mark(32), 32, 32).ok()?;
            let t = TrayIconBuilder::new().with_menu(Box::new(menu)).with_menu_on_left_click(false).with_tooltip("Open Broadcast Pro").with_icon(icon).build().ok()?;
            let ctx: Context = cc.egui_ctx.clone();
            let (oid, eid) = (open.id().clone(), exit.id().clone());
            let c2 = ctx.clone();
            MenuEvent::set_event_handler(Some(move |e: MenuEvent| {
                if e.id == oid {
                    CMD.store(1, Release);
                    show(h);
                } else if e.id == eid {
                    CMD.store(2, Release);
                    show(h);
                }
                c2.request_repaint();
            }));
            TrayIconEvent::set_event_handler(Some(move |e: TrayIconEvent| {
                let hit = matches!(
                    e,
                    TrayIconEvent::Click { button: tray_icon::MouseButton::Left, button_state: tray_icon::MouseButtonState::Up, .. } | TrayIconEvent::DoubleClick { .. }
                );
                if hit {
                    CMD.store(1, Release);
                    show(h);
                    ctx.request_repaint();
                }
            }));
            Some(Tray { _icon: t, hwnd: h })
        }
        pub fn hide(&self) {
            unsafe {
                ShowWindow(self.hwnd as HWND, SW_HIDE);
            }
        }
    }
}
#[cfg(windows)]
pub use win::{dark_frame, Tray};

#[cfg(not(windows))]
pub struct Tray;
#[cfg(not(windows))]
impl Tray {
    pub fn new(_: &eframe::CreationContext) -> Option<Tray> {
        None
    }
    pub fn hide(&self) {}
}
#[cfg(not(windows))]
pub fn dark_frame(_: &eframe::CreationContext) {
    let _: Option<Context> = None;
}
