//! The page that renders a template in the Preview panel: Qt WebEngine's
//! `QWebEngineView` in the original.
//!
//! The panel talks to the [`TemplateView`] trait. The implementation the
//! client ships is [`wry`](https://crates.io/crates/wry) (the system web
//! view: WebView2 on Windows, WKWebView on macOS, WebKitGTK on Linux), behind
//! the `webview` cargo feature. Without the feature the panel has no view and
//! says so, exactly as the original does when built without
//! `CASPARCG_HAS_WEBENGINE`.

use std::path::Path;

/// Where templates are previewed: a web view.
pub trait TemplateView {
    /// `load(QUrl::fromLocalFile(path))`.
    fn load_file(&mut self, path: &Path);
    /// `setHtml(QString())`: a blank page, so a template left loaded does not
    /// keep running its timers and animations behind the panel.
    fn clear(&mut self);
    /// `page()->runJavaScript(script)`.
    fn run_script(&mut self, script: &str);
    /// Shows or hides the view.
    fn set_visible(&mut self, visible: bool);
    /// Where the view sits in the window, in egui points.
    fn set_bounds(&mut self, rect: egui::Rect);
    /// `loadFinished(ok)` for each page asked for with `load_file` that
    /// finished since the last call. The blank page of `clear` is not reported.
    fn poll_load_finished(&mut self) -> Vec<bool>;
}

#[cfg(feature = "webview")]
pub use self::wry_view::{unavailable_reason, web_view_version, WryTemplateView};

#[cfg(feature = "webview")]
mod wry_view {
    use super::TemplateView;
    use std::path::Path;
    use std::sync::mpsc;

    /// A wry web view made as a child of the client's window.
    ///
    /// Black behind the page (templates are keyed over black on air), local
    /// files may read local files, as the original sets
    /// `LocalContentCanAccessFileUrls`.
    pub struct WryTemplateView {
        view: wry::WebView,
        finished: mpsc::Receiver<String>,
        wanted: Option<String>,
    }

    /// The system web view's version, such as `WebView2 131.0.2903.70`, or
    /// why there is none.
    pub fn web_view_version() -> Result<String, String> {
        wry::webview_version().map_err(|e| e.to_string())
    }

