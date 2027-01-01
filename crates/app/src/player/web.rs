//! The WebView2 control. Everything it has to say arrives as an `Event`.

use super::rules::{self, Message};
use anyhow::{Context as _, Result};
use async_channel::Sender;
use gpui_kit::{Bounds, Pixels};
use raw_window_handle::{HandleError, HasWindowHandle, RawWindowHandle, WindowHandle};
use std::{cell::Cell, path::Path};
use webview2_com::{Microsoft::Web::WebView2::Win32::*, *};
use windows_core::{BOOL, HSTRING, Interface as _, PWSTR, w};
use wry::{
    PermissionResponse, WebContext, WebViewBuilder, WebViewBuilderExtWindows as _,
    WebViewExtWindows as _,
    dpi::{LogicalPosition, LogicalSize},
};

const PAGE: &str = include_str!("page.html");

/// What a control is for. One made for something else cannot be reused.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Player { signed_in: bool },
    SignIn,
}

pub enum Event {
    /// From our page, with the number of the load that sent it.
    Page(u64, Message),
    /// The user followed a link out of the player.
    Link(String),
    FullScreen(bool),
    /// YouTube's F key. The page does not stay in full screen: the window does it alone.
    FullScreenKey,
    /// The sign-in is now on this host.
    Host(String),
    /// The sign-in tried to open something that is not its own.
    Refused,
    SignedIn,
    /// The user clicked inside the page.
    GotFocus,
    /// Tab went past the last control of the page, or before the first.
    FocusLeft {
        backwards: bool,
    },
    /// One of the app's own keys, pressed inside the page.
    Key(&'static str),
    Crashed,
}

struct Parent(RawWindowHandle);

impl HasWindowHandle for Parent {
    fn window_handle(&self) -> Result<WindowHandle<'_>, HandleError> {
        // SAFETY: used at once to create a child. If the window is destroyed while
        // that runs, Windows rejects the stale handle.
        Ok(unsafe { WindowHandle::borrow_raw(self.0) })
    }
}

#[link(name = "user32")]
unsafe extern "system" {
    safe fn GetKeyState(key: i32) -> i16;
    safe fn GetAsyncKeyState(key: i32) -> i16;
    fn GetCursorPos(point: *mut [i32; 2]) -> BOOL;
    safe fn SetCursorPos(x: i32, y: i32) -> BOOL;
}

/// Moves the pointer one pixel, for the page to notice it.
pub fn nudge_pointer() {
    let mut point = [0; 2];
    // SAFETY: a POINT is two i32.
    if unsafe { GetCursorPos(&mut point) }.as_bool() {
        let [x, y] = point;
        // To the left there is always room, but for the first column.
        _ = SetCursorPos(if x > 0 { x - 1 } else { x + 1 }, y);
    }
}

/// The app's keys that also work while the page has the keyboard.
fn app_key(key: u32) -> Option<&'static str> {
    const SHIFT: i32 = 0x10;
    const CTRL: i32 = 0x11;
    const ALT: i32 = 0x12;
    let down = |key| GetKeyState(key) < 0;
    if down(SHIFT) || down(ALT) {
        return None;
    }
    match (key, down(CTRL)) {
        (0x1B, false) => Some("escape"),
        (0x74, false) => Some("f5"),
        (0x42, true) => Some("ctrl-b"),
        (0x46, true) => Some("ctrl-f"),
        (0x4E, true) => Some("ctrl-n"),
        (0x52, true) => Some("ctrl-r"),
        _ => None,
    }
}

pub struct Web(wry::WebView);

