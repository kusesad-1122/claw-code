//! On-demand host for the **original official** plugin sidecar web UIs
//! (`helm-a`, `agy-dart`, `usage-monitor`, `swarm`, and `agy-gemini-app`),
//! spawning each plugin's real Node server on `127.0.0.1:<free_port>` with
//! the official `sidecar_sdk` loader and embedding it via native macOS `WKWebView`.

use std::collections::BTreeMap;
use std::fs;
use std::net::{TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use crate::local_data::home_dir;

const GEMINI_APP_HOST_JS: &str = r#"
import http from 'node:http';
import { spawn } from 'node:child_process';
import { pathToFileURL } from 'node:url';
import { join } from 'node:path';
import readline from 'node:readline';

const port = Number(process.env.ANTIGRAVITY_SIDECAR_WEB_PORT || 0);
const pluginRoot = process.env.GEMINI_APP_PLUGIN_ROOT;
const theme = process.env.AGY_HOST_THEME === 'light' ? 'light' : 'dark';
const mcpDir = join(pluginRoot, 'vendor/mcp-gemini-app/extensions/mcp');
const { renderAccountAppHtml } = await import(pathToFileURL(join(mcpDir, 'account-app.js')).href);
const appHtml = renderAccountAppHtml({ autoCheckUpdates: false });

const mcp = spawn(process.execPath, [join(mcpDir, 'cli.js'), '--profile', 'antigravity'], {
  stdio: ['pipe', 'pipe', 'pipe'],
  env: { ...process.env },
});
mcp.stderr.on('data', () => {});

let nextRpcId = 1;
const pending = new Map();
const rl = readline.createInterface({ input: mcp.stdout });
rl.on('line', (line) => {
  const t = line.trim();
  if (!t) return;
  let msg;
  try { msg = JSON.parse(t); } catch { return; }
  if (msg && msg.id !== undefined && pending.has(msg.id)) {
    const { resolve } = pending.get(msg.id);
    pending.delete(msg.id);
    resolve(msg);
  }
});

function callMcp(method, params) {
  return new Promise((resolve, reject) => {
    const id = nextRpcId++;
    const timer = setTimeout(() => {
      pending.delete(id);
      reject(new Error('MCP timeout'));
    }, 30000);
    pending.set(id, {
      resolve: (m) => { clearTimeout(timer); resolve(m); },
    });
    mcp.stdin.write(JSON.stringify({ jsonrpc: '2.0', id, method, params }) + '\n');
  });
}

await callMcp('initialize', {
  protocolVersion: '2026-01-26',
  capabilities: {},
  clientInfo: { name: 'agy-lite-native', version: '1.0.0' },
}).catch(() => {});
mcp.stdin.write(JSON.stringify({ jsonrpc: '2.0', method: 'notifications/initialized', params: {} }) + '\n');

const wrapperHtml = `<!doctype html>
<html><head><meta charset="utf-8"><style>
html,body,iframe{margin:0;padding:0;width:100%;height:100%;border:0;overflow:hidden;background:${theme==='dark'?'#0d0d10':'#ffffff'};}
</style></head><body>
<iframe id="app" src="/app" allow="clipboard-read; clipboard-write"></iframe>
<script>
const frame = document.getElementById('app');
window.addEventListener('message', async (ev) => {
  const msg = ev.data;
  if (!msg || msg.jsonrpc !== '2.0') return;
  if (msg.method === 'ui/initialize' && msg.id !== undefined) {
    frame.contentWindow.postMessage({
      jsonrpc: '2.0', id: msg.id,
      result: {
        protocolVersion: '2026-01-26',
        hostInfo: { name: 'AgyLite', version: '1.0.0' },
        hostCapabilities: { openLinks: {} },
        hostContext: { theme: '${theme}', locale: 'zh-CN' }
      }
    }, '*');
    return;
  }
  if (msg.method && msg.method.startsWith('ui/notifications/')) return;
  if (msg.method === 'ui/open-link' && msg.params && msg.params.url) {
    await fetch('/open', { method: 'POST', headers: {'content-type':'application/json'}, body: JSON.stringify({ url: msg.params.url }) }).catch(()=>{});
    if (msg.id !== undefined) frame.contentWindow.postMessage({ jsonrpc: '2.0', id: msg.id, result: {} }, '*');
    return;
  }
  if (msg.id !== undefined && msg.method) {
    try {
      const r = await fetch('/rpc', { method: 'POST', headers: {'content-type':'application/json'}, body: JSON.stringify({ method: msg.method, params: msg.params || {} }) });
      const data = await r.json();
      frame.contentWindow.postMessage({ jsonrpc: '2.0', id: msg.id, ...(data.error ? { error: data.error } : { result: data.result }) }, '*');
    } catch (e) {
      frame.contentWindow.postMessage({ jsonrpc: '2.0', id: msg.id, error: { code: -32000, message: String(e) } }, '*');
    }
  }
});
</script></body></html>`;

const srv = http.createServer((req, res) => {
  const url = new URL(req.url || '/', 'http://127.0.0.1');
  if (req.method === 'GET' && url.pathname === '/') {
    res.writeHead(200, { 'Content-Type': 'text/html; charset=utf-8' });
    res.end(wrapperHtml);
    return;
  }
  if (req.method === 'GET' && url.pathname === '/app') {
    res.writeHead(200, { 'Content-Type': 'text/html; charset=utf-8' });
    res.end(appHtml);
    return;
  }
  if (req.method === 'POST' && url.pathname === '/rpc') {
    let body = '';
    req.on('data', (c) => { body += c; });
    req.on('end', async () => {
      try {
        const { method, params } = JSON.parse(body || '{}');
        const out = await callMcp(method, params || {});
        res.writeHead(200, { 'Content-Type': 'application/json' });
        res.end(JSON.stringify(out));
      } catch (e) {
        res.writeHead(500, { 'Content-Type': 'application/json' });
        res.end(JSON.stringify({ error: { code: -32000, message: String(e) } }));
      }
    });
    return;
  }
  if (req.method === 'POST' && url.pathname === '/open') {
    let body = '';
    req.on('data', (c) => { body += c; });
    req.on('end', () => {
      try {
        const { url: target } = JSON.parse(body || '{}');
        if (typeof target === 'string' && (target.startsWith('https://') || target.startsWith('http://'))) {
          spawn('/usr/bin/open', [target], { stdio: 'ignore', detached: true }).unref();
        }
      } catch {}
      res.writeHead(200, { 'Content-Type': 'application/json' });
      res.end('{}');
    });
    return;
  }
  res.writeHead(404);
  res.end('Not found');
});

const cleanup = () => { try { mcp.kill('SIGTERM'); } catch {} process.exit(0); };
process.on('SIGTERM', cleanup);
process.on('SIGINT', cleanup);
srv.listen(port, '127.0.0.1');
"#;

#[derive(Debug, Clone)]
pub enum SidecarState {
    Starting,
    Ready { url: String },
    Failed(String),
}

struct RunningSidecar {
    child: Child,
    state: SidecarState,
}

#[derive(Default)]
pub struct SidecarHost {
    entries: Arc<Mutex<BTreeMap<String, RunningSidecar>>>,
}

fn free_loopback_port() -> Result<u16, String> {
    let listener = TcpListener::bind("127.0.0.1:0").map_err(|e| format!("绑定端口失败：{e}"))?;
    Ok(listener
        .local_addr()
        .map_err(|e| format!("获取端口失败：{e}"))?
        .port())
}

fn make_token(plugin_id: &str) -> String {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_nanos());
    let pid = std::process::id();
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    for b in plugin_id.as_bytes() {
        h ^= u64::from(*b);
        h = h.wrapping_mul(0x0100_0000_01b3);
    }
    format!("{pid:x}{nanos:x}{h:x}")
}

