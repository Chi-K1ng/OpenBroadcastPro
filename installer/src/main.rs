//! Setup for Open Broadcast Pro: installs for this Windows user (no administrator needed),
//! adds shortcuts and an entry in Settings > Apps, and removes it all again.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
#[allow(dead_code)]
#[path = "../../src/theme.rs"]
mod theme;

use egui::*;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use theme::*;

const NAME: &str = "Open Broadcast Pro";
const EXE: &str = "OpenBroadcastPro.exe";
const VERSION: &str = "1.0.0";
const KEY: &str = "Software\\Microsoft\\Windows\\CurrentVersion\\Uninstall\\OpenBroadcastPro";
static PAYLOAD: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/payload.bin"));
const NOTICES: &str = "Open Broadcast Pro 1.0\r\n\r\nMP3 encoding uses LAME (GNU Lesser General Public License 2). Ogg Vorbis encoding uses the aoTuV/Lancer libvorbis (BSD licence). Sound decoding uses Symphonia (MPL 2.0). AAC encoding uses the encoder that comes with Windows. The window is drawn with egui (MIT/Apache 2.0).\r\n\r\nYour library, settings and recordings are kept in %APPDATA%\\Open Broadcast Pro and are not removed by uninstalling unless you ask for it.\r\n";

fn default_dir() -> PathBuf {
    let base = std::env::var("LOCALAPPDATA").map(PathBuf::from).unwrap_or_else(|_| std::env::temp_dir());
    base.join("Programs").join(NAME)
}
fn data_dir() -> PathBuf {
    std::env::var("APPDATA").map(PathBuf::from).unwrap_or_else(|_| std::env::temp_dir()).join(NAME)
}

/// Writes the program files. Shortcuts and the Apps entry are separate so a test can skip them.
fn copy_files(dir: &Path) -> Result<(), String> {
    std::fs::create_dir_all(dir).map_err(|e| format!("Could not create the folder: {e}"))?;
    let n: usize = include_str!(concat!(env!("OUT_DIR"), "/payload.len")).trim().parse().unwrap_or(0);
    let data = miniz_oxide::inflate::decompress_to_vec_with_limit(PAYLOAD, n + 16).map_err(|_| "The setup file is damaged. Please download it again.".to_string())?;
    if data.len() != n {
        return Err("The setup file is damaged. Please download it again.".into());
    }
    let exe = dir.join(EXE);
    let tmp = dir.join(format!("{EXE}.new"));
    std::fs::write(&tmp, &data).map_err(|e| format!("Could not write the program: {e}"))?;
    if let Err(e) = std::fs::rename(&tmp, &exe) {
        let _ = std::fs::remove_file(&tmp);
        return Err(if exe.exists() { format!("{NAME} is running. Close it and try again.") } else { format!("Could not place the program: {e}") });
    }
    let me = std::env::current_exe().map_err(|e| e.to_string())?;
    let un = dir.join("Uninstall.exe");
    if me != un {
        std::fs::copy(&me, &un).map_err(|e| format!("Could not write the uninstaller: {e}"))?;
    }
    std::fs::write(dir.join("Notices.txt"), NOTICES).map_err(|e| e.to_string())?;
    Ok(())
}

#[cfg(windows)]
mod sys {
    use super::*;
    use windows::core::{Interface, HSTRING, PCWSTR};
    use windows::Win32::Foundation::*;
    use windows::Win32::System::Com::*;
    use windows::Win32::System::Registry::*;
    use windows::Win32::UI::Shell::*;

