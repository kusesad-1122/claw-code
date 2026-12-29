//! Minimal macOS `WKWebView` child subview helper attached to an `eframe` window
//! via `raw_window_handle::HasWindowHandle`, isolating AppKit/WebKit `unsafe` from
//! `#![forbid(unsafe_code)]` crates.

#[cfg(target_os = "macos")]
mod macos {
    use std::ptr::NonNull;
    use std::sync::Arc;

    use block2::RcBlock;
    use objc2::rc::Retained;
    use objc2::runtime::AnyObject;
    use objc2::{MainThreadMarker, MainThreadOnly, sel};
    use objc2_app_kit::{
        NSApplication, NSEvent, NSEventMask, NSEventModifierFlags, NSPasteboard,
        NSPasteboardTypeString, NSView,
    };
    use objc2_core_foundation::{CGPoint, CGRect, CGSize};
    use objc2_foundation::{NSString, NSURL, NSURLRequest};
    use objc2_web_kit::{WKWebView, WKWebViewConfiguration};
    use raw_window_handle::{HasWindowHandle, RawWindowHandle};

    /// Reads plain UTF-8 text directly from macOS `NSPasteboard::generalPasteboard()`.
    #[must_use]
    pub fn clipboard_get_text() -> Option<String> {
        let pb = NSPasteboard::generalPasteboard();
        let ty = unsafe { NSPasteboardTypeString };
        let s = pb.stringForType(ty)?;
        Some(s.to_string().replace("\r\n", "\n"))
    }

    /// Writes plain UTF-8 text directly to macOS `NSPasteboard::generalPasteboard()`.
    pub fn clipboard_set_text(text: &str) {
        let pb = NSPasteboard::generalPasteboard();
        let ty = unsafe { NSPasteboardTypeString };
        let ns = NSString::from_str(text);
        let _ = pb.clearContents();
        let _ = pb.setString_forType(&ns, ty);
    }

    fn key_window_responder_is_webview(mtm: MainThreadMarker) -> bool {
        let app = NSApplication::sharedApplication(mtm);
        let Some(win) = app.keyWindow() else {
            return false;
        };
        let Some(resp) = win.firstResponder() else {
            return false;
        };
        let cls_name = resp.class().name().to_string_lossy();
        cls_name.contains("WK") || cls_name.contains("Web") || cls_name.contains("NSText")
    }

    pub struct PasteShortcutMonitor {
        monitor: Retained<AnyObject>,
    }

    impl PasteShortcutMonitor {
        /// Installs an AppKit local key monitor that:
        /// 1. Routes `Cmd+V/C/X/A/Z/Shift+Z` to the focused `WKWebView` plugin panel via
        ///    `NSApplication::sendAction` (bare `winit` binaries lack an AppKit Edit menu).
        /// 2. Fires `on_paste` on `Cmd+V` (matching both `keyCode == 9` and `'v'`, resilient to
        ///    Chinese IMEs / CapsLock / synthetic voice-dictation paste events) when the `egui`
        ///    canvas is focused.
        pub fn install(on_paste: Arc<dyn Fn() + Send + Sync>) -> Option<Self> {
            let _mtm = MainThreadMarker::new()?;
            let block = RcBlock::new(move |event_ptr: NonNull<NSEvent>| -> *mut NSEvent {
                let ev = unsafe { event_ptr.as_ref() };
                let flags = ev.modifierFlags();
                let has_cmd = flags.contains(NSEventModifierFlags::Command);
                let has_shift = flags.contains(NSEventModifierFlags::Shift);
                let has_ctrl_opt = flags.contains(NSEventModifierFlags::Control)
                    || flags.contains(NSEventModifierFlags::Option);
                if !has_cmd || has_ctrl_opt {
                    return event_ptr.as_ptr();
                }

                let code = ev.keyCode();
                let ch = ev
                    .charactersIgnoringModifiers()
                    .map(|s| s.to_string().to_ascii_lowercase())
                    .unwrap_or_default();

                let is_webview =
                    MainThreadMarker::new().is_some_and(key_window_responder_is_webview);
                if is_webview {
                    if let Some(mtm) = MainThreadMarker::new() {
                        let app = NSApplication::sharedApplication(mtm);
                        let action = if !has_shift && (code == 9 || ch == "v") {
                            Some(sel!(paste:))
                        } else if !has_shift && (code == 8 || ch == "c") {
                            Some(sel!(copy:))
                        } else if !has_shift && (code == 7 || ch == "x") {
                            Some(sel!(cut:))
                        } else if !has_shift && (code == 0 || ch == "a") {
                            Some(sel!(selectAll:))
                        } else if !has_shift && (code == 6 || ch == "z") {
                            Some(sel!(undo:))
                        } else if has_shift && (code == 6 || ch == "z") {
                            Some(sel!(redo:))
                        } else {
                            None
                        };
                        if let Some(sel_act) = action {
                            unsafe {
                                let _ = app.sendAction_to_from(sel_act, None, None);
                            }
                            return std::ptr::null_mut();
                        }
                    }
                    return event_ptr.as_ptr();
                }

                if !has_shift && (code == 9 || ch == "v") {
                    on_paste();
                    return std::ptr::null_mut();
                }
                event_ptr.as_ptr()
            });
            let monitor = unsafe {
                NSEvent::addLocalMonitorForEventsMatchingMask_handler(NSEventMask::KeyDown, &block)
            }?;
            Some(Self { monitor })
        }
    }

