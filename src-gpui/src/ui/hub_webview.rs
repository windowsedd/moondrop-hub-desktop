use std::borrow::Cow;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{mpsc, Arc};
use std::time::Duration;

use gpui_kit::{
    div, px, rgb, AppContext as _, Context, Entity, IntoElement, ParentElement as _, Render,
    Styled, Window,
};
use gpui_webview::WebView;
use http::{header, Request, Response, StatusCode};
use include_dir::{include_dir, Dir};
use serde::Deserialize;
use serde_json::Value;

use crate::state::AppBackend;

use super::palette;

/// All dumped `hub.moondroplab.com` frontend assets (HTML, JS, CSS, PNG, SVG, WASM)
/// compiled directly into the standalone native binary.
static DUMP_DIR: Dir<'_> = include_dir!("$CARGO_MANIFEST_DIR/../dump");

#[cfg(target_os = "windows")]
pub const HUB_START_URL: &str = "http://moondrop.localhost/";
#[cfg(not(target_os = "windows"))]
pub const HUB_START_URL: &str = "moondrop://localhost/";

/// Native WebHID (`navigator.hid`) polyfill backed by `wry` IPC (`window.ipc.postMessage`)
/// and `AppBackend`'s OS-level `hidapi` manager — zero browser popups.
pub const GPUI_HID_BRIDGE_JS: &str = r#"(function () {
  "use strict";

  const MOONDROP_VID = 0x35d8;
  const UPGRADE_VID = 0x0666;
  const UPGRADE_PID = 0x0888;

  let nextRequestId = 1;
  const pendingRequests = new Map();

  function hasGpuiIpc() {
    return Boolean(
      typeof window !== "undefined" &&
        window.ipc &&
        typeof window.ipc.postMessage === "function"
    );
  }

  window.__GPUI_HID_RESOLVE__ = function (id, ok, payload) {
    const entry = pendingRequests.get(id);
    if (!entry) return;
    pendingRequests.delete(id);
    if (ok) {
      entry.resolve(payload);
    } else {
      entry.reject(new Error(typeof payload === "string" ? payload : JSON.stringify(payload)));
    }
  };

  function gpuiInvoke(cmd, args = {}) {
    if (!hasGpuiIpc()) {
      return Promise.reject(new Error(`GPUI IPC unavailable for command: ${cmd}`));
    }
    const id = nextRequestId++;
    return new Promise((resolve, reject) => {
      pendingRequests.set(id, { resolve, reject });
      try {
        window.ipc.postMessage(JSON.stringify({ id, cmd, args }));
      } catch (err) {
        pendingRequests.delete(id);
        reject(err);
      }
    });
  }

  function toUint8Array(data) {
    if (data instanceof Uint8Array) return data;
    if (ArrayBuffer.isView(data)) {
      return new Uint8Array(data.buffer, data.byteOffset, data.byteLength);
    }
    if (data instanceof ArrayBuffer) return new Uint8Array(data);
    if (Array.isArray(data)) return new Uint8Array(data);
    return new Uint8Array(0);
  }

  function buildCollectionsForDevice(dto) {
    const usagePage = dto.usagePage || 0xff00;
    const usage = dto.usage || 0x0001;
    if (dto.vendorId === UPGRADE_VID && dto.productId === UPGRADE_PID) {
      return [
        {
          usagePage,
          usage,
          type: 0,
          children: [],
          inputReports: [{ reportId: 2, items: [] }],
          outputReports: [{ reportId: 1, items: [] }],
          featureReports: [
            { reportId: 1, items: [] },
            { reportId: 2, items: [] },
          ],
        },
      ];
    }

    const reportId = dto.reportId || 75;
    return [
      {
        usagePage,
        usage,
        type: 0,
        children: [],
        inputReports: [{ reportId, items: [] }],
        outputReports: [{ reportId, items: [] }],
        featureReports: [{ reportId, items: [] }],
      },
    ];
  }

  class NativeHIDInputReportEvent extends Event {
    constructor(type, init) {
      super(type);
      this.device = init.device;
      this.reportId = init.reportId;
      this.data = init.data;
    }
  }

  class NativeHIDConnectionEvent extends Event {
    constructor(type, init) {
      super(type);
      this.device = init.device;
    }
  }

  class NativeHIDDevice extends EventTarget {
    constructor(dto) {
      super();
      this._oninputreport = null;
      this._updateFromDto(dto);
    }

    _updateFromDto(dto) {
      this.deviceKey = dto.deviceKey;
      this.vendorId = dto.vendorId;
      this.productId = dto.productId;
      this.productName = dto.productName || "MOONDROP USB Audio";
      this.opened = Boolean(dto.opened);
      this.collections = buildCollectionsForDevice(dto);
    }

    get oninputreport() {
      return this._oninputreport;
    }

    set oninputreport(fn) {
      if (this._oninputreport) {
        this.removeEventListener("inputreport", this._oninputreport);
      }
      this._oninputreport = typeof fn === "function" ? fn : null;
      if (this._oninputreport) {
        this.addEventListener("inputreport", this._oninputreport);
      }
    }

    async open() {
      if (this.opened) return;
      await gpuiInvoke("hid_open_device", { deviceKey: this.deviceKey });
      this.opened = true;
    }

    async close() {
      if (!this.opened) return;
      try {
        await gpuiInvoke("hid_close_device", { deviceKey: this.deviceKey });
      } finally {
        this.opened = false;
      }
    }

    async forget() {
      await this.close();
    }

    async sendReport(reportId, data) {
      if (!this.opened) {
        await this.open();
      }
      const bytes = Array.from(toUint8Array(data));
      const reply = await gpuiInvoke("hid_send_report", {
        deviceKey: this.deviceKey,
        reportId: Number(reportId) & 0xff,
        data: bytes,
      });
      if (reply && reply.deviceKey) {
        queueMicrotask(() => {
          this._dispatchInputReport(reply.reportId, reply.data || []);
        });
      }
    }

    async sendFeatureReport(reportId, data) {
      if (!this.opened) {
        await this.open();
      }
      const bytes = Array.from(toUint8Array(data));
      await gpuiInvoke("hid_send_feature_report", {
        deviceKey: this.deviceKey,
        reportId: Number(reportId) & 0xff,
        data: bytes,
      });
    }

    async receiveFeatureReport(reportId) {
      if (!this.opened) {
        await this.open();
      }
      const bytes = await gpuiInvoke("hid_receive_feature_report", {
        deviceKey: this.deviceKey,
        reportId: Number(reportId) & 0xff,
      });
      const u8 = new Uint8Array(bytes || []);
      return new DataView(u8.buffer, u8.byteOffset, u8.byteLength);
    }

    _dispatchInputReport(reportId, byteArray) {
      const u8 = toUint8Array(byteArray);
      const view = new DataView(u8.buffer, u8.byteOffset, u8.byteLength);
      const evt = new NativeHIDInputReportEvent("inputreport", {
        device: this,
        reportId: Number(reportId) & 0xff,
        data: view,
      });
      this.dispatchEvent(evt);
    }
  }

  class NativeHID extends EventTarget {
    constructor() {
      super();
      this._devices = new Map();
      this._onconnect = null;
      this._ondisconnect = null;
      this._initEvents();
    }

    get onconnect() {
      return this._onconnect;
    }

    set onconnect(fn) {
      if (this._onconnect) {
        this.removeEventListener("connect", this._onconnect);
      }
      this._onconnect = typeof fn === "function" ? fn : null;
      if (this._onconnect) {
        this.addEventListener("connect", this._onconnect);
      }
    }

    get ondisconnect() {
      return this._ondisconnect;
    }

    set ondisconnect(fn) {
      if (this._ondisconnect) {
        this.removeEventListener("disconnect", this._ondisconnect);
      }
      this._ondisconnect = typeof fn === "function" ? fn : null;
      if (this._ondisconnect) {
        this.addEventListener("disconnect", this._ondisconnect);
      }
    }

    _upsertDevice(dto) {
      let dev = this._devices.get(dto.deviceKey);
      if (!dev) {
        dev = new NativeHIDDevice(dto);
        this._devices.set(dto.deviceKey, dev);
      } else {
        const wasOpened = dev.opened;
        dev._updateFromDto(dto);
        if (wasOpened) dev.opened = true;
      }
      return dev;
    }

    async _syncDevices(emitHotplug = false) {
      if (!hasGpuiIpc()) return [];
      const list = (await gpuiInvoke("hid_list_devices")) || [];
      const seenKeys = new Set();

      for (const dto of list) {
        seenKeys.add(dto.deviceKey);
        const existed = this._devices.has(dto.deviceKey);
        const dev = this._upsertDevice(dto);
        if (emitHotplug && !existed) {
          this.dispatchEvent(new NativeHIDConnectionEvent("connect", { device: dev }));
        }
      }

      for (const [key, dev] of Array.from(this._devices.entries())) {
        if (!seenKeys.has(key)) {
          dev.opened = false;
          this._devices.delete(key);
          if (emitHotplug) {
            this.dispatchEvent(new NativeHIDConnectionEvent("disconnect", { device: dev }));
          }
        }
      }

      return Array.from(this._devices.values());
    }

    async getDevices() {
      return this._syncDevices(false);
    }

    async requestDevice(options = {}) {
      const allDevices = await this._syncDevices(false);
      const filters = Array.isArray(options?.filters) ? options.filters : [];
      if (filters.length === 0) return allDevices;

      return allDevices.filter((device) =>
        filters.some((f) => {
          if (f.vendorId !== undefined && f.vendorId !== device.vendorId) return false;
          if (f.productId !== undefined && f.productId !== device.productId) return false;
          if (f.usagePage !== undefined) {
            if (!device.collections.some((c) => c.usagePage === f.usagePage)) return false;
          }
          if (f.usage !== undefined) {
            if (!device.collections.some((c) => c.usage === f.usage)) return false;
          }
          return true;
        })
      );
    }

    _handleBackendInputReport(payload) {
      if (!payload || !payload.deviceKey) return;
      const dev = this._devices.get(payload.deviceKey);
      if (dev) {
        dev._dispatchInputReport(payload.reportId, payload.data || []);
      }
    }

    _initEvents() {
      if (typeof window === "undefined") return;
      window.__MOONDROP_HID_DISPATCH_INPUT__ = (payload) => {
        this._handleBackendInputReport(payload);
      };
      window.__MOONDROP_HID_TRIGGER_HOTPLUG__ = () => {
        this._syncDevices(true).catch(() => {});
      };

      if (hasGpuiIpc() && typeof setTimeout === "function") {
        const poll = async () => {
          try {
            await this._syncDevices(true);
          } catch (_) {}
          setTimeout(poll, 1400);
        };
        setTimeout(poll, 1400);
      }
    }
  }

  const nativeHidInstance = new NativeHID();

  if (typeof navigator !== "undefined") {
    try {
      Object.defineProperty(navigator, "hid", {
        value: nativeHidInstance,
        configurable: true,
        writable: false,
      });
    } catch (_) {
      navigator.hid = nativeHidInstance;
    }
  }

  if (typeof window !== "undefined") {
    window.__MOONDROP_HID_BRIDGE__ = {
      hid: nativeHidInstance,
      NativeHID,
      NativeHIDDevice,
      MOONDROP_VID,
      UPGRADE_VID,
      UPGRADE_PID,
    };
  }
})();
"#;