    fn folder(id: &windows::core::GUID) -> Option<PathBuf> {
        unsafe {
            let p = SHGetKnownFolderPath(id, KF_FLAG_DEFAULT, None).ok()?;
            let s = p.to_string().ok();
            CoTaskMemFree(Some(p.0 as *const _));
            s.map(PathBuf::from)
        }
    }
    pub fn shortcut_paths() -> (Option<PathBuf>, Option<PathBuf>) {
        (folder(&FOLDERID_Desktop).map(|d| d.join(format!("{NAME}.lnk"))), folder(&FOLDERID_Programs).map(|d| d.join(format!("{NAME}.lnk"))))
    }
    pub fn shortcut(at: &Path, target: &Path) -> Result<(), String> {
        unsafe {
            let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
            let l: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER).map_err(|e| e.message())?;
            l.SetPath(&HSTRING::from(target.as_os_str())).map_err(|e| e.message())?;
            if let Some(d) = target.parent() {
                l.SetWorkingDirectory(&HSTRING::from(d.as_os_str())).map_err(|e| e.message())?;
            }
            l.SetDescription(&HSTRING::from("Radio automation, live mixing and streaming")).map_err(|e| e.message())?;
            l.SetIconLocation(&HSTRING::from(target.as_os_str()), 0).map_err(|e| e.message())?;
            let f: IPersistFile = l.cast().map_err(|e| e.message())?;
            f.Save(&HSTRING::from(at.as_os_str()), true).map_err(|e| e.message())?;
        }
        Ok(())
    }
    fn set(k: HKEY, name: &str, v: &str) {
        let w: Vec<u16> = v.encode_utf16().chain(Some(0)).collect();
        let b = unsafe { std::slice::from_raw_parts(w.as_ptr() as *const u8, w.len() * 2) };
        unsafe {
            let _ = RegSetValueExW(k, &HSTRING::from(name), 0, REG_SZ, Some(b));
        }
    }
    fn set_n(k: HKEY, name: &str, v: u32) {
        unsafe {
            let _ = RegSetValueExW(k, &HSTRING::from(name), 0, REG_DWORD, Some(&v.to_le_bytes()));
        }
    }
    pub fn register(dir: &Path) -> Result<(), String> {
        let mut k = HKEY::default();
        let r = unsafe { RegCreateKeyExW(HKEY_CURRENT_USER, &HSTRING::from(KEY), 0, PCWSTR::null(), REG_OPTION_NON_VOLATILE, KEY_WRITE, None, &mut k, None) };
        if r != ERROR_SUCCESS {
            return Err("Could not add the program to the Apps list".into());
        }
        let d = dir.display().to_string();
        set(k, "DisplayName", NAME);
        set(k, "DisplayVersion", VERSION);
        set(k, "Publisher", "Open Broadcast Pro");
        set(k, "InstallLocation", &d);
        set(k, "DisplayIcon", &format!("{d}\\{EXE},0"));
        set(k, "UninstallString", &format!("\"{d}\\Uninstall.exe\" --uninstall"));
        set(k, "QuietUninstallString", &format!("\"{d}\\Uninstall.exe\" --uninstall /S"));
        set_n(k, "NoModify", 1);
        set_n(k, "NoRepair", 1);
        let size = std::fs::metadata(dir.join(EXE)).map(|m| m.len() / 1024).unwrap_or(0) as u32;
        set_n(k, "EstimatedSize", size);
        unsafe {
            let _ = RegCloseKey(k);
            SHChangeNotify(SHCNE_ASSOCCHANGED, SHCNF_IDLIST, None, None);
        }
        Ok(())
    }
    pub fn installed() -> Option<PathBuf> {
        unsafe {
            let mut k = HKEY::default();
            if RegOpenKeyExW(HKEY_CURRENT_USER, &HSTRING::from(KEY), 0, KEY_READ, &mut k) != ERROR_SUCCESS {
                return None;
            }
            let mut buf = vec![0u16; 1024];
            let mut len = (buf.len() * 2) as u32;
            let r = RegQueryValueExW(k, &HSTRING::from("InstallLocation"), None, None, Some(buf.as_mut_ptr() as *mut u8), Some(&mut len));
            let _ = RegCloseKey(k);
            if r != ERROR_SUCCESS {
                return None;
            }
            let s = String::from_utf16_lossy(&buf[..(len as usize / 2)]).trim_end_matches('\0').to_string();
            Some(PathBuf::from(s)).filter(|p| p.join(EXE).exists())
        }
    }
    pub fn unregister() {
        unsafe {
            let _ = RegDeleteTreeW(HKEY_CURRENT_USER, &HSTRING::from(KEY));
            SHChangeNotify(SHCNE_ASSOCCHANGED, SHCNF_IDLIST, None, None);
        }
    }
}
#[cfg(not(windows))]
mod sys {
    use super::*;
    pub fn shortcut_paths() -> (Option<PathBuf>, Option<PathBuf>) {
        (None, None)
    }
    pub fn shortcut(_: &Path, _: &Path) -> Result<(), String> {
        Ok(())
    }
    pub fn register(_: &Path) -> Result<(), String> {
        Ok(())
    }
    pub fn installed() -> Option<PathBuf> {
        None
    }
    pub fn unregister() {}
}