impl Web {
    /// Runs the message loop while WebView2 starts, which can run other gpui
    /// tasks: never call it with the app borrowed.
    pub fn build(
        parent: RawWindowHandle,
        kind: Kind,
        folder: &Path,
        events: Sender<Event>,
    ) -> Result<Self> {
        let page = folder.join("page");
        std::fs::create_dir_all(&page)?;
        std::fs::write(page.join("index.html"), PAGE)?;

        let mut context = WebContext::new(Some(folder.join("browser")));
        // No address yet: it would load before the profile is ready.
        let view = WebViewBuilder::new_with_web_context(&mut context)
            .with_background_color((0, 0, 0, 255))
            .with_devtools(cfg!(debug_assertions))
            .with_general_autofill_enabled(false)
            .with_browser_accelerator_keys(false)
            .with_default_context_menus(false)
            .with_permission_handler(|_| PermissionResponse::Deny)
            .with_download_started_handler(|_, _| false)
            .build_as_child(&Parent(parent))?;
        let web = Self(view);
        // SAFETY: COM calls on the thread that created the control.
        unsafe {
            web.prepare(kind, &page)?;
            web.listen(kind, events)?;
        }
        Ok(web)
    }

    unsafe fn prepare(&self, kind: Kind, page: &Path) -> Result<()> {
        let view = self.0.webview();
        // Otherwise the embedded player cannot see youtube.com's session.
        let level = if kind == (Kind::Player { signed_in: true }) {
            COREWEBVIEW2_TRACKING_PREVENTION_LEVEL_BASIC
        } else {
            COREWEBVIEW2_TRACKING_PREVENTION_LEVEL_BALANCED
        };
        unsafe {
            view.cast::<ICoreWebView2_13>()
                .and_then(|view| view.Profile())
                .and_then(|profile| profile.cast::<ICoreWebView2Profile3>())
                .and_then(|profile| profile.SetPreferredTrackingPreventionLevel(level))
                .context("tracking prevention")?;
            view.Settings()?
                .SetIsWebMessageEnabled(kind != Kind::SignIn)?;
            if kind != Kind::SignIn {
                view.cast::<ICoreWebView2_3>()?
                    .SetVirtualHostNameToFolderMapping(
                        &HSTRING::from(rules::HOST),
                        &HSTRING::from(page.as_os_str()),
                        COREWEBVIEW2_HOST_RESOURCE_ACCESS_KIND_DENY,
                    )
                    .context("page address")?;
            }
        }
        Ok(())
    }