    /// The end of the Preview panel's no-web-view message after
    /// [`WryTemplateView::new`] failed: on Windows, whether the WebView2
    /// Runtime is missing (the usual case on a Windows 10 machine that never
    /// had Edge updated) or present but would not start.
    pub fn unavailable_reason() -> &'static str {
        if cfg!(windows) && wry::webview_version().is_err() {
            crate::preview::NO_WEBVIEW2_RUNTIME
        } else {
            crate::preview::WEB_VIEW_FAILED
        }
    }

    /// `QWebEngineSettings::ShowScrollBars` off, which wry has no setting
    /// for: a style sheet, put in before the page's own, that hides every
    /// scroll bar (the page, and boxes of the template that scroll their own
    /// content). The page still scrolls; only the bars are gone, as in Qt.
    /// WebKitGTK otherwise draws an overlay bar on a template's crawl box.
    pub(super) const NO_SCROLL_BARS: &str = "(function () {\
        var style = document.createElement('style');\
        style.id = 'casparcg-preview-no-scroll-bars';\
        style.textContent = '::-webkit-scrollbar { display: none !important; } \
            * { scrollbar-width: none !important; }';\
        var root = document.head || document.documentElement;\
        if (root) { root.appendChild(style); return; }\
        new MutationObserver(function (changes, observer) {\
            if (!document.documentElement) return;\
            observer.disconnect();\
            (document.head || document.documentElement).appendChild(style);\
        }).observe(document, { childList: true });\
    })();";

    /// GTK, started on this thread. GTK belongs to the thread that started
    /// it: `gtk::init` panics when another thread did, which happens when
    /// several window tests run in one process (`cargo test` gives each its
    /// own thread). The client has one window thread, so there it never
    /// fails; elsewhere the view is simply unavailable.
    #[cfg(target_os = "linux")]
    fn init_gtk() -> Result<(), String> {
        if gtk::is_initialized() && !gtk::is_initialized_main_thread() {
            return Err("GTK was started on another thread".into());
        }
        gtk::init().map_err(|e| e.to_string())
    }

    impl WryTemplateView {
        /// Make the view inside `window`. On Linux this needs an X11 window
        /// and GTK, which is initialised here.
        ///
        /// `data_folder` is where the web view keeps its profile. WebView2
        /// needs one it can write: by default it uses a folder beside the exe,
        /// which fails when the client is unpacked under Program Files.
        /// Without one the view is incognito and writes nothing.
        pub fn new(
            window: &impl raw_window_handle::HasWindowHandle,
            data_folder: Option<std::path::PathBuf>,
        ) -> Result<Self, String> {
            // No window to sit in (a test's window has no OS window): no
            // web view, and GTK is not started for nothing.
            window.window_handle().map_err(|e| e.to_string())?;
            #[cfg(target_os = "linux")]
            init_gtk()?;

            let (sender, finished) = mpsc::channel();
            // Without a folder the view keeps nothing on disk, as Qt 6's
            // default QWebEngineProfile (off the record) keeps nothing:
            // WebKitGTK's own default profile wrote under
            // ~/.local/share/casparcg-client (mediakeys/v1/salt), outside
            // ~/.CasparCG where the client keeps all its files.
            let incognito = data_folder.is_none();
            let mut context = wry::WebContext::new(data_folder);
            let view = wry::WebViewBuilder::new_with_web_context(&mut context)
                .with_incognito(incognito)
                .with_background_color((0, 0, 0, 255))
                .with_visible(false)
                .with_initialization_script(NO_SCROLL_BARS)
                .with_on_page_load_handler(move |event, url| {
                    if matches!(event, wry::PageLoadEvent::Finished) {
                        let _ = sender.send(url);
                    }
                })
                .build_as_child(window)
                .map_err(|e| e.to_string())?;
            Ok(Self {
                view,
                finished,
                wanted: None,
            })
        }

        /// `page()->runJavaScript(script, callback)`: the script's result, as
        /// JSON text, is handed to `callback` once the page has run it.
        /// Only the template preview parity harness reads results back.
        pub fn run_script_with_result(
            &self,
            script: &str,
            callback: impl Fn(String) + Send + 'static,
        ) {
            let _ = self.view.evaluate_script_with_callback(script, callback);
        }

        /// Run the system web view's event loop once (GTK on Linux; nothing
        /// elsewhere).
        pub fn pump(&self) {
            #[cfg(target_os = "linux")]
            while gtk::events_pending() {
                gtk::main_iteration_do(false);
            }
        }
    }

    impl TemplateView for WryTemplateView {
        fn load_file(&mut self, path: &Path) {
            let url = file_url(path);
            self.wanted = Some(url.clone());
            let _ = self.view.load_url(&url);
        }

        fn clear(&mut self) {
            self.wanted = None;
            let _ = self.view.load_html("");
        }

        fn run_script(&mut self, script: &str) {
            let _ = self.view.evaluate_script(script);
        }

        fn set_visible(&mut self, visible: bool) {
            let _ = self.view.set_visible(visible);
        }

        fn set_bounds(&mut self, rect: egui::Rect) {
            let _ = self.view.set_bounds(wry::Rect {
                position: wry::dpi::LogicalPosition::new(
                    f64::from(rect.left()),
                    f64::from(rect.top()),
                )
                .into(),
                size: wry::dpi::LogicalSize::new(f64::from(rect.width()), f64::from(rect.height()))
                    .into(),
            });
        }

        fn poll_load_finished(&mut self) -> Vec<bool> {
            self.pump();
            let mut out = Vec::new();
            while let Ok(url) = self.finished.try_recv() {
                if self
                    .wanted
                    .as_deref()
                    .is_some_and(|wanted| same_page(wanted, &url))
                {
                    out.push(true);
                }
            }
            out
        }
    }

    /// `QUrl::fromLocalFile`.
    pub(super) fn file_url(path: &Path) -> String {
        let text = path.to_string_lossy().replace('\\', "/");
        let encoded = text
            .split('/')
            .map(|segment| qtcompat::percent::to_percent_encoding_str(segment).replace("%3A", ":"))
            .collect::<Vec<_>>()
            .join("/");
        if encoded.starts_with('/') {
            format!("file://{encoded}")
        } else {
            format!("file:///{encoded}")
        }
    }

    fn same_page(wanted: &str, reported: &str) -> bool {
        let strip = |url: &str| {
            url.split('#')
                .next()
                .unwrap_or(url)
                .trim_end_matches('/')
                .to_ascii_lowercase()
        };
        strip(wanted) == strip(reported)
    }

    #[cfg(test)]
    mod tests {
        use super::*;

        #[test]
        fn local_files_become_file_urls() {
            assert_eq!(
                file_url(Path::new("/srv/templates/lower third.html")),
                "file:///srv/templates/lower%20third.html"
            );
            assert_eq!(
                file_url(Path::new("C:\\caspar\\templates\\a.html")),
                "file:///C:/caspar/templates/a.html"
            );
            assert!(same_page("file:///srv/a.html", "file:///srv/a.html#x"));
            assert!(!same_page("file:///srv/a.html", "about:blank"));
        }
    }
}