    impl Drop for PasteShortcutMonitor {
        fn drop(&mut self) {
            unsafe {
                NSEvent::removeMonitor(&self.monitor);
            }
        }
    }

    pub struct SidecarWebView {
        webview: Retained<WKWebView>,
        parent: Retained<NSView>,
    }

    impl SidecarWebView {
        pub fn new(handle: &impl HasWindowHandle) -> Result<Self, String> {
            let mtm = MainThreadMarker::new()
                .ok_or_else(|| "WKWebView must be created on main thread".to_owned())?;
            let raw = handle
                .window_handle()
                .map_err(|e| format!("window_handle failed: {e}"))?
                .as_raw();
            let RawWindowHandle::AppKit(ak) = raw else {
                return Err("Expected AppKit window handle".to_owned());
            };
            let ns_view_ptr = ak.ns_view.as_ptr().cast::<NSView>();
            // SAFETY: eframe guarantees `ns_view` is a valid live `NSView` on the main thread
            // until after the app is dropped.
            let parent = unsafe { Retained::retain(ns_view_ptr) }
                .ok_or_else(|| "Null AppKit NSView".to_owned())?;

            let cfg = unsafe { WKWebViewConfiguration::new(mtm) };
            let initial = CGRect::new(CGPoint::new(0.0, 0.0), CGSize::new(1.0, 1.0));
            let webview = unsafe {
                WKWebView::initWithFrame_configuration(WKWebView::alloc(mtm), initial, &cfg)
            };
            webview.setHidden(true);
            let as_view: &NSView = &webview;
            parent.addSubview(as_view);

            Ok(Self { webview, parent })
        }

        pub fn load_url(&self, url: &str) {
            let ns = NSString::from_str(url);
            if let Some(nsurl) = NSURL::URLWithString(&ns) {
                let req = NSURLRequest::requestWithURL(&nsurl);
                unsafe {
                    let _ = self.webview.loadRequest(&req);
                }
            }
        }

        pub fn reload(&self) {
            unsafe {
                let _ = self.webview.reload();
            }
        }

        pub fn set_frame(&self, x: f64, y: f64, w: f64, h: f64) {
            let pbounds = self.parent.bounds();
            let ns_y = if self.parent.isFlipped() {
                y
            } else {
                (pbounds.size.height - y - h).max(0.0)
            };
            let rect = CGRect::new(CGPoint::new(x, ns_y), CGSize::new(w.max(1.0), h.max(1.0)));
            let as_view: &NSView = &self.webview;
            as_view.setFrame(rect);
        }

        pub fn set_hidden(&self, hidden: bool) {
            let as_view: &NSView = &self.webview;
            as_view.setHidden(hidden);
        }
    }

    impl Drop for SidecarWebView {
        fn drop(&mut self) {
            let as_view: &NSView = &self.webview;
            as_view.setHidden(true);
            as_view.removeFromSuperview();
        }
    }
}

#[cfg(target_os = "macos")]
pub use macos::{PasteShortcutMonitor, SidecarWebView, clipboard_get_text, clipboard_set_text};

#[cfg(not(target_os = "macos"))]
#[must_use]
pub fn clipboard_get_text() -> Option<String> {
    None
}

#[cfg(not(target_os = "macos"))]
pub fn clipboard_set_text(_text: &str) {}

#[cfg(not(target_os = "macos"))]
pub struct PasteShortcutMonitor;

#[cfg(not(target_os = "macos"))]
impl PasteShortcutMonitor {
    pub fn install(_on_paste: std::sync::Arc<dyn Fn() + Send + Sync>) -> Option<Self> {
        None
    }
}

#[cfg(not(target_os = "macos"))]
pub struct SidecarWebView;

#[cfg(not(target_os = "macos"))]
impl SidecarWebView {
    pub fn new(_handle: &impl raw_window_handle::HasWindowHandle) -> Result<Self, String> {
        Err("SidecarWebView is only supported on macOS".to_owned())
    }
    pub fn load_url(&self, _url: &str) {}
    pub fn reload(&self) {}
    pub fn set_frame(&self, _x: f64, _y: f64, _w: f64, _h: f64) {}
    pub fn set_hidden(&self, _hidden: bool) {}
}