const BROWSER_TIP_SNIPPET: &str = r#",v("li",db,[o[2]||(o[2]=v("i",{i:"lucide-info",class:"size-4 shrink-0 text-muted-foreground"},null,-1)),_(a,{keypath:"pages.connect.please-use-this-feature-in-browsers",tag:"span",class:"text-sm"},{chrome:A(()=>[v("a",{href:u(lf),target:"_blank",class:me(u(Es))},"Chrome",10,fb)]),edge:A(()=>[v("a",{href:u(uf),target:"_blank",class:me(u(Es))},"Edge",10,pb)]),_:1})])"#;

/// Cleans Cloudflare Rocket Loader tags out of `dump/index.raw.html` and injects
/// `/gpui-hid-bridge.js` before the main MOONDROP Hub ES module.
pub fn prepare_index_html(raw: &str) -> String {
    let mut html = raw.to_string();

    // 1. Restore script tags rewritten by Cloudflare Rocket Loader
    let mut cursor = 0usize;
    while let Some(rel) = html[cursor..].find("<script type=\"") {
        let start = cursor + rel;
        let after_quote = start + "<script type=\"".len();
        let Some(end_quote_rel) = html[after_quote..].find('"') else {
            break;
        };
        let end_quote = after_quote + end_quote_rel;
        let type_val = &html[after_quote..end_quote];
        if type_val.ends_with("-text/javascript") {
            let close_angle = end_quote + 1;
            if html[close_angle..].starts_with('>') {
                html.replace_range(start..=close_angle, "<script>");
                cursor = start + "<script>".len();
                continue;
            }
        }
        if type_val.ends_with("-module") {
            html.replace_range(after_quote..end_quote, "module");
            cursor = after_quote + "module".len();
            continue;
        }
        cursor = end_quote + 1;
    }

    // 2. Inject /gpui-hid-bridge.js before the main module entry script
    if let Some(mod_pos) = html.find("<script type=\"module\" crossorigin src=\"/assets/index-") {
        html.insert_str(
            mod_pos,
            "<script src=\"/gpui-hid-bridge.js\"></script>\n    ",
        );
    }

    // 3. Strip Cloudflare Rocket Loader script tag
    if let Some(cf_pos) = html.find("<script src=\"/cdn-cgi/scripts/") {
        if let Some(end_rel) = html[cf_pos..].find("</script>") {
            let end = cf_pos + end_rel + "</script>".len();
            html.replace_range(cf_pos..end, "");
        }
    }

    html
}