    unsafe fn listen(&self, kind: Kind, events: Sender<Event>) -> Result<()> {
        let view = self.0.webview();
        let signing_in = kind == Kind::SignIn;
        // Handlers live as long as the control, so their tokens are not needed.
        let mut token = 0;
        let send = move |events: &Sender<Event>, event| {
            events.try_send(event).ok();
        };
        unsafe {
            let sender = events.clone();
            view.add_NavigationStarting(
                &NavigationStartingEventHandler::create(Box::new(move |_, args| {
                    let Some(args) = args else { return Ok(()) };
                    let address = text(|value| args.Uri(value))?;
                    let allowed = if signing_in {
                        rules::can_sign_in(&address)
                    } else {
                        rules::is_ours(&address)
                    };
                    if allowed || address == "about:blank" {
                        return Ok(());
                    }
                    args.SetCancel(true)?;
                    if signing_in {
                        send(&sender, Event::Refused);
                    } else if flag(|value| args.IsUserInitiated(value))?
                        && rules::can_leave(&address)
                    {
                        send(&sender, Event::Link(address));
                    }
                    Ok(())
                })),
                &mut token,
            )?;

            // wry's own handler already keeps the new window from opening.
            let sender = events.clone();
            view.add_NewWindowRequested(
                &NewWindowRequestedEventHandler::create(Box::new(move |_, args| {
                    let Some(args) = args else { return Ok(()) };
                    args.SetHandled(true)?;
                    if signing_in {
                        send(&sender, Event::Refused);
                        return Ok(());
                    }
                    let address = text(|value| args.Uri(value))?;
                    if flag(|value| args.IsUserInitiated(value))? && rules::can_leave(&address) {
                        send(&sender, Event::Link(address));
                    }
                    Ok(())
                })),
                &mut token,
            )?;

            if signing_in {
                let sender = events.clone();
                view.add_SourceChanged(
                    &SourceChangedEventHandler::create(Box::new(move |view, _| {
                        let Some(view) = view else { return Ok(()) };
                        let address = text(|value| view.Source(value))?;
                        send(&sender, Event::Host(rules::host(&address)));
                        Ok(())
                    })),
                    &mut token,
                )?;
                let sender = events.clone();
                view.add_NavigationCompleted(
                    &NavigationCompletedEventHandler::create(Box::new(move |view, args| {
                        let (Some(view), Some(args)) = (view, args) else {
                            return Ok(());
                        };
                        let address = text(|value| view.Source(value))?;
                        if flag(|value| args.IsSuccess(value))? && rules::is_signed_in(&address) {
                            send(&sender, Event::SignedIn);
                        }
                        Ok(())
                    })),
                    &mut token,
                )?;
            } else {
                let sender = events.clone();
                view.add_WebMessageReceived(
                    &WebMessageReceivedEventHandler::create(Box::new(move |_, args| {
                        let Some(args) = args else { return Ok(()) };
                        if !rules::is_ours(&text(|value| args.Source(value))?) {
                            return Ok(());
                        }
                        let message = text(|value| args.TryGetWebMessageAsString(value))?;
                        if let Some((load, message)) = Message::parse(&message) {
                            send(&sender, Event::Page(load, message));
                        }
                        Ok(())
                    })),
                    &mut token,
                )?;
                let sender = events.clone();
                let leaving = Cell::new(false);
                view.add_ContainsFullScreenElementChanged(
                    &ContainsFullScreenElementChangedEventHandler::create(Box::new(
                        move |view, _| {
                            let Some(view) = view else { return Ok(()) };
                            let full = flag(|value| view.ContainsFullScreenElement(value))?;
                            // After its F key, YouTube's controls never hide (or never
                            // show) for as long as its player is in full screen.
                            const F: i32 = 0x46;
                            if full && GetAsyncKeyState(F) != 0 {
                                leaving.set(true);
                                view.ExecuteScript(w!("document.exitFullscreen()"), None)?;
                                send(&sender, Event::FullScreenKey);
                                return Ok(());
                            }
                            if !full && leaving.take() {
                                return Ok(());
                            }
                            send(&sender, Event::FullScreen(full));
                            Ok(())
                        },
                    )),
                    &mut token,
                )?;
            }

            let controller = self.0.controller();
            let sender = events.clone();
            controller.add_GotFocus(
                &FocusChangedEventHandler::create(Box::new(move |_, _| {
                    send(&sender, Event::GotFocus);
                    Ok(())
                })),
                &mut token,
            )?;
            let sender = events.clone();
            controller.add_MoveFocusRequested(
                &MoveFocusRequestedEventHandler::create(Box::new(move |_, args| {
                    let Some(args) = args else { return Ok(()) };
                    let mut reason = COREWEBVIEW2_MOVE_FOCUS_REASON::default();
                    args.Reason(&mut reason)?;
                    args.SetHandled(true)?;
                    let backwards = reason == COREWEBVIEW2_MOVE_FOCUS_REASON_PREVIOUS;
                    send(&sender, Event::FocusLeft { backwards });
                    Ok(())
                })),
                &mut token,
            )?;

            // Keys typed in the page never reach gpui. Google's pages keep theirs.
            if !signing_in {
                let page = view.clone();
                let sender = events.clone();
                controller.add_AcceleratorKeyPressed(
                    &AcceleratorKeyPressedEventHandler::create(Box::new(move |_, args| {
                        let Some(args) = args else { return Ok(()) };
                        let mut kind = COREWEBVIEW2_KEY_EVENT_KIND::default();
                        args.KeyEventKind(&mut kind)?;
                        if kind != COREWEBVIEW2_KEY_EVENT_KIND_KEY_DOWN {
                            return Ok(());
                        }
                        let mut key = 0;
                        args.VirtualKey(&mut key)?;
                        let Some(name) = app_key(key) else {
                            return Ok(());
                        };
                        // There, Escape leaves full screen and nothing else of the app is seen.
                        if flag(|value| page.ContainsFullScreenElement(value))? {
                            return Ok(());
                        }
                        args.SetHandled(true)?;
                        let mut status = COREWEBVIEW2_PHYSICAL_KEY_STATUS::default();
                        args.PhysicalKeyStatus(&mut status)?;
                        // Held down: the Escape that left full screen must not also go back.
                        if !status.WasKeyDown.as_bool() {
                            send(&sender, Event::Key(name));
                        }
                        Ok(())
                    })),
                    &mut token,
                )?;
            }

            view.add_ProcessFailed(
                &ProcessFailedEventHandler::create(Box::new(move |_, args| {
                    let Some(args) = args else { return Ok(()) };
                    let mut kind = COREWEBVIEW2_PROCESS_FAILED_KIND::default();
                    args.ProcessFailedKind(&mut kind)?;
                    // WebView2 restarts its other processes by itself.
                    if matches!(
                        kind,
                        COREWEBVIEW2_PROCESS_FAILED_KIND_BROWSER_PROCESS_EXITED
                            | COREWEBVIEW2_PROCESS_FAILED_KIND_RENDER_PROCESS_EXITED
                            | COREWEBVIEW2_PROCESS_FAILED_KIND_FRAME_RENDER_PROCESS_EXITED
                    ) {
                        send(&events, Event::Crashed);
                    }
                    Ok(())
                })),
                &mut token,
            )?;
        }
        Ok(())
    }