fn resolve_sidecar_spec(plugin_id: &str) -> Option<(PathBuf, Vec<String>, PathBuf, String)> {
    let home = home_dir();
    if plugin_id == "agy-gemini-app" {
        let proot = home.join(".gemini/config/plugins/agy-gemini-app");
        let app_js = proot.join("vendor/mcp-gemini-app/extensions/mcp/account-app.js");
        if !app_js.is_file() {
            return None;
        }
        let host_dir = home.join("Library/Application Support/AgyLite");
        let _ = fs::create_dir_all(&host_dir);
        let host_script = host_dir.join("gemini_app_host.mjs");
        let _ = fs::write(&host_script, GEMINI_APP_HOST_JS);
        return Some((
            host_dir,
            vec![host_script.to_string_lossy().into_owned()],
            proot,
            "mcp".to_owned(),
        ));
    }

    for root in [
        home.join(".gemini/config/plugins"),
        home.join(".gemini/antigravity/builtin/plugins"),
    ] {
        let sc_root = root.join(plugin_id).join("sidecars");
        let Ok(dirs) = fs::read_dir(&sc_root) else {
            continue;
        };
        for ent in dirs.flatten() {
            let sdir = ent.path();
            let manifest = sdir.join("sidecar.json");
            if !manifest.is_file() {
                continue;
            }
            let Ok(raw) = fs::read_to_string(&manifest) else {
                continue;
            };
            let Ok(v) = serde_json::from_str::<serde_json::Value>(&raw) else {
                continue;
            };
            if v.get("has_web_ui").and_then(serde_json::Value::as_bool) != Some(true) {
                continue;
            }
            let args: Vec<String> = v
                .get("args")
                .and_then(serde_json::Value::as_array)
                .map(|arr| {
                    arr.iter()
                        .filter_map(serde_json::Value::as_str)
                        .map(str::to_owned)
                        .collect()
                })
                .unwrap_or_default();
            if args.is_empty() {
                continue;
            }
            let sc_name = ent.file_name().to_string_lossy().into_owned();
            let data_dir = home
                .join(".gemini/antigravity/sidecar_data")
                .join(plugin_id)
                .join(&sc_name)
                .join("data");
            return Some((sdir, args, data_dir, sc_name));
        }
    }
    None
}

impl SidecarHost {
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    #[must_use]
    pub fn state(&self, plugin_id: &str) -> Option<SidecarState> {
        self.entries
            .lock()
            .ok()
            .and_then(|m| m.get(plugin_id).map(|r| r.state.clone()))
    }