/// Removes the browser-only Chrome/Edge tip from `index-BsKbV-8h.js` when running inside the desktop app.
pub fn patch_connect_tips_js(js: &str) -> String {
    js.replace(BROWSER_TIP_SNIPPET, "")
}

/// Returns the MIME Content-Type for an embedded MOONDROP Hub asset path.
pub fn mime_type_for_path(path: &str) -> &'static str {
    let lower = path.to_ascii_lowercase();
    if lower.ends_with(".html") {
        "text/html; charset=utf-8"
    } else if lower.ends_with(".js") || lower.ends_with(".mjs") {
        "application/javascript; charset=utf-8"
    } else if lower.ends_with(".css") {
        "text/css; charset=utf-8"
    } else if lower.ends_with(".wasm") {
        "application/wasm"
    } else if lower.ends_with(".svg") {
        "image/svg+xml"
    } else if lower.ends_with(".png") {
        "image/png"
    } else if lower.ends_with(".ico") {
        "image/x-icon"
    } else if lower.ends_with(".json") {
        "application/json; charset=utf-8"
    } else if lower.ends_with(".woff2") {
        "font/woff2"
    } else {
        "application/octet-stream"
    }
}

/// Resolves a custom-protocol request path into an HTTP response backed by embedded `dump/`.
pub fn resolve_asset_response(uri_path: &str) -> Response<Cow<'static, [u8]>> {
    let clean_path = uri_path.trim_start_matches('/');
    let build_resp = |status: StatusCode, mime: &'static str, body: Cow<'static, [u8]>| {
        Response::builder()
            .status(status)
            .header(header::CONTENT_TYPE, mime)
            .header(header::ACCESS_CONTROL_ALLOW_ORIGIN, "*")
            .body(body)
            .unwrap_or_else(|_| Response::new(Cow::Borrowed(&[])))
    };

    if clean_path == "gpui-hid-bridge.js" {
        return build_resp(
            StatusCode::OK,
            "application/javascript; charset=utf-8",
            Cow::Borrowed(GPUI_HID_BRIDGE_JS.as_bytes()),
        );
    }

    if clean_path.is_empty() || clean_path == "index.html" {
        let raw = DUMP_DIR
            .get_file("index.raw.html")
            .and_then(|f| f.contents_utf8())
            .unwrap_or("<!doctype html><html><body>Missing MOONDROP Hub bundle</body></html>");
        let cleaned = prepare_index_html(raw);
        return build_resp(
            StatusCode::OK,
            "text/html; charset=utf-8",
            Cow::Owned(cleaned.into_bytes()),
        );
    }

    if let Some(file) = DUMP_DIR.get_file(clean_path) {
        if clean_path == "assets/index-BsKbV-8h.js" {
            if let Some(js) = file.contents_utf8() {
                let patched = patch_connect_tips_js(js);
                return build_resp(
                    StatusCode::OK,
                    "application/javascript; charset=utf-8",
                    Cow::Owned(patched.into_bytes()),
                );
            }
        }
        return build_resp(
            StatusCode::OK,
            mime_type_for_path(clean_path),
            Cow::Borrowed(file.contents()),
        );
    }

    // SPA fallback for client-side Vue Router paths without file extensions
    if !clean_path.contains('.') {
        if let Some(raw) = DUMP_DIR
            .get_file("index.raw.html")
            .and_then(|f| f.contents_utf8())
        {
            let cleaned = prepare_index_html(raw);
            return build_resp(
                StatusCode::OK,
                "text/html; charset=utf-8",
                Cow::Owned(cleaned.into_bytes()),
            );
        }
    }

    build_resp(
        StatusCode::NOT_FOUND,
        "text/plain; charset=utf-8",
        Cow::Borrowed(b"Not Found"),
    )
}