#[derive(Clone)]
struct Opts {
    dir: PathBuf,
    desktop: bool,
    menu: bool,
    launch: bool,
    wipe: bool,
}
fn install(o: &Opts, log: &Mutex<Vec<String>>) -> Result<(), String> {
    let say = |s: &str| log.lock().unwrap().push(s.to_string());
    say("Copying the program");
    copy_files(&o.dir)?;
    let exe = o.dir.join(EXE);
    let (desk, menu) = sys::shortcut_paths();
    if let Some(p) = desk {
        if o.desktop {
            say("Adding the desktop shortcut");
            sys::shortcut(&p, &exe)?;
        } else {
            let _ = std::fs::remove_file(p);
        }
    }
    if let (Some(p), true) = (menu, o.menu) {
        say("Adding the Start menu shortcut");
        sys::shortcut(&p, &exe)?;
    }
    say("Adding it to Settings > Apps");
    sys::register(&o.dir)?;
    say("Done");
    Ok(())
}
fn uninstall(o: &Opts, log: &Mutex<Vec<String>>) -> Result<(), String> {
    let say = |s: &str| log.lock().unwrap().push(s.to_string());
    let exe = o.dir.join(EXE);
    if exe.exists() {
        // Renaming fails while the studio is running.
        let probe = o.dir.join(format!("{EXE}.old"));
        std::fs::rename(&exe, &probe).map_err(|_| format!("{NAME} is running. Close it and try again."))?;
        let _ = std::fs::remove_file(&probe);
    }
    say("Removing shortcuts");
    let (a, b) = sys::shortcut_paths();
    for p in [a, b].into_iter().flatten() {
        let _ = std::fs::remove_file(p);
    }
    say("Removing it from Settings > Apps");
    sys::unregister();
    let _ = std::fs::remove_file(o.dir.join("Notices.txt"));
    if o.wipe {
        say("Removing your library and settings");
        let _ = std::fs::remove_dir_all(data_dir());
    }
    // This program is still running from the folder: a short helper removes it afterwards.
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        // Only a folder holding nothing but this program is removed whole.
        let ours = |n: &str| n.eq_ignore_ascii_case(EXE) || n.eq_ignore_ascii_case("Uninstall.exe") || n.ends_with(".new") || n.ends_with(".old");
        let only_ours = std::fs::read_dir(&o.dir).map(|r| r.filter_map(|e| e.ok()).all(|e| ours(&e.file_name().to_string_lossy()))).unwrap_or(false);
        let d = o.dir.display().to_string();
        let gone = if only_ours { format!("rmdir /s /q \"{d}\"") } else { format!("del /f /q \"{d}\\Uninstall.exe\"") };
        let _ = std::process::Command::new("cmd").args(["/C", &format!("ping 127.0.0.1 -n 3 > nul & {gone}")]).creation_flags(0x0800_0000).spawn();
    }
    say("Done");
    Ok(())
}