    pub fn ensure_started(
        &self,
        plugin_id: &str,
        session_id: &str,
        dark: bool,
        agy_bin: &Path,
        repaint: egui::Context,
    ) {
        {
            let Ok(mut map) = self.entries.lock() else {
                return;
            };
            if let Some(existing) = map.get_mut(plugin_id) {
                match existing.child.try_wait() {
                    Ok(None) => return, // still alive (starting or ready)
                    _ => {
                        map.remove(plugin_id);
                    }
                }
            }
        }

        let Some((cwd, args, data_dir_or_root, _sc_name)) = resolve_sidecar_spec(plugin_id) else {
            if let Ok(mut map) = self.entries.lock() {
                // Record failed without a real child by not inserting
                let _ = &mut map;
            }
            return;
        };
        let port = match free_loopback_port() {
            Ok(p) => p,
            Err(_) => return,
        };
        let token = make_token(plugin_id);
        let loader = home_dir().join(".gemini/config/node_modules/sidecar_sdk/register_loader.js");

        let mut cmd = Command::new("node");
        cmd.args(&args)
            .current_dir(&cwd)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::piped())
            .env("ANTIGRAVITY_SIDECAR_WEB_PORT", port.to_string())
            .env("ANTIGRAVITY_SIDECAR_UI_TOKEN", &token)
            .env("ANTIGRAVITY_LS_ADDRESS", "127.0.0.1:9")
            .env("ANTIGRAVITY_CSRF_TOKEN", &token)
            .env("ANTIGRAVITY_AGENTAPI_EXE", agy_bin)
            .env("AGY_HOST_THEME", if dark { "dark" } else { "light" });
        if !session_id.is_empty() {
            cmd.env("ANTIGRAVITY_CONVERSATION_ID", session_id);
        }
        if plugin_id == "agy-gemini-app" {
            cmd.env("GEMINI_APP_PLUGIN_ROOT", &data_dir_or_root);
        } else {
            let _ = fs::create_dir_all(&data_dir_or_root);
            cmd.env("ANTIGRAVITY_SIDECAR_DATA_DIR", &data_dir_or_root);
            if loader.is_file() {
                cmd.env(
                    "NODE_OPTIONS",
                    format!("--import file://{}", loader.to_string_lossy()),
                );
            }
        }

        let Ok(child) = cmd.spawn() else {
            return;
        };
        {
            if let Ok(mut map) = self.entries.lock() {
                map.insert(
                    plugin_id.to_owned(),
                    RunningSidecar {
                        child,
                        state: SidecarState::Starting,
                    },
                );
            }
        }

        let url = if plugin_id == "agy-gemini-app" {
            format!("http://127.0.0.1:{port}/")
        } else if !session_id.is_empty() {
            format!("http://127.0.0.1:{port}/?token={token}&conversationId={session_id}")
        } else {
            format!("http://127.0.0.1:{port}/?token={token}")
        };

        let entries = Arc::clone(&self.entries);
        let pid_key = plugin_id.to_owned();
        let _ = thread::spawn(move || {
            let deadline = Instant::now() + Duration::from_secs(12);
            loop {
                if TcpStream::connect_timeout(
                    &format!("127.0.0.1:{port}")
                        .parse()
                        .unwrap_or_else(|_| std::net::SocketAddr::from(([127, 0, 0, 1], port))),
                    Duration::from_millis(200),
                )
                .is_ok()
                {
                    if let Ok(mut map) = entries.lock()
                        && let Some(rec) = map.get_mut(&pid_key)
                    {
                        rec.state = SidecarState::Ready { url };
                    }
                    repaint.request_repaint();
                    return;
                }
                if let Ok(mut map) = entries.lock()
                    && let Some(rec) = map.get_mut(&pid_key)
                {
                    if let Ok(Some(status)) = rec.child.try_wait() {
                        rec.state =
                            SidecarState::Failed(format!("官方 sidecar 已退出（{status}）"));
                        repaint.request_repaint();
                        return;
                    }
                } else {
                    return;
                }
                if Instant::now() >= deadline {
                    if let Ok(mut map) = entries.lock()
                        && let Some(rec) = map.get_mut(&pid_key)
                    {
                        rec.state =
                            SidecarState::Failed("启动超时（请确认本机 node 可用）".to_owned());
                    }
                    repaint.request_repaint();
                    return;
                }
                thread::sleep(Duration::from_millis(120));
            }
        });
    }

    pub fn stop_plugin(&self, plugin_id: &str) {
        if let Ok(mut map) = self.entries.lock()
            && let Some(mut rec) = map.remove(plugin_id)
        {
            let _ = rec.child.kill();
            let _ = rec.child.wait();
        }
    }

    pub fn stop_all(&self) {
        if let Ok(mut map) = self.entries.lock() {
            for (_, mut rec) in std::mem::take(&mut *map) {
                let _ = rec.child.kill();
                let _ = rec.child.wait();
            }
        }
    }
}

impl Drop for SidecarHost {
    fn drop(&mut self) {
        self.stop_all();
    }
}