#[derive(Debug, Deserialize)]
struct IpcEnvelope {
    id: u64,
    cmd: String,
    #[serde(default)]
    args: Value,
}

/// Executes a single WebHID IPC request against `AppBackend` and returns the JS call
/// that resolves or rejects the caller's Promise in the WebView.
fn execute_ipc_request(backend: &AppBackend, env: IpcEnvelope) -> String {
    let result: Result<Value, String> = match env.cmd.as_str() {
        "hid_list_devices" => backend
            .hid_list_devices()
            .map_err(|e| e.to_string())
            .and_then(|v| serde_json::to_value(v).map_err(|e| e.to_string())),
        "hid_open_device" => {
            let key = env
                .args
                .get("deviceKey")
                .and_then(Value::as_str)
                .unwrap_or_default();
            backend
                .hid_open_device(key)
                .map_err(|e| e.to_string())
                .and_then(|v| serde_json::to_value(v).map_err(|e| e.to_string()))
        }
        "hid_close_device" => {
            let key = env
                .args
                .get("deviceKey")
                .and_then(Value::as_str)
                .unwrap_or_default();
            backend
                .hid_close_device(key)
                .map(|_| Value::Null)
                .map_err(|e| e.to_string())
        }
        "hid_send_report" => {
            let key = env
                .args
                .get("deviceKey")
                .and_then(Value::as_str)
                .unwrap_or_default();
            let report_id = env
                .args
                .get("reportId")
                .and_then(Value::as_u64)
                .unwrap_or(75) as u8;
            let data: Vec<u8> = env
                .args
                .get("data")
                .and_then(Value::as_array)
                .map(|arr| {
                    arr.iter()
                        .filter_map(|v| v.as_u64().map(|n| n as u8))
                        .collect()
                })
                .unwrap_or_default();
            backend
                .hid_send_report(key, report_id, &data)
                .map_err(|e| e.to_string())
                .and_then(|opt| serde_json::to_value(opt).map_err(|e| e.to_string()))
        }
        "hid_send_feature_report" => {
            let key = env
                .args
                .get("deviceKey")
                .and_then(Value::as_str)
                .unwrap_or_default();
            let report_id = env
                .args
                .get("reportId")
                .and_then(Value::as_u64)
                .unwrap_or(1) as u8;
            let data: Vec<u8> = env
                .args
                .get("data")
                .and_then(Value::as_array)
                .map(|arr| {
                    arr.iter()
                        .filter_map(|v| v.as_u64().map(|n| n as u8))
                        .collect()
                })
                .unwrap_or_default();
            backend
                .hid_send_feature_report(key, report_id, &data)
                .map(|_| Value::Null)
                .map_err(|e| e.to_string())
        }
        "hid_receive_feature_report" => {
            let key = env
                .args
                .get("deviceKey")
                .and_then(Value::as_str)
                .unwrap_or_default();
            let report_id = env
                .args
                .get("reportId")
                .and_then(Value::as_u64)
                .unwrap_or(2) as u8;
            backend
                .hid_receive_feature_report(key, report_id)
                .map_err(|e| e.to_string())
                .and_then(|v| serde_json::to_value(v).map_err(|e| e.to_string()))
        }
        other => Err(format!("Unsupported IPC command: {other}")),
    };

    match result {
        Ok(val) => {
            let json = serde_json::to_string(&val).unwrap_or_else(|_| "null".to_string());
            format!(
                "window.__GPUI_HID_RESOLVE__ && window.__GPUI_HID_RESOLVE__({}, true, {});",
                env.id, json
            )
        }
        Err(err) => {
            let json = serde_json::to_string(&err).unwrap_or_else(|_| "\"HID error\"".to_string());
            format!(
                "window.__GPUI_HID_RESOLVE__ && window.__GPUI_HID_RESOLVE__({}, false, {});",
                env.id, json
            )
        }
    }
}