    pub fn load(&self, address: &str) -> Result<()> {
        Ok(self.0.load_url(address)?)
    }

    pub fn pause(&self) {
        self.0.evaluate_script("pause()").ok();
    }

    pub fn leave_full_screen(&self) {
        self.0.evaluate_script("document.exitFullscreen()").ok();
    }

    /// Gives the page the keyboard.
    pub fn focus(&self) {
        self.0.focus().ok();
    }

    /// Gives the keyboard back to the window.
    pub fn release_focus(&self) {
        self.0.focus_parent().ok();
    }

    /// `scale` is the window's. Google's pages have no `zoom`: they get no script.
    pub fn place(&self, bounds: Bounds<Pixels>, scale: f32, zoom: Option<f64>) {
        let (origin, size) = (bounds.origin, bounds.size);
        self.0
            .set_bounds(wry::Rect {
                position: LogicalPosition::new(f64::from(origin.x), f64::from(origin.y)).into(),
                size: LogicalSize::new(f64::from(size.width), f64::from(size.height)).into(),
            })
            .ok();
        if let Some(zoom) = zoom {
            self.0.zoom(zoom).ok();
            // For the page that is already there. The next one has it in its address.
            self.0
                .evaluate_script(&format!("scale = {scale}; fit()"))
                .ok();
        }
    }

    pub fn set_visible(&self, visible: bool) {
        self.0.set_visible(visible).ok();
    }

    /// Lets the page's own pop-ups follow the window.
    pub fn window_moved(&self) {
        // SAFETY: a COM call on the thread that created the control.
        unsafe { self.0.controller().NotifyParentWindowPositionChanged() }.ok();
    }
}

fn text(read: impl FnOnce(*mut PWSTR) -> windows_core::Result<()>) -> windows_core::Result<String> {
    let mut value = PWSTR::null();
    read(&mut value)?;
    Ok(take_pwstr(value))
}

fn flag(read: impl FnOnce(*mut BOOL) -> windows_core::Result<()>) -> windows_core::Result<bool> {
    let mut value = BOOL::default();
    read(&mut value)?;
    Ok(value.as_bool())
}