#[derive(PartialEq, Clone, Copy)]
enum Page {
    Start,
    Busy,
    Done,
    Failed,
}
struct Setup {
    remove: bool,
    o: Opts,
    page: Page,
    log: Arc<Mutex<Vec<String>>>,
    result: Arc<Mutex<Option<Result<(), String>>>>,
    previous: Option<PathBuf>,
    shot: Option<(PathBuf, u32)>,
    spin: f32,
}
impl Setup {
    fn run(&mut self) {
        self.page = Page::Busy;
        let (o, log, res, remove) = (self.o.clone(), self.log.clone(), self.result.clone(), self.remove);
        std::thread::spawn(move || {
            let r = if remove { uninstall(&o, &log) } else { install(&o, &log) };
            *res.lock().unwrap() = Some(r);
        });
    }
}
impl eframe::App for Setup {
    fn update(&mut self, ctx: &Context, _: &mut eframe::Frame) {
        self.spin += ctx.input(|i| i.stable_dt).min(0.1) * 1.5;
        if let Some(r) = self.result.lock().unwrap().take() {
            self.page = if r.is_ok() { Page::Done } else { Page::Failed };
            if let Err(e) = r {
                self.log.lock().unwrap().push(e);
            }
        }
        CentralPanel::default().frame(Frame::NONE.fill(bg())).show(ctx, |ui| {
            let r = ui.max_rect();
            let p = ui.painter().clone();
            let mut y = r.min.y;
            while y < r.max.y {
                p.line_segment([pos2(r.min.x, y), pos2(r.max.x, y)], Stroke::new(1.0_f32, deep()));
                y += 32.0;
            }
            let side = Rect::from_min_size(r.min, vec2(210.0, r.height()));
            p.rect_filled(side, 0.0, deep());
            p.line_segment([side.right_top(), side.right_bottom()], Stroke::new(1.0_f32, a(acc(), 0.5)));
            disc(&p, Rect::from_center_size(pos2(side.center().x, r.min.y + 120.0), vec2(130.0, 130.0)), NAME, self.spin, 0.6);
            p.text(pos2(side.center().x, r.min.y + 210.0), Align2::CENTER_TOP, "Open Broadcast", f(19.0), acc());
            p.text(pos2(side.center().x, r.min.y + 236.0), Align2::CENTER_TOP, "Pro", f(19.0), acc2());
            p.text(pos2(side.center().x, r.max.y - 20.0), Align2::CENTER_BOTTOM, format!("Version {VERSION}"), f(12.0), dim());
            let body = Rect::from_min_max(pos2(side.max.x + 28.0, r.min.y + 26.0), r.max - vec2(26.0, 22.0));
            let mut u = ui.new_child(UiBuilder::new().max_rect(body));
            u.spacing_mut().item_spacing.y = 10.0;
            let title = if self.remove { "Remove Open Broadcast Pro" } else if self.previous.is_some() { "Update Open Broadcast Pro" } else { "Install Open Broadcast Pro" };
            u.label(RichText::new(title).size(22.0).color(text_c()));
            match self.page {
                Page::Start if self.remove => {
                    u.label(RichText::new(format!("This removes the program from\n{}", self.o.dir.display())).color(dim()));
                    u.add_space(8.0);
                    u.checkbox(&mut self.o.wipe, "Also remove my music library, settings and recordings list");
                    u.label(RichText::new("Your music files themselves are never deleted.").small().color(dim()));
                }
                Page::Start => {
                    u.label(RichText::new("Radio automation, live mixing and streaming for Windows 11. It is installed for your account only, so Windows won't ask for an administrator.").color(dim()));
                    u.add_space(6.0);
                    u.label("Install to");
                    u.horizontal(|ui| {
                        let mut t = self.o.dir.display().to_string();
                        if ui.add(TextEdit::singleline(&mut t).desired_width(300.0)).changed() {
                            self.o.dir = PathBuf::from(t);
                        }
                        if ui.button("Browse...").clicked() {
                            if let Some(d) = rfd::FileDialog::new().pick_folder() {
                                self.o.dir = d.join(NAME);
                            }
                        }
                    });
                    u.checkbox(&mut self.o.menu, "Start menu shortcut");
                    u.checkbox(&mut self.o.desktop, "Desktop shortcut");
                    u.checkbox(&mut self.o.launch, "Start the studio when setup is done");
                    if self.previous.is_some() {
                        u.label(RichText::new("Your library and settings are kept.").small().color(green()));
                    }
                }
                Page::Busy | Page::Done | Page::Failed => {
                    for l in self.log.lock().unwrap().iter() {
                        let c = if self.page == Page::Failed { red() } else { text_c() };
                        u.label(RichText::new(format!("•  {l}")).color(c));
                    }
                    if self.page == Page::Busy {
                        u.spinner();
                    }
                    if self.page == Page::Done {
                        u.add_space(6.0);
                        u.label(RichText::new(if self.remove { "Open Broadcast Pro has been removed." } else { "Open Broadcast Pro is ready." }).size(16.0).color(green()));
                    }
                }
            }
            let br = Rect::from_min_size(pos2(body.max.x - 130.0, body.max.y - 36.0), vec2(130.0, 34.0));
            let cr = Rect::from_min_size(pos2(body.max.x - 250.0, body.max.y - 36.0), vec2(110.0, 34.0));
            match self.page {
                Page::Start => {
                    let go = if self.remove { "Remove" } else if self.previous.is_some() { "Update" } else { "Install" };
                    if btn(ui, br, go, 15.0, true, if self.remove { red() } else { green() }).clicked() {
                        self.run();
                    }
                    if btn(ui, cr, "Cancel", 14.0, false, acc()).clicked() {
                        ctx.send_viewport_cmd(ViewportCommand::Close);
                    }
                }
                Page::Busy => {}
                Page::Done | Page::Failed => {
                    if btn(ui, br, if self.page == Page::Done { "Finish" } else { "Close" }, 15.0, true, acc()).clicked() {
                        if self.page == Page::Done && !self.remove && self.o.launch {
                            let _ = std::process::Command::new(self.o.dir.join(EXE)).current_dir(&self.o.dir).spawn();
                        }
                        ctx.send_viewport_cmd(ViewportCommand::Close);
                    }
                    if self.page == Page::Failed && btn(ui, cr, "Try again", 14.0, false, acc()).clicked() {
                        self.log.lock().unwrap().clear();
                        self.page = Page::Start;
                    }
                }
            }
        });
        if let Some((file, n)) = &mut self.shot {
            *n += 1;
            if *n == 60 {
                ctx.send_viewport_cmd(ViewportCommand::Screenshot(Default::default()));
            }
            let img = ctx.input(|i| i.events.iter().find_map(|e| if let Event::Screenshot { image, .. } = e { Some(image.clone()) } else { None }));
            if let Some(im) = img {
                let px: Vec<u8> = im.pixels.iter().flat_map(|p| p.to_array()).collect();
                let _ = write_png(file, im.size[0] as u32, im.size[1] as u32, &px);
                ctx.send_viewport_cmd(ViewportCommand::Close);
            }
        }
        ctx.request_repaint_after(std::time::Duration::from_millis(if self.page == Page::Busy || self.shot.is_some() { 16 } else { 60 }));
    }
}
/// A plain PNG writer for the check picture (keeps the setup program small).
fn write_png(p: &Path, w: u32, h: u32, rgba: &[u8]) -> std::io::Result<()> {
    let raw: Vec<u8> = (0..h as usize).flat_map(|y| std::iter::once(0u8).chain(rgba[y * w as usize * 4..(y + 1) * w as usize * 4].iter().cloned())).collect();
    let crc = |d: &[u8]| {
        let mut c = 0xFFFF_FFFFu32;
        for b in d {
            c ^= *b as u32;
            for _ in 0..8 {
                c = if c & 1 != 0 { 0xEDB8_8320 ^ (c >> 1) } else { c >> 1 };
            }
        }
        !c
    };
    let ad = |d: &[u8]| {
        let (mut a, mut b) = (1u32, 0u32);
        for x in d {
            a = (a + *x as u32) % 65521;
            b = (b + a) % 65521;
        }
        (b << 16) | a
    };
    let mut z = vec![0x78, 0x01];
    z.extend(miniz_oxide::deflate::compress_to_vec(&raw, 6));
    z.extend(ad(&raw).to_be_bytes());
    let mut o = b"\x89PNG\r\n\x1a\n".to_vec();
    let mut chunk = |t: &[u8], d: &[u8]| {
        o.extend((d.len() as u32).to_be_bytes());
        let mut c = t.to_vec();
        c.extend(d);
        o.extend(&c);
        o.extend(crc(&c).to_be_bytes());
    };
    let mut ih = w.to_be_bytes().to_vec();
    ih.extend(h.to_be_bytes());
    ih.extend([8, 6, 0, 0, 0]);
    chunk(b"IHDR", &ih);
    chunk(b"IDAT", &z);
    chunk(b"IEND", &[]);
    std::fs::write(p, o)
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let has = |a: &str| args.iter().any(|x| x.eq_ignore_ascii_case(a));
    let opt = |n: &str| args.iter().position(|a| a == n).and_then(|i| args.get(i + 1)).cloned();
    // Files only, into a given folder: used to check the setup without touching Windows.
    if let Some(d) = opt("--test-install") {
        std::process::exit(match copy_files(Path::new(&d)) {
            Ok(()) => 0,
            Err(e) => {
                eprintln!("{e}");
                1
            }
        });
    }
    let me = std::env::current_exe().unwrap_or_default();
    let remove = has("--uninstall") || me.file_name().map(|n| n.eq_ignore_ascii_case("Uninstall.exe")).unwrap_or(false);
    let previous = sys::installed();
    let dir = if remove { me.parent().map(|p| p.to_path_buf()).unwrap_or_else(default_dir) } else { previous.clone().unwrap_or_else(default_dir) };
    let o = Opts { dir, desktop: true, menu: true, launch: true, wipe: false };
    if has("/S") || has("--silent") {
        let log = Mutex::new(vec![]);
        let r = if remove { uninstall(&o, &log) } else { install(&o, &log) };
        std::process::exit(if r.is_ok() { 0 } else { 1 });
    }
    let shot = opt("--screenshot").map(|f| (PathBuf::from(f), 0));
    let mut vp = ViewportBuilder::default().with_title(if remove { "Remove Open Broadcast Pro" } else { "Open Broadcast Pro Setup" }).with_inner_size([720.0, 430.0]).with_resizable(false).with_maximize_button(false);
    if shot.is_some() {
        vp = vp.with_active(false);
        #[cfg(windows)]
        {
            vp = vp.with_window_level(WindowLevel::AlwaysOnBottom);
        }
    }
    let options = eframe::NativeOptions { viewport: vp, centered: true, ..Default::default() };
    let _ = eframe::run_native(
        "Open Broadcast Pro Setup",
        options,
        Box::new(move |cc| {
            install_fonts(&cc.egui_ctx);
            Ok(Box::new(Setup { remove, o, page: Page::Start, log: Arc::new(Mutex::new(vec![])), result: Arc::new(Mutex::new(None)), previous, shot, spin: 0.0 }))
        }),
    );
}
fn install_fonts(ctx: &Context) {
    theme::install(ctx);
}