/// Main GPUI window view embedding the pixel-identical offline MOONDROP Hub web app
/// via `gpui-webview` (`wry` / WebView2) with native Rust USB-HID IPC.
pub struct HubWebView {
    webview: Option<Entity<WebView>>,
    init_error: Option<String>,
    alive: Arc<AtomicBool>,
}

impl Drop for HubWebView {
    fn drop(&mut self) {
        self.alive.store(false, Ordering::Relaxed);
    }
}

impl HubWebView {
    pub fn new(backend: Arc<AppBackend>, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let alive = Arc::new(AtomicBool::new(true));
        let (req_tx, req_rx) = mpsc::channel::<String>();
        let (eval_tx, eval_rx) = mpsc::channel::<String>();

        // Dedicated worker thread processes WebHID IPC calls without blocking the GPUI UI loop.
        {
            let worker_backend = backend.clone();
            let worker_eval_tx = eval_tx.clone();
            let worker_alive = alive.clone();
            let _ = std::thread::Builder::new()
                .name("moondrop-webview-hid-ipc".to_string())
                .spawn(move || {
                    while worker_alive.load(Ordering::Relaxed) {
                        match req_rx.recv_timeout(Duration::from_millis(80)) {
                            Ok(raw) => {
                                if let Ok(env) = serde_json::from_str::<IpcEnvelope>(&raw) {
                                    let js = execute_ipc_request(&worker_backend, env);
                                    let _ = worker_eval_tx.send(js);
                                }
                            }
                            Err(mpsc::RecvTimeoutError::Timeout) => {
                                // Gently drain unsolicited reports (e.g. hardware volume buttons)
                                for report in worker_backend.hid_poll_unsolicited() {
                                    if let Ok(json) = serde_json::to_string(&report) {
                                        let js = format!(
                                            "window.__MOONDROP_HID_DISPATCH_INPUT__ && window.__MOONDROP_HID_DISPATCH_INPUT__({});",
                                            json
                                        );
                                        let _ = worker_eval_tx.send(js);
                                    }
                                }
                            }
                            Err(mpsc::RecvTimeoutError::Disconnected) => break,
                        }
                    }
                });
        }

        let builder = wry::WebViewBuilder::new()
            .with_custom_protocol(
                "moondrop".to_string(),
                |_webview_id, request: Request<Vec<u8>>| {
                    resolve_asset_response(request.uri().path())
                },
            )
            .with_ipc_handler(move |request: Request<String>| {
                let _ = req_tx.send(request.body().clone());
            })
            .with_url(HUB_START_URL);

        let (webview, init_error) = match WebView::build(builder, window, cx) {
            Ok(wv) => {
                let _ = wv.set_theme(wry::Theme::Dark);
                let entity = cx.new(|_| wv);

                // Drain queued JS resolutions & HID input reports on the UI thread (~60 Hz).
                let eval_alive = alive.clone();
                let wv_entity = entity.clone();
                cx.spawn_in(window, async move |_this, cx| {
                    while eval_alive.load(Ordering::Relaxed) {
                        cx.background_executor()
                            .timer(Duration::from_millis(16))
                            .await;

                        let mut scripts = Vec::new();
                        while let Ok(js) = eval_rx.try_recv() {
                            scripts.push(js);
                        }
                        if scripts.is_empty() {
                            continue;
                        }
                        let updated = cx.update(|_window, cx| {
                            let wv = wv_entity.read(cx);
                            for js in scripts {
                                let _ = wv.evaluate_script(&js);
                            }
                        });
                        if updated.is_err() {
                            break;
                        }
                    }
                })
                .detach();

                (Some(entity), None)
            }
            Err(err) => (None, Some(format!("Failed to initialize WebView: {err}"))),
        };

        Self {
            webview,
            init_error,
            alive,
        }
    }

