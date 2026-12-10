# Template preview parity: Qt WebEngine vs the system web view

Work item 222. The C++ client previews HTML templates in Qt WebEngine
(Chromium). The Rust client uses the system web view through wry: WebView2
(Chromium) on Windows, WebKit on macOS and Linux. This check runs the same
templates through the same button presses in both and compares what the
templates got and what they drew.

## Result

On all 15 scenarios the **scripts the panel runs, the calls the template
gets (update/play/next/stop with their arguments), their order, and the
template's markup afterwards are identical**. That covers JSON and XML data,
uppercase, all three newline settings, stored data, a template's own
`debugData` (single and double quotes, a file with a byte-order mark and a
byte that is not UTF-8), quotes, backslashes, `</script>`, U+2028/U+2029,
NUL, emoji, `%1`, buttons pressed while the page loads, switching templates
while one loads, and a template that moves to a `#fragment` and reloads
itself. No data encoding or call order fix was needed.

Pictures match within glyph anti-aliasing, except:

| Difference | Status |
|---|---|
| WebKit drew an overlay scroll bar on a template box that scrolls its own content; Qt has `ShowScrollBars` off. | **Fixed**: `WryTemplateView` puts a style sheet that hides scroll bars in each page before the template's own. ![](template-preview/scroll-bars-side.png) |
| WebKit paints a `body` background image or gradient only over the panel's size *before* the fit scales the page down, so at 1920x1080 in the panel it covers the top-left third. The background colour fills everything, as in Qt. Chromium (Qt, WebView2) paints it over the whole page. | **Accepted**, macOS and Linux only; listed in [migrating.md](../user/migrating.md). The fit transform is the C++ client's own script. Changing how the page is scaled would change what Chromium shows too. ![](template-preview/library-grid-side.png) |
| Qt WebEngine with software rendering takes up to about half a second to show the fitted page after it loads, so the page shows unscaled for a moment. | Qt only; the scenarios wait 800 ms before a shot. |
| A template without its own `stop()` gets the browser's `window.stop()` (stop loading) from the Stop button, because the script is `if (window.stop) window.stop()`. | Same in both: kept. |

Typical shots (Qt · Rust · pixels that differ):

![](template-preview/library-webcg-side.png)
![](template-preview/echo-xml-side.png)

## What is compared

- `crates/caspar-preview/tests/template_view/scenarios.txt`: the scenarios
  (template, Library or rundown selection, the item's data options and
  fields, button presses, waits, shots).
- `templates/`: a webcg-framework 2.6.0 lower third (the framework is MIT,
  vendored beside it), a classic global-function template parsing
  `<templateData>` XML or JSON, an echo page that prints exactly what
  `update()` got, a page with no functions, a scaling grid, a crawl box that
  scrolls, a template that navigates itself, a file with a BOM.
- `instrument.js`: run first on each loaded page by both harnesses; wraps the
  template's functions and records every call.
- Qt side, `oracle/template_view/template_view.cpp`: a `QWebEngineView` set up
  as `PreviewWidget::loadTemplate` does, driven by copies of PreviewWidget's
  template functions and `Common/TemplatePreviewData.h` itself.
  PreviewWidget needs the whole client, so its functions are copied;
  `mirror.py` hashes them and `build.sh` refuses to build when the C++ source
  changed.
- Rust side, `examples/template_parity.rs`: the real `PreviewPanel` with a
  `WryTemplateView` in an eframe window.
- `compare.py`: scripts, calls and markup must be equal. A pixel differs
  when it is more than 48 away from everything within one pixel of it in the
  other picture; a shot fails above 0.5 %. Known differences are reported, not
  failed.

`tests/template_view.rs` runs in every `cargo test` with no web view: it
presses every scenario through the panel against a recording view and checks
the scripts against the Qt results in `tests/golden/template_view/`.

## Running it

Linux, with `qt6-webengine-dev`, `libwebkit2gtk-4.1-dev`, Xvfb, ImageMagick
and `python3-pil`:

```sh
oracle/template_view/compare.sh /path/to/casparcg-client
```

It builds both harnesses, runs every scenario under Xvfb, rewrites the golden
files from the Qt results, and leaves side-by-side pictures in
`target/template-parity/report/`. About 40 seconds.

In a container, Qt WebEngine runs as root only with
`QTWEBENGINE_DISABLE_SANDBOX=1`, which `compare.sh` sets.

WebKitGTK draws normally on Xvfb (software rendering, compositing on), as
long as the view's bounds are set again once its window is shown: the panel
does that every frame. A harness that set them once, before the window was
mapped, got a blank view; that was the harness, not the client.