    /// Triggers a hotplug/device refresh inside the embedded MOONDROP Hub page.
    pub fn notify_external_state_change(&self, cx: &mut Context<Self>) {
        if let Some(wv) = &self.webview {
            let _ = wv.read(cx).evaluate_script(
                "window.__MOONDROP_HID_TRIGGER_HOTPLUG__ && window.__MOONDROP_HID_TRIGGER_HOTPLUG__();",
            );
        }
    }
}

impl Render for HubWebView {
    fn render(&mut self, _window: &mut Window, _cx: &mut Context<Self>) -> impl IntoElement {
        if let Some(webview) = &self.webview {
            div()
                .size_full()
                .bg(rgb(palette::BG_APP))
                .child(webview.clone())
        } else {
            div()
                .size_full()
                .p(px(24.0))
                .bg(rgb(palette::BG_APP))
                .text_color(rgb(palette::TEXT_PRIMARY))
                .flex()
                .flex_col()
                .items_center()
                .justify_center()
                .gap(px(8.0))
                .child("MOONDROP Hub WebView could not start")
                .child(
                    div()
                        .text_size(px(12.0))
                        .text_color(rgb(palette::TEXT_SECONDARY))
                        .child(
                            self.init_error
                                .clone()
                                .unwrap_or_else(|| "Unknown WebView error".to_string()),
                        ),
                )
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn prepare_index_html_strips_rocket_loader_and_injects_gpui_hid_bridge() {
        let raw = DUMP_DIR
            .get_file("index.raw.html")
            .and_then(|f| f.contents_utf8())
            .expect("dump/index.raw.html embedded");
        let cleaned = prepare_index_html(raw);

        assert!(!cleaned.contains("rocket-loader.min.js"));
        assert!(!cleaned.contains("-text/javascript"));
        assert!(!cleaned.contains("-module\""));
        assert!(cleaned.contains("<script src=\"/gpui-hid-bridge.js\"></script>"));
        assert!(cleaned.contains("<script type=\"module\" crossorigin src=\"/assets/index-"));
        let bridge_idx = cleaned.find("/gpui-hid-bridge.js").unwrap();
        let entry_idx = cleaned.find("/assets/index-").unwrap();
        assert!(bridge_idx < entry_idx);
    }

    #[test]
    fn resolve_asset_response_serves_index_bridge_wasm_and_patches_tips() {
        let idx = resolve_asset_response("/");
        assert_eq!(idx.status(), StatusCode::OK);
        assert_eq!(
            idx.headers().get(header::CONTENT_TYPE).unwrap(),
            "text/html; charset=utf-8"
        );

        let bridge = resolve_asset_response("/gpui-hid-bridge.js");
        assert_eq!(bridge.status(), StatusCode::OK);
        let bridge_str = std::str::from_utf8(bridge.body()).unwrap();
        assert!(bridge_str.contains("window.ipc.postMessage"));
        assert!(bridge_str.contains("__GPUI_HID_RESOLVE__"));

        let wasm = resolve_asset_response("/assets/tuning_response-DMc1_tCy.wasm");
        assert_eq!(wasm.status(), StatusCode::OK);
        assert_eq!(
            wasm.headers().get(header::CONTENT_TYPE).unwrap(),
            "application/wasm"
        );
        assert!(!wasm.body().is_empty());

        let tips = resolve_asset_response("/assets/index-BsKbV-8h.js");
        assert_eq!(tips.status(), StatusCode::OK);
        let tips_str = std::str::from_utf8(tips.body()).unwrap();
        assert!(!tips_str.contains("pages.connect.please-use-this-feature-in-browsers"));
    }
}
