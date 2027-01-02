//! Phase D: 接口前后置脚本（通过本机 Node.js 沙箱执行，提供 pm.* 变量/请求/响应 API）。
use std::collections::HashMap;
use std::process::Stdio;
use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering};
use std::sync::{Arc, OnceLock, RwLock};
use std::time::Duration;

use rusqlite::{params, Connection, OptionalExtension};
use serde::{Deserialize, Serialize};
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
use tokio::sync::Mutex as AsyncMutex;

use crate::db;
use crate::error::{PulseError, PulseResult};
use crate::models::KV;

/// 单个脚本允许的最大字符数。
pub const MAX_SCRIPT_CHARS: usize = 200_000;
const SCRIPT_TIMEOUT_SECS: u64 = 8;
const NODE_MISSING: &str = "未找到 Node.js（前置/后置脚本与公共脚本需要本机安装 Node.js；普通接口调试与断言不受影响。可安装 Node.js 或点击「指定 node.exe 路径」）";
const MAX_WORKERS: usize = 4;

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct InterfaceScripts {
    pub interface_id: String,
    pub pre_script: String,
    pub post_script: String,
    pub updated_at: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct ScriptRequest {
    pub method: String,
    pub url: String,
    pub headers: Vec<KV>,
    pub body: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct ScriptResponse {
    pub status: u16,
    pub headers: Vec<KV>,
    pub body: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct ScriptContext {
    /// "pre" | "post"
    pub stage: String,
    pub request: ScriptRequest,
    pub response: Option<ScriptResponse>,
    /// 当前请求可用变量表（合并后的值，可供读取与临时覆盖）
    pub variables: HashMap<String, String>,
    pub env_vars: HashMap<String, String>,
    pub global_vars: HashMap<String, String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct ScriptOutcome {
    /// 本次请求内的变量覆盖（pm.variables.set）
    pub variables: HashMap<String, String>,
    /// 写回环境变量（pm.environment.set）
    pub set_env: HashMap<String, String>,
    /// 写回全局变量（pm.globals.set）
    pub set_global: HashMap<String, String>,
    pub logs: Vec<String>,
    /// 前置脚本修改后的完整请求头列表（仅当脚本改动过 headers 时非空）
    pub req_headers: Option<Vec<KV>>,
    /// 前置脚本修改后的请求 URL（未改动为 None）
    pub req_url: Option<String>,
    /// 前置脚本修改后的请求体（未改动为 None；赋值为对象时自动 JSON.stringify）
    pub req_body: Option<String>,
}

pub fn get_scripts(conn: &Connection, interface_id: &str) -> PulseResult<InterfaceScripts> {
    let row: Option<(String, String, i64)> = conn
        .query_row(
            "SELECT pre_script, post_script, updated_at FROM interface_scripts WHERE interface_id = ?1",
            params![interface_id],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
        )
        .optional()?;
    Ok(match row {
        Some((pre_script, post_script, updated_at)) => InterfaceScripts {
            interface_id: interface_id.to_string(),
            pre_script,
            post_script,
            updated_at,
        },
        None => InterfaceScripts {
            interface_id: interface_id.to_string(),
            pre_script: String::new(),
            post_script: String::new(),
            updated_at: 0,
        },
    })
}

/// 接口最终生效的前后置脚本：项目公共脚本库 → 目录继承脚本（根 → 当前目录）→ 接口自身脚本。
pub fn effective_scripts(conn: &Connection, interface_id: &str) -> PulseResult<(String, String)> {
    let spec = crate::db::get_interface(conn, interface_id)?;
    let own = get_scripts(conn, interface_id)?;
    let common = crate::testing::common_scripts_source(conn, &spec.project_id).unwrap_or_default();
    let (folder_pre, folder_post) = crate::folder_cfg::folder_scripts(conn, spec.folder_id.as_deref());
    let pre_user = crate::runner::compose_script_source(&folder_pre, &own.pre_script);
    let post_user = crate::runner::compose_script_source(&folder_post, &own.post_script);
    Ok((
        crate::runner::compose_script_source(&common, &pre_user),
        crate::runner::compose_script_source(&common, &post_user),
    ))
}

pub fn save_scripts(conn: &Connection, mut scripts: InterfaceScripts, now: i64) -> PulseResult<InterfaceScripts> {
    let interface_id = scripts.interface_id.trim().to_string();
    if interface_id.is_empty() {
        return Err(PulseError::BadInput("接口 ID 不能为空".into()));
    }
    db::get_interface(conn, &interface_id)?;
    if scripts.pre_script.chars().count() > MAX_SCRIPT_CHARS {
        return Err(PulseError::BadInput(format!("前置脚本不能超过 {MAX_SCRIPT_CHARS} 个字符")));
    }
    if scripts.post_script.chars().count() > MAX_SCRIPT_CHARS {
        return Err(PulseError::BadInput(format!("后置脚本不能超过 {MAX_SCRIPT_CHARS} 个字符")));
    }
    scripts.interface_id = interface_id;
    scripts.updated_at = now;
    conn.execute(
        "INSERT INTO interface_scripts (interface_id, pre_script, post_script, updated_at) VALUES (?1, ?2, ?3, ?4)
         ON CONFLICT(interface_id) DO UPDATE SET
           pre_script = excluded.pre_script,
           post_script = excluded.post_script,
           updated_at = excluded.updated_at",
        params![scripts.interface_id, scripts.pre_script, scripts.post_script, scripts.updated_at],
    )?;
    Ok(scripts)
}

static CUSTOM_NODE_PATH: OnceLock<RwLock<String>> = OnceLock::new();
static NODE_GENERATION: AtomicU64 = AtomicU64::new(1);

fn custom_path_cell() -> &'static RwLock<String> {
    CUSTOM_NODE_PATH.get_or_init(|| RwLock::new(String::new()))
}

/// 运行时更新全局自定义 Node 可执行文件路径（空字符串恢复自动查找）；变更后旧 worker 会自动退役重建。
pub fn set_custom_node_path(path: &str) {
    if let Ok(mut guard) = custom_path_cell().write() {
        let next = path.trim().to_string();
        if *guard != next {
            *guard = next;
            NODE_GENERATION.fetch_add(1, Ordering::Relaxed);
        }
    }
}

fn resolve_node_program(custom: &str) -> String {
    if !custom.trim().is_empty() {
        return custom.trim().to_string();
    }
    match std::env::var("PULSE_NODE_PATH") {
        Ok(v) if !v.trim().is_empty() => v.trim().to_string(),
        _ => "node".to_string(),
    }
}

fn node_program() -> String {
    let custom = custom_path_cell().read().map(|g| g.clone()).unwrap_or_default();
    resolve_node_program(&custom)
}

const CREATE_NO_WINDOW: u32 = 0x0800_0000;

fn clean_node_env(cmd: &mut tokio::process::Command) {
    // 避免宿主/沙箱注入的环境变量干扰子进程 node（如 ELECTRON_RUN_AS_NODE、外部 shim 预加载）
    cmd.env_remove("ELECTRON_RUN_AS_NODE").env_remove("NODE_OPTIONS");
    // GUI 桌面程序拉起 node 时不新建可见控制台窗口（既防闪黑窗，也避免无控制台环境下 AllocConsole 失败）
    #[cfg(windows)]
    cmd.creation_flags(CREATE_NO_WINDOW);
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct NodeStatus {
    pub available: bool,
    pub version: String,
    pub resolved: String,
    pub configured_path: String,
    /// "custom" | "env" | "path"
    pub source: String,
    pub message: String,
}

pub async fn detect_node_status(configured_path: &str) -> NodeStatus {
    let configured = configured_path.trim().to_string();
    // P0-1：默认使用内置 QuickJS 引擎，脚本不再依赖本机 Node.js
    if engine_uses_embedded() {
        return NodeStatus {
            available: true,
            version: "QuickJS（内置）".into(),
            resolved: "embedded".into(),
            configured_path: configured,
            source: "embedded".into(),
            message: "脚本使用内置 JS 引擎（QuickJS）运行，无需安装 Node.js".into(),
        };
    }
    let resolved = node_program();
    let source = if !configured.is_empty() {
        "custom".to_string()
    } else if std::env::var("PULSE_NODE_PATH").map(|v| !v.trim().is_empty()).unwrap_or(false) {
        "env".to_string()
    } else {
        "path".to_string()
    };
    let mut cmd = tokio::process::Command::new(&resolved);
    cmd.arg("--version")
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .kill_on_drop(true);
    clean_node_env(&mut cmd);
    let run = tokio::time::timeout(Duration::from_secs(4), cmd.output()).await;
    match run {
        Ok(Ok(out)) if out.status.success() => {
            let version = String::from_utf8_lossy(&out.stdout).trim().to_string();
            NodeStatus {
                available: true,
                version: version.clone(),
                resolved: resolved.clone(),
                configured_path: configured,
                source,
                message: format!("已检测到 Node.js {version}"),
            }
        }
        Ok(Ok(out)) => {
            let err = String::from_utf8_lossy(&out.stderr).trim().to_string();
            let sout = String::from_utf8_lossy(&out.stdout).trim().to_string();
            let detail = if !err.is_empty() {
                truncate_summary(&err, 240)
            } else if !sout.is_empty() {
                truncate_summary(&sout, 240)
            } else {
                "无输出".into()
            };
            NodeStatus {
                available: false,
                version: String::new(),
                resolved: resolved.clone(),
                configured_path: configured,
                source,
                message: format!("Node.js 启动异常（退出码 {:?}）：{detail}", out.status.code()),
            }
        }
        Ok(Err(e)) => NodeStatus {
            available: false,
            version: String::new(),
            resolved: resolved.clone(),
            configured_path: configured,
            source,
            message: if e.kind() == std::io::ErrorKind::NotFound {
                NODE_MISSING.to_string()
            } else {
                format!("无法启动 Node.js（{resolved}）：{e}")
            },
        },
        Err(_) => NodeStatus {
            available: false,
            version: String::new(),
            resolved: resolved.clone(),
            configured_path: configured,
            source,
            message: format!("检测 Node.js 超时（{resolved}）"),
        },
    }
}

fn truncate_summary(text: &str, max: usize) -> String {
    let trimmed = text.trim();
    if trimmed.chars().count() <= max {
        return trimmed.to_string();
    }
    let mut out: String = trimmed.chars().take(max).collect();
    out.push('…');
    out
}

#[derive(Debug, Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
struct ScriptOutput {
    variables: HashMap<String, String>,
    set_env: HashMap<String, String>,
    set_global: HashMap<String, String>,
    logs: Vec<String>,
    req_headers: Option<Vec<KV>>,
    req_url: Option<String>,
    req_body: Option<String>,
    error: Option<String>,
}

fn parse_output(stdout: &str) -> Option<ScriptOutput> {
    let text = stdout.trim();
    if text.is_empty() {
        return None;
    }
    if let Ok(v) = serde_json::from_str::<ScriptOutput>(text) {
        return Some(v);
    }
    // 容忍 stdout 前面混入额外输出：取最后一行非空内容尝试解析
    if let Some(last) = text.lines().rev().find(|l| !l.trim().is_empty()) {
        if let Ok(v) = serde_json::from_str::<ScriptOutput>(last.trim()) {
            return Some(v);
        }
    }
    None
}

/// Node.js 沙箱 harness：读取 stdin 的 JSON，使用内置 vm 模块执行脚本并输出单行 JSON 结果。
const NODE_HARNESS: &str = r##"const vm = require('vm');
const nodeCrypto = require('crypto');
let raw = '';
process.stdin.setEncoding('utf8');
process.stdin.on('data', (c) => { raw += c; });
process.stdin.on('end', () => { main().catch((e) => done({ error: String(e && e.message ? e.message : e) })); });

function done(obj) {
  const text = JSON.stringify(obj);
  process.stdout.write(text, () => { process.exit(0); });
}

function toKV(arr) {
  if (!Array.isArray(arr)) return [];
  return arr.map((h) => ({ key: h && h.key != null ? String(h.key) : '', value: h && h.value != null ? String(h.value) : '' }));
}

function stringifyArg(a) {
  if (typeof a === 'string') return a;
  try {
    const s = JSON.stringify(a);
    return s === undefined ? String(a) : s;
  } catch (e) {
    return String(a);
  }
}

async function main() {
  let payload;
  try {
    payload = JSON.parse(raw || '{}');
  } catch (e) {
    done({ error: '无法解析脚本输入：' + e });
    return;
  }
  const logs = [];
  const outVars = {};
  const outEnv = {};
  const outGlobal = {};
  const testFailures = [];
  const variables = Object.assign({}, payload.variables || {});
  const envVars = Object.assign({}, payload.envVars || {});
  const globalVars = Object.assign({}, payload.globalVars || {});
  const has = (obj, k) => Object.prototype.hasOwnProperty.call(obj, k);
  const getVar = (k) => {
    const key = String(k);
    if (has(variables, key)) return variables[key];
    if (has(envVars, key)) return envVars[key];
    if (has(globalVars, key)) return globalVars[key];
    return undefined;
  };
  const replaceIn = (str) => String(str).replace(/\{\{\s*([^{}]+?)\s*\}\}/g, (m, k) => {
    const v = getVar(k.trim());
    return v === undefined || v === null ? m : String(v);
  });
  const addLog = (level) => {
    return (...args) => {
      if (logs.length >= 200) return;
      const msg = args.map(stringifyArg).join(' ');
      logs.push(level === 'log' ? msg : '[' + level + '] ' + msg);
    };
  };
  const req = payload.request || {};
  const origHeadersJson = JSON.stringify(toKV(req.headers));
  const reqHeaders = toKV(req.headers);

  const headerIndex = (name) => {
    const lower = String(name).trim().toLowerCase();
    return reqHeaders.findIndex((h) => h.key.toLowerCase() === lower);
  };
  const upsertHeader = (key, value) => {
    const k = String(key).trim();
    if (!k) throw new Error('请求头名称不能为空');
    const idx = headerIndex(k);
    const item = { key: k, value: value === undefined || value === null ? '' : String(value) };
    if (idx >= 0) reqHeaders[idx] = item;
    else reqHeaders.push(item);
  };
  Object.defineProperties(reqHeaders, {
    upsert: { value: upsertHeader, enumerable: false },
    set: { value: upsertHeader, enumerable: false },
    add: { value: (key, value) => {
      if (key && typeof key === 'object' && value === undefined) { upsertHeader(key.key, key.value); return; }
      upsertHeader(key, value);
    }, enumerable: false },
    remove: { value: (name) => {
      for (let i = reqHeaders.length - 1; i >= 0; i--) {
        if (reqHeaders[i].key.toLowerCase() === String(name).trim().toLowerCase()) reqHeaders.splice(i, 1);
      }
    }, enumerable: false },
    get: { value: (name) => {
      const idx = headerIndex(name);
      return idx >= 0 ? reqHeaders[idx].value : undefined;
    }, enumerable: false }
  });

  const origBodyStr = req.body || '';
  const origUrlStr = req.url || '';
  const pmRequest = {
    method: req.method || '',
    url: origUrlStr,
    headers: reqHeaders,
    body: origBodyStr,
    setHeader: upsertHeader,
    getHeader: (name) => {
      const idx = headerIndex(name);
      return idx >= 0 ? reqHeaders[idx].value : undefined;
    },
    updateBody: (body) => {
      if (typeof body === 'string') {
        pmRequest.body = body;
      } else {
        pmRequest.body = JSON.stringify(body);
        upsertHeader('Content-Type', 'application/json');
      }
    }
  };
  let pmResponse;
  if (payload.response) {
    const r = payload.response;
    const respHeaders = toKV(r.headers);
    pmResponse = {
      status: r.status,
      code: r.status,
      headers: respHeaders,
      body: r.body || '',
      text: () => r.body || '',
      json: () => JSON.parse(r.body || ''),
      getHeader: (name) => {
        const lower = String(name).toLowerCase();
        const hits = respHeaders.filter((h) => h.key.toLowerCase() === lower);
        if (!hits.length) return undefined;
        if (lower === 'set-cookie') return hits.map((h) => h.value).join('; ');
        return hits[0].value;
      }
    };
  }
  const makeExpect = (actual) => {
    const assertOk = (cond, msg) => { if (!cond) throw new Error(msg); };
    return {
      toBe: (expected) => assertOk(actual === expected, '期望 ' + stringifyArg(expected) + '，实际为 ' + stringifyArg(actual)),
      toEqual: (expected) => {
        const a = JSON.stringify(actual), b = JSON.stringify(expected);
        assertOk(a === b, '期望深等于 ' + b + '，实际为 ' + a);
      },
      toContain: (expected) => {
        const ok = Array.isArray(actual) ? actual.includes(expected) : String(actual).includes(String(expected));
        assertOk(ok, '期望包含 ' + stringifyArg(expected) + '，实际为 ' + stringifyArg(actual));
      },
      toBeTruthy: () => assertOk(!!actual, '期望为真值，实际为 ' + stringifyArg(actual)),
      toExist: () => assertOk(actual !== undefined && actual !== null && actual !== '', '期望存在非空值，实际为 ' + stringifyArg(actual)),
      toBeGreaterThan: (expected) => assertOk(Number(actual) > Number(expected), '期望大于 ' + expected + '，实际为 ' + actual)
    };
  };
  const pm = {
    request: pmRequest,
    response: pmResponse,
    variables: {
      get: (k) => getVar(k),
      set: (k, v) => {
        const key = String(k);
        const val = v === undefined || v === null ? '' : String(v);
        outVars[key] = val;
        variables[key] = val;
      },
      replaceIn: (s) => replaceIn(s),
      toObject: () => Object.assign({}, globalVars, envVars, variables)
    },
    environment: {
      get: (k) => (has(envVars, String(k)) ? envVars[String(k)] : undefined),
      set: (k, v) => {
        const key = String(k);
        const val = v === undefined || v === null ? '' : String(v);
        outEnv[key] = val;
        envVars[key] = val;
      },
      toObject: () => Object.assign({}, envVars)
    },
    globals: {
      get: (k) => (has(globalVars, String(k)) ? globalVars[String(k)] : undefined),
      set: (k, v) => {
        const key = String(k);
        const val = v === undefined || v === null ? '' : String(v);
        outGlobal[key] = val;
        globalVars[key] = val;
      },
      toObject: () => Object.assign({}, globalVars)
    },
    expect: makeExpect,
    test: (name, fn) => {
      const label = String(name || '断言');
      try {
        fn();
        addLog('log')('[PASS] ' + label);
      } catch (e) {
        const msg = e && e.message ? e.message : String(e);
        testFailures.push(label + '：' + msg);
        addLog('log')('[FAIL] ' + label + ' -> ' + msg);
      }
    }
  };
  const sandbox = {
    pm: pm,
    console: {
      log: addLog('log'),
      info: addLog('info'),
      warn: addLog('warn'),
      error: addLog('error')
    },
    crypto: nodeCrypto,
    Buffer: Buffer,
    btoa: (s) => Buffer.from(String(s), 'binary').toString('base64'),
    atob: (s) => Buffer.from(String(s), 'base64').toString('binary'),
    require: (name) => {
      const mod = String(name || '').replace(/^node:/, '');
      if (mod === 'crypto') return nodeCrypto;
      throw new Error('脚本沙箱仅支持加载 crypto 模块（用于 MD5 / HMAC / AES 等加解密），不支持：' + name);
    },
    setTimeout: setTimeout,
    clearTimeout: clearTimeout,
    setInterval: setInterval,
    clearInterval: clearInterval,
    Promise: Promise
  };
  sandbox.globalThis = sandbox;
  const context = vm.createContext(sandbox);
  try {
    let result = vm.runInContext(String(payload.script || ''), context, { timeout: 3000, filename: 'pulse-script.js' });
    if (result && typeof result.then === 'function') {
      result = await Promise.race([
        Promise.resolve(result),
        new Promise((_, reject) => setTimeout(() => reject(new Error('脚本执行超时（3 秒）')), 3000))
      ]);
    }
    const bodyOut = typeof pmRequest.body === 'string' ? pmRequest.body : JSON.stringify(pmRequest.body === undefined ? null : pmRequest.body);
    if (typeof pmRequest.body !== 'string' && headerIndex('Content-Type') < 0) {
      upsertHeader('Content-Type', 'application/json');
    }
    const reqHeadersOut = JSON.stringify(reqHeaders) !== origHeadersJson ? reqHeaders : null;
    const reqUrlOut = String(pmRequest.url) !== origUrlStr ? String(pmRequest.url) : null;
    const reqBodyOut = bodyOut !== origBodyStr ? bodyOut : null;
    const baseResult = {
      variables: outVars, setEnv: outEnv, setGlobal: outGlobal, logs: logs,
      reqHeaders: reqHeadersOut, reqUrl: reqUrlOut, reqBody: reqBodyOut
    };
    if (testFailures.length > 0) {
      baseResult.error = '断言失败 ' + testFailures.length + ' 项：' + testFailures.slice(0, 3).join('；');
      done(baseResult);
      return;
    }
    done(baseResult);
  } catch (e) {
    const msg = e && e.message ? (e.name ? e.name + ': ' + e.message : e.message) : String(e);
    done({ error: msg });
  }
}"##;

/// 将前置脚本对 headers / url / body 的修改应用到待发送请求上。
pub fn apply_request_mutations(outcome: &ScriptOutcome, target: &mut crate::models::RequestPayload) {
    if let Some(new_headers) = &outcome.req_headers {
        let next: Vec<KV> = new_headers
            .iter()
            .filter(|kv| !kv.key.trim().is_empty())
            .map(|kv| {
                let desc = target
                    .headers
                    .iter()
                    .find(|old| old.key.trim().eq_ignore_ascii_case(kv.key.trim()))
                    .map(|old| old.description.clone())
                    .unwrap_or_default();
                KV { key: kv.key.trim().to_string(), value: kv.value.clone(), description: desc, enabled: true, secret: false }
            })
            .collect();
        target.headers = next;
    }
    if let Some(url) = &outcome.req_url {
        target.url = url.clone();
    }
    if let Some(body) = &outcome.req_body {
        target.body = body.clone();
        if target.body_type.trim().is_empty() || target.body_type == "none" {
            let t = body.trim_start();
            if t.starts_with('{') || t.starts_with('[') {
                target.body_type = "json".into();
                target.body_raw_lang = "json".into();
            } else {
                target.body_type = "raw".into();
                if target.body_raw_lang.trim().is_empty() {
                    target.body_raw_lang = "plain".into();
                }
            }
        }
    }
}

fn build_payload(source: &str, ctx: &ScriptContext) -> serde_json::Value {
    let req_headers: Vec<serde_json::Value> = ctx
        .request
        .headers
        .iter()
        .filter(|kv| kv.enabled && !kv.key.trim().is_empty())
        .map(|kv| serde_json::json!({ "key": kv.key, "value": kv.value }))
        .collect();
    let response_json = match &ctx.response {
        Some(r) => {
            let hs: Vec<serde_json::Value> = r
                .headers
                .iter()
                .map(|kv| serde_json::json!({ "key": kv.key, "value": kv.value }))
                .collect();
            serde_json::json!({ "status": r.status, "headers": hs, "body": r.body })
        }
        None => serde_json::Value::Null,
    };
    serde_json::json!({
        "stage": ctx.stage,
        "script": source,
        "request": {
            "method": ctx.request.method,
            "url": ctx.request.url,
            "headers": req_headers,
            "body": ctx.request.body,
        },
        "response": response_json,
        "variables": ctx.variables,
        "envVars": ctx.env_vars,
        "globalVars": ctx.global_vars,
    })
}

fn outcome_from_parsed(parsed: ScriptOutput) -> PulseResult<ScriptOutcome> {
    if let Some(err) = parsed.error.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
        return Err(PulseError::BadInput(format!("脚本执行失败：{err}")));
    }
    Ok(ScriptOutcome {
        variables: parsed.variables,
        set_env: parsed.set_env,
        set_global: parsed.set_global,
        logs: parsed.logs,
        req_headers: parsed.req_headers,
        req_url: parsed.req_url,
        req_body: parsed.req_body,
    })
}

fn map_spawn_err(e: std::io::Error) -> PulseError {
    if e.kind() == std::io::ErrorKind::NotFound {
        PulseError::BadInput(NODE_MISSING.into())
    } else {
        PulseError::BadInput(format!("启动 Node.js 失败：{e}"))
    }
}

/// 单次拉起独立 Node 进程执行（作为兜底路径，首次冷启动或 worker 异常时使用）。
async fn execute_script_once(payload: &serde_json::Value) -> PulseResult<ScriptOutcome> {
    let input = serde_json::to_vec(payload).map_err(|e| PulseError::Json(e.to_string()))?;
    let mut cmd = tokio::process::Command::new(node_program());
    cmd.arg("-e")
        .arg(NODE_HARNESS)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .kill_on_drop(true);
    clean_node_env(&mut cmd);
    let mut child = cmd.spawn().map_err(map_spawn_err)?;
    if let Some(mut stdin) = child.stdin.take() {
        let _ = stdin.write_all(&input).await;
    }
    let output = match tokio::time::timeout(Duration::from_secs(SCRIPT_TIMEOUT_SECS), child.wait_with_output()).await {
        Ok(res) => res.map_err(|e| PulseError::BadInput(format!("脚本执行失败：{e}")))?,
        Err(_) => return Err(PulseError::BadInput(format!("脚本执行超时（{SCRIPT_TIMEOUT_SECS} 秒）"))),
    };
    let stdout = String::from_utf8_lossy(&output.stdout).trim().to_string();
    let stderr = String::from_utf8_lossy(&output.stderr).trim().to_string();
    match parse_output(&stdout) {
        Some(p) => outcome_from_parsed(p),
        None => {
            let raw_summary = if !stderr.is_empty() {
                stderr
            } else if !stdout.is_empty() {
                stdout
            } else {
                format!("退出码 {:?}", output.status.code())
            };
            Err(PulseError::BadInput(format!("脚本执行失败：{}", truncate_summary(&raw_summary, 500))))
        }
    }
}

/// 常驻 Node worker harness：按 stdin 每行一条 JSON 任务执行，stdout 每行回一条结果。
/// 每次任务仍创建全新的 vm 上下文（脚本间变量/全局对象互不污染），但复用同一个 V8 进程免冷启动。
/// 空闲 90 秒自动退出释放内存；退出时 stdin 关闭也会立即退出。
const WORKER_HARNESS: &str = r##"const vm = require('vm');
const nodeCrypto = require('crypto');
const readline = require('readline');

process.on('unhandledRejection', () => {});
process.on('uncaughtException', () => {});

function toKV(arr) {
  if (!Array.isArray(arr)) return [];
  return arr.map((h) => ({ key: h && h.key != null ? String(h.key) : '', value: h && h.value != null ? String(h.value) : '' }));
}

function stringifyArg(a) {
  if (typeof a === 'string') return a;
  try {
    const s = JSON.stringify(a);
    return s === undefined ? String(a) : s;
  } catch (e) {
    return String(a);
  }
}

async function runJob(payload) {
  const logs = [];
  const outVars = {};
  const outEnv = {};
  const outGlobal = {};
  const testFailures = [];
  const liveTimers = new Set();
  const liveIntervals = new Set();
  let raceTimer = null;
  const variables = Object.assign({}, payload.variables || {});
  const envVars = Object.assign({}, payload.envVars || {});
  const globalVars = Object.assign({}, payload.globalVars || {});
  const has = (obj, k) => Object.prototype.hasOwnProperty.call(obj, k);
  const getVar = (k) => {
    const key = String(k);
    if (has(variables, key)) return variables[key];
    if (has(envVars, key)) return envVars[key];
    if (has(globalVars, key)) return globalVars[key];
    return undefined;
  };
  const replaceIn = (str) => String(str).replace(/\{\{\s*([^{}]+?)\s*\}\}/g, (m, k) => {
    const v = getVar(k.trim());
    return v === undefined || v === null ? m : String(v);
  });
  const addLog = (level) => {
    return (...args) => {
      if (logs.length >= 200) return;
      const msg = args.map(stringifyArg).join(' ');
      logs.push(level === 'log' ? msg : '[' + level + '] ' + msg);
    };
  };
  const req = payload.request || {};
  const origHeadersJson = JSON.stringify(toKV(req.headers));
  const reqHeaders = toKV(req.headers);
  const headerIndex = (name) => {
    const lower = String(name).trim().toLowerCase();
    return reqHeaders.findIndex((h) => h.key.toLowerCase() === lower);
  };
  const upsertHeader = (key, value) => {
    const k = String(key).trim();
    if (!k) throw new Error('请求头名称不能为空');
    const idx = headerIndex(k);
    const item = { key: k, value: value === undefined || value === null ? '' : String(value) };
    if (idx >= 0) reqHeaders[idx] = item;
    else reqHeaders.push(item);
  };
  Object.defineProperties(reqHeaders, {
    upsert: { value: upsertHeader, enumerable: false },
    set: { value: upsertHeader, enumerable: false },
    add: { value: (key, value) => {
      if (key && typeof key === 'object' && value === undefined) { upsertHeader(key.key, key.value); return; }
      upsertHeader(key, value);
    }, enumerable: false },
    remove: { value: (name) => {
      for (let i = reqHeaders.length - 1; i >= 0; i--) {
        if (reqHeaders[i].key.toLowerCase() === String(name).trim().toLowerCase()) reqHeaders.splice(i, 1);
      }
    }, enumerable: false },
    get: { value: (name) => {
      const idx = headerIndex(name);
      return idx >= 0 ? reqHeaders[idx].value : undefined;
    }, enumerable: false }
  });
  const origBodyStr = req.body || '';
  const origUrlStr = req.url || '';
  const pmRequest = {
    method: req.method || '',
    url: origUrlStr,
    headers: reqHeaders,
    body: origBodyStr,
    setHeader: upsertHeader,
    getHeader: (name) => {
      const idx = headerIndex(name);
      return idx >= 0 ? reqHeaders[idx].value : undefined;
    },
    updateBody: (body) => {
      if (typeof body === 'string') { pmRequest.body = body; }
      else { pmRequest.body = JSON.stringify(body); upsertHeader('Content-Type', 'application/json'); }
    }
  };
  let pmResponse;
  if (payload.response) {
    const r = payload.response;
    const respHeaders = toKV(r.headers);
    pmResponse = {
      status: r.status, code: r.status, headers: respHeaders, body: r.body || '',
      text: () => r.body || '',
      json: () => JSON.parse(r.body || ''),
      getHeader: (name) => {
        const lower = String(name).toLowerCase();
        const hits = respHeaders.filter((h) => h.key.toLowerCase() === lower);
        if (!hits.length) return undefined;
        if (lower === 'set-cookie') return hits.map((h) => h.value).join('; ');
        return hits[0].value;
      }
    };
  }
  const makeExpect = (actual) => {
    const assertOk = (cond, msg) => { if (!cond) throw new Error(msg); };
    return {
      toBe: (expected) => assertOk(actual === expected, '期望 ' + stringifyArg(expected) + '，实际为 ' + stringifyArg(actual)),
      toEqual: (expected) => {
        const a = JSON.stringify(actual), b = JSON.stringify(expected);
        assertOk(a === b, '期望深等于 ' + b + '，实际为 ' + a);
      },
      toContain: (expected) => {
        const ok = Array.isArray(actual) ? actual.includes(expected) : String(actual).includes(String(expected));
        assertOk(ok, '期望包含 ' + stringifyArg(expected) + '，实际为 ' + stringifyArg(actual));
      },
      toBeTruthy: () => assertOk(!!actual, '期望为真值，实际为 ' + stringifyArg(actual)),
      toExist: () => assertOk(actual !== undefined && actual !== null && actual !== '', '期望存在非空值，实际为 ' + stringifyArg(actual)),
      toBeGreaterThan: (expected) => assertOk(Number(actual) > Number(expected), '期望大于 ' + expected + '，实际为 ' + actual)
    };
  };
  const pm = {
    request: pmRequest,
    response: pmResponse,
    variables: {
      get: (k) => getVar(k),
      set: (k, v) => {
        const key = String(k);
        const val = v === undefined || v === null ? '' : String(v);
        outVars[key] = val;
        variables[key] = val;
      },
      replaceIn: (s) => replaceIn(s),
      toObject: () => Object.assign({}, globalVars, envVars, variables)
    },
    environment: {
      get: (k) => (has(envVars, String(k)) ? envVars[String(k)] : undefined),
      set: (k, v) => {
        const key = String(k);
        const val = v === undefined || v === null ? '' : String(v);
        outEnv[key] = val;
        envVars[key] = val;
      },
      toObject: () => Object.assign({}, envVars)
    },
    globals: {
      get: (k) => (has(globalVars, String(k)) ? globalVars[String(k)] : undefined),
      set: (k, v) => {
        const key = String(k);
        const val = v === undefined || v === null ? '' : String(v);
        outGlobal[key] = val;
        globalVars[key] = val;
      },
      toObject: () => Object.assign({}, globalVars)
    },
    expect: makeExpect,
    test: (name, fn) => {
      const label = String(name || '断言');
      try {
        fn();
        addLog('log')('[PASS] ' + label);
      } catch (e) {
        const msg = e && e.message ? e.message : String(e);
        testFailures.push(label + '：' + msg);
        addLog('log')('[FAIL] ' + label + ' -> ' + msg);
      }
    }
  };
  const sandbox = {
    pm: pm,
    console: { log: addLog('log'), info: addLog('info'), warn: addLog('warn'), error: addLog('error') },
    crypto: nodeCrypto,
    Buffer: Buffer,
    btoa: (s) => Buffer.from(String(s), 'binary').toString('base64'),
    atob: (s) => Buffer.from(String(s), 'base64').toString('binary'),
    require: (name) => {
      const mod = String(name || '').replace(/^node:/, '');
      if (mod === 'crypto') return nodeCrypto;
      throw new Error('脚本沙箱仅支持加载 crypto 模块（用于 MD5 / HMAC / AES 等加解密），不支持：' + name);
    },
    setTimeout: (fn, ms, ...args) => {
      const h = setTimeout(fn, ms, ...args);
      liveTimers.add(h);
      return h;
    },
    clearTimeout: (h) => { liveTimers.delete(h); clearTimeout(h); },
    setInterval: (fn, ms, ...args) => {
      const h = setInterval(fn, ms, ...args);
      liveIntervals.add(h);
      return h;
    },
    clearInterval: (h) => { liveIntervals.delete(h); clearInterval(h); },
    Promise: Promise
  };
  sandbox.globalThis = sandbox;
  const context = vm.createContext(sandbox);
  try {
    let result = vm.runInContext(String(payload.script || ''), context, { timeout: 3000, filename: 'pulse-script.js' });
    if (result && typeof result.then === 'function') {
      result = await Promise.race([
        Promise.resolve(result),
        new Promise((_, reject) => {
          raceTimer = setTimeout(() => reject(new Error('脚本执行超时（3 秒）')), 3000);
        })
      ]);
    }
    const bodyOut = typeof pmRequest.body === 'string' ? pmRequest.body : JSON.stringify(pmRequest.body === undefined ? null : pmRequest.body);
    if (typeof pmRequest.body !== 'string' && headerIndex('Content-Type') < 0) {
      upsertHeader('Content-Type', 'application/json');
    }
    const reqHeadersOut = JSON.stringify(reqHeaders) !== origHeadersJson ? reqHeaders : null;
    const reqUrlOut = String(pmRequest.url) !== origUrlStr ? String(pmRequest.url) : null;
    const reqBodyOut = bodyOut !== origBodyStr ? bodyOut : null;
    const baseResult = {
      variables: outVars, setEnv: outEnv, setGlobal: outGlobal, logs: logs,
      reqHeaders: reqHeadersOut, reqUrl: reqUrlOut, reqBody: reqBodyOut
    };
    if (testFailures.length > 0) {
      baseResult.error = '断言失败 ' + testFailures.length + ' 项：' + testFailures.slice(0, 3).join('；');
      return baseResult;
    }
    return baseResult;
  } catch (e) {
    const msg = e && e.message ? (e.name ? e.name + ': ' + e.message : e.message) : String(e);
    return { error: msg };
  } finally {
    if (raceTimer !== null) { clearTimeout(raceTimer); raceTimer = null; }
    for (const h of liveTimers) { try { clearTimeout(h); } catch (_) {} }
    for (const h of liveIntervals) { try { clearInterval(h); } catch (_) {} }
    liveTimers.clear();
    liveIntervals.clear();
  }
}

let lastActivity = Date.now();
const idleWatch = setInterval(() => {
  if (Date.now() - lastActivity > 90000) process.exit(0);
}, 5000);
idleWatch.unref();
process.stdin.on('end', () => { process.exit(0); });
process.stdin.on('close', () => { process.exit(0); });

const rl = readline.createInterface({ input: process.stdin, crlfDelay: Infinity });
let queue = Promise.resolve();
rl.on('line', (line) => {
  queue = queue.then(async () => {
    const trimmed = String(line || '').trim();
    if (!trimmed) return;
    let id = null;
    let result;
    try {
      const msg = JSON.parse(trimmed);
      id = msg.id;
      lastActivity = Date.now();
      result = await runJob(msg.payload || {});
    } catch (e) {
      result = { error: String(e && e.message ? e.message : e) };
    }
    process.stdout.write(JSON.stringify({ id: id, result: result }) + '\n');
  }).catch(() => {});
});
"##;

struct WorkerConn {
    child: tokio::process::Child,
    stdin: tokio::process::ChildStdin,
    stdout: BufReader<tokio::process::ChildStdout>,
    gen: u64,
    next_id: u64,
}

impl Drop for WorkerConn {
    fn drop(&mut self) {
        let _ = self.child.start_kill();
    }
}

struct WorkerSlot {
    conn: Option<WorkerConn>,
}

static WORKER_SLOTS: OnceLock<Vec<Arc<AsyncMutex<WorkerSlot>>>> = OnceLock::new();
static POOL_CURSOR: AtomicUsize = AtomicUsize::new(0);

fn worker_slots() -> &'static [Arc<AsyncMutex<WorkerSlot>>] {
    WORKER_SLOTS
        .get_or_init(|| (0..MAX_WORKERS).map(|_| Arc::new(AsyncMutex::new(WorkerSlot { conn: None }))).collect())
        .as_slice()
}

async fn spawn_worker_conn() -> PulseResult<WorkerConn> {
    let mut cmd = tokio::process::Command::new(node_program());
    cmd.arg("-e")
        .arg(WORKER_HARNESS)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .kill_on_drop(true);
    clean_node_env(&mut cmd);
    let mut child = cmd.spawn().map_err(map_spawn_err)?;
    let stdin = match child.stdin.take() {
        Some(s) => s,
        None => {
            let _ = child.start_kill();
            return Err(PulseError::BadInput("无法获取 Node worker 输入管道".into()));
        }
    };
    let stdout = match child.stdout.take() {
        Some(s) => s,
        None => {
            let _ = child.start_kill();
            return Err(PulseError::BadInput("无法获取 Node worker 输出管道".into()));
        }
    };
    Ok(WorkerConn {
        child,
        stdin,
        stdout: BufReader::new(stdout),
        gen: NODE_GENERATION.load(Ordering::Relaxed),
        next_id: 1,
    })
}

enum PoolCallError {
    /// 脚本超时：worker 已销毁，不能盲目重跑（避免慢脚本再跑一遍）
    Timeout,
    /// 进程/管道类异常：可回退到单次独立进程执行
    Infra,
    Script(PulseError),
}

async fn call_on_slot(slot: &Arc<AsyncMutex<WorkerSlot>>, payload: &serde_json::Value) -> Result<ScriptOutcome, PoolCallError> {
    let mut guard = slot.lock().await;
    let cur_gen = NODE_GENERATION.load(Ordering::Relaxed);
    let alive = match guard.conn.as_mut() {
        Some(c) if c.gen == cur_gen => matches!(c.child.try_wait(), Ok(None)),
        _ => false,
    };
    if !alive {
        guard.conn = None;
        match spawn_worker_conn().await {
            Ok(c) => guard.conn = Some(c),
            Err(e) => return Err(PoolCallError::Script(e)),
        }
    }
    let conn = guard.conn.as_mut().unwrap();
    let req_id = conn.next_id;
    conn.next_id = conn.next_id.wrapping_add(1).max(1);
    let line = match serde_json::to_vec(&serde_json::json!({ "id": req_id, "payload": payload })) {
        Ok(mut v) => {
            v.push(b'\n');
            v
        }
        Err(_) => return Err(PoolCallError::Infra),
    };
    let write_ok = async {
        if conn.stdin.write_all(&line).await.is_err() {
            return false;
        }
        conn.stdin.flush().await.is_ok()
    };
    if !write_ok.await {
        guard.conn = None;
        return Err(PoolCallError::Infra);
    }
    let mut out_line = String::new();
    let read_res = tokio::time::timeout(Duration::from_secs(SCRIPT_TIMEOUT_SECS), conn.stdout.read_line(&mut out_line)).await;
    match read_res {
        Err(_) => {
            guard.conn = None;
            Err(PoolCallError::Timeout)
        }
        Ok(Err(_)) => {
            guard.conn = None;
            Err(PoolCallError::Infra)
        }
        Ok(Ok(0)) => {
            guard.conn = None;
            Err(PoolCallError::Infra)
        }
        Ok(Ok(_)) => {
            let parsed: serde_json::Result<serde_json::Value> = serde_json::from_str(out_line.trim());
            match parsed {
                Ok(val) if val.get("id").and_then(|v| v.as_u64()) == Some(req_id) => {
                    let result_val = val.get("result").cloned().unwrap_or(serde_json::Value::Null);
                    let sp: Result<ScriptOutput, _> = serde_json::from_value(result_val);
                    match sp {
                        Ok(sp) => outcome_from_parsed(sp).map_err(PoolCallError::Script),
                        Err(_) => Err(PoolCallError::Infra),
                    }
                }
                _ => Err(PoolCallError::Infra),
            }
        }
    }
}

async fn execute_script_pool(payload: &serde_json::Value) -> PulseResult<ScriptOutcome> {
    let slots = worker_slots();
    let start = POOL_CURSOR.fetch_add(1, Ordering::Relaxed) % MAX_WORKERS;
    // 优先抢占空闲 worker，都忙时按轮转索引排队等待（最多 4 个并发 worker，内存占用可控）
    let mut chosen = None;
    for i in 0..MAX_WORKERS {
        let idx = (start + i) % MAX_WORKERS;
        if let Ok(g) = slots[idx].try_lock() {
            drop(g);
            chosen = Some(idx);
            break;
        }
    }
    let idx = chosen.unwrap_or(start);
    match call_on_slot(&slots[idx], payload).await {
        Ok(out) => Ok(out),
        Err(PoolCallError::Script(e)) => Err(e),
        Err(PoolCallError::Timeout) => Err(PulseError::BadInput(format!("脚本执行超时（{SCRIPT_TIMEOUT_SECS} 秒）"))),
        Err(PoolCallError::Infra) => {
            // worker 崩溃或协议异常（极少见）：回退到独立单次进程保证结果可用
            execute_script_once(payload).await
        }
    }
}

/// 脚本引擎选择：默认内置 QuickJS；设置环境变量 `PULSE_SCRIPT_ENGINE=node` 时切回本机 Node worker 池。
pub fn engine_uses_embedded() -> bool {
    match std::env::var("PULSE_SCRIPT_ENGINE") {
        Ok(v) => !v.trim().eq_ignore_ascii_case("node"),
        Err(_) => true,
    }
}

pub async fn execute_script(source: &str, ctx: &ScriptContext) -> PulseResult<ScriptOutcome> {
    if source.trim().is_empty() {
        return Ok(ScriptOutcome::default());
    }
    let payload = build_payload(source, ctx);
    if engine_uses_embedded() {
        let input = payload.clone();
        let text = tokio::task::spawn_blocking(move || crate::js_engine::run(&input))
            .await
            .map_err(|e| PulseError::Other(format!("脚本执行线程异常：{e}")))??;
        let parsed: ScriptOutput = serde_json::from_str(&text)
            .map_err(|e| PulseError::Other(format!("脚本结果解析失败：{e}")))?;
        return outcome_from_parsed(parsed);
    }
    execute_script_pool(&payload).await
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::models::{ApiSpec, AuthConfig, Project};

    fn setup() -> Connection {
        let conn = Connection::open_in_memory().unwrap();
        conn.execute_batch("PRAGMA foreign_keys = ON;").unwrap();
        db::init(&conn).unwrap();
        let p = Project {
            id: "p1".into(),
            name: "演示项目".into(),
            description: String::new(),
            icon: String::new(),
            created_at: 1,
            updated_at: 1,
            interface_count: 0,
            environment_count: 0,
        };
        db::insert_project(&conn, &p).unwrap();
        let mut spec = ApiSpec {
            design_params: Default::default(),
            id: "i1".into(),
            project_id: "p1".into(),
            folder_id: None,
            name: "接口".into(),
            method: "GET".into(),
            url: "https://example.com".into(),
            params: vec![],
            headers: vec![],
            auth: AuthConfig::default(),
            body_type: "none".into(),
            body: String::new(),
            body_raw_lang: String::new(),
            body_fields: vec![],
            body_file: String::new(),
            graphql_variables: String::new(),
            description: String::new(),
            req_timeout_ms: None,
            req_follow_redirects: None,
            req_ssl_verify: None,
            status: String::new(),
            tags: vec![],
            owner: String::new(),
            created_at: 1,
            updated_at: 1,
        };
        db::upsert_interface(&conn, &mut spec).unwrap();
        conn
    }

    fn node_available() -> bool {
        std::process::Command::new("node")
            .arg("--version")
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status()
            .map(|s| s.success())
            .unwrap_or(false)
    }

    fn context(stage: &str) -> ScriptContext {
        let mut variables = HashMap::new();
        variables.insert("base".to_string(), "42".to_string());
        let mut env_vars = HashMap::new();
        env_vars.insert("host".to_string(), "example.com".to_string());
        let mut global_vars = HashMap::new();
        global_vars.insert("gkey".to_string(), "gval".to_string());
        ScriptContext {
            stage: stage.to_string(),
            request: ScriptRequest {
                method: "GET".into(),
                url: "https://example.com/api/{{base}}".into(),
                headers: vec![KV::pair("X-Token", "t-1")],
                body: String::new(),
            },
            response: None,
            variables,
            env_vars,
            global_vars,
        }
    }

    #[test]
    fn scripts_crud_and_validation() {
        let conn = setup();

        // 无记录时返回默认
        let empty = get_scripts(&conn, "i1").unwrap();
        assert_eq!(empty.interface_id, "i1");
        assert_eq!(empty.pre_script, "");
        assert_eq!(empty.post_script, "");
        assert_eq!(empty.updated_at, 0);

        // 校验
        let bad = InterfaceScripts { interface_id: "  ".into(), pre_script: String::new(), post_script: String::new(), updated_at: 0 };
        let err = save_scripts(&conn, bad, 100).unwrap_err();
        assert!(err.to_string().contains("接口 ID 不能为空"), "{err}");
        let ghost = InterfaceScripts { interface_id: "ghost".into(), pre_script: String::new(), post_script: String::new(), updated_at: 0 };
        let err = save_scripts(&conn, ghost, 100).unwrap_err();
        assert!(matches!(err, PulseError::NotFound(_)), "{err}");
        let too_long = InterfaceScripts {
            interface_id: "i1".into(),
            pre_script: "a".repeat(MAX_SCRIPT_CHARS + 1),
            post_script: String::new(),
            updated_at: 0,
        };
        let err = save_scripts(&conn, too_long, 100).unwrap_err();
        assert!(err.to_string().contains("前置脚本不能超过"), "{err}");
        let too_long_post = InterfaceScripts {
            interface_id: "i1".into(),
            pre_script: String::new(),
            post_script: "b".repeat(MAX_SCRIPT_CHARS + 1),
            updated_at: 0,
        };
        let err = save_scripts(&conn, too_long_post, 100).unwrap_err();
        assert!(err.to_string().contains("后置脚本不能超过"), "{err}");

        // 新增 / 读取 / 更新
        let saved = save_scripts(
            &conn,
            InterfaceScripts {
                interface_id: " i1 ".into(),
                pre_script: "console.log(pm.request.url);".into(),
                post_script: "pm.environment.set('a','1');".into(),
                updated_at: 0,
            },
            1_000,
        )
        .unwrap();
        assert_eq!(saved.interface_id, "i1");
        assert_eq!(saved.updated_at, 1_000);
        let got = get_scripts(&conn, "i1").unwrap();
        assert_eq!(got.pre_script, "console.log(pm.request.url);");
        assert_eq!(got.post_script, "pm.environment.set('a','1');");
        assert_eq!(got.updated_at, 1_000);

        let updated = save_scripts(
            &conn,
            InterfaceScripts { interface_id: "i1".into(), pre_script: "".into(), post_script: "x();".into(), updated_at: 0 },
            2_000,
        )
        .unwrap();
        assert_eq!(updated.updated_at, 2_000);
        let got2 = get_scripts(&conn, "i1").unwrap();
        assert_eq!(got2.pre_script, "");
        assert_eq!(got2.post_script, "x();");
        assert_eq!(got2.updated_at, 2_000);
    }

    #[tokio::test]
    async fn empty_script_returns_default_without_node() {
        let outcome = execute_script("   \n\t ", &context("pre")).await.unwrap();
        assert!(outcome.variables.is_empty());
        assert!(outcome.set_env.is_empty());
        assert!(outcome.set_global.is_empty());
        assert!(outcome.logs.is_empty());
    }

    #[tokio::test]
    async fn pre_script_sets_variables_reads_request_and_logs() {
        if !node_available() {
            eprintln!("跳过：本机未找到 node");
            return;
        }
        let source = r#"
            const t = pm.variables.get('base');
            pm.variables.set('token', 'abc-' + t);
            pm.variables.set('inUrl', pm.variables.replaceIn(pm.request.url));
            console.log('pre', pm.request.method, pm.request.getHeader('X-Token'));
            console.info('base is', t);
            if (pm.response !== undefined) { throw new Error('pre 阶段不应有 response'); }
        "#;
        let outcome = execute_script(source, &context("pre")).await.unwrap();
        assert_eq!(outcome.variables.get("token").map(String::as_str), Some("abc-42"));
        assert_eq!(outcome.variables.get("inUrl").map(String::as_str), Some("https://example.com/api/42"));
        assert!(outcome.set_env.is_empty());
        assert_eq!(outcome.logs.len(), 2, "{:?}", outcome.logs);
        assert_eq!(outcome.logs[0], "pre GET t-1");
        assert_eq!(outcome.logs[1], "[info] base is 42");
    }

    #[tokio::test]
    async fn post_script_reads_response_json_and_writes_env_and_globals() {
        if !node_available() {
            eprintln!("跳过：本机未找到 node");
            return;
        }
        let mut ctx = context("post");
        ctx.response = Some(ScriptResponse {
            status: 200,
            headers: vec![KV::pair("Content-Type", "application/json")],
            body: r#"{"id":"u-9","name":"张三","n":3}"#.into(),
        });
        let source = r#"
            const j = pm.response.json();
            pm.environment.set('uid', j.id);
            pm.globals.set('uname', j.name);
            pm.variables.set('local', String(j.n));
            console.log('status', pm.response.status, pm.response.getHeader('content-type'), pm.environment.get('host'));
        "#;
        let outcome = execute_script(source, &ctx).await.unwrap();
        assert_eq!(outcome.set_env.get("uid").map(String::as_str), Some("u-9"));
        assert_eq!(outcome.set_global.get("uname").map(String::as_str), Some("张三"));
        assert_eq!(outcome.variables.get("local").map(String::as_str), Some("3"));
        assert_eq!(outcome.logs.len(), 1);
        assert_eq!(outcome.logs[0], "status 200 application/json example.com");
    }

    #[tokio::test]
    async fn async_script_result_is_awaited() {
        if !node_available() {
            eprintln!("跳过：本机未找到 node");
            return;
        }
        let source = r#"
            (async () => {
                await Promise.resolve();
                pm.variables.set('asyncVar', 'done');
                console.log('async ok');
            })();
        "#;
        let outcome = execute_script(source, &context("pre")).await.unwrap();
        assert_eq!(outcome.variables.get("asyncVar").map(String::as_str), Some("done"));
        assert_eq!(outcome.logs, vec!["async ok".to_string()]);
    }

    #[tokio::test]
    async fn syntax_and_runtime_errors_are_reported() {
        if !node_available() {
            eprintln!("跳过：本机未找到 node");
            return;
        }
        let err = execute_script("function ( {", &context("pre")).await.unwrap_err();
        let msg = err.to_string();
        assert!(msg.contains("脚本执行失败"), "{msg}");
        assert!(matches!(err, PulseError::BadInput(_)), "{msg}");

        let err = execute_script("throw new Error('炸了');", &context("pre")).await.unwrap_err();
        let msg = err.to_string();
        assert!(msg.contains("脚本执行失败") && msg.contains("炸了"), "{msg}");

        // 沙箱不提供 require / process
        let err = execute_script("require('fs');", &context("pre")).await.unwrap_err();
        assert!(err.to_string().contains("脚本执行失败"), "{err}");
        let err = execute_script("process.exit(1);", &context("pre")).await.unwrap_err();
        assert!(err.to_string().contains("脚本执行失败"), "{err}");
    }

    #[tokio::test]
    async fn pre_script_mutates_headers_body_url_and_crypto() {
        let ctx = ScriptContext {
            stage: "pre".into(),
            request: ScriptRequest {
                method: "POST".into(),
                url: "http://example.com/api/order".into(),
                headers: vec![KV::pair("Content-Type", "application/json")],
                body: "{\"a\":1}".into(),
            },
            response: None,
            variables: HashMap::new(),
            env_vars: HashMap::new(),
            global_vars: HashMap::new(),
        };
        let code = r#"
const ts = '1700000000000';
const sign = crypto.createHash('md5').update('abc' + ts).digest('hex');
pm.request.headers.upsert('X-Sign', sign);
pm.request.setHeader('Authorization', 'Bearer tk-123');
pm.request.updateBody({ a: 2, sign: sign });
pm.request.url = 'http://example.com/api/order/v2';
"#;
        let out = execute_script(code, &ctx).await.unwrap();
        let headers = out.req_headers.clone().expect("headers should change");
        assert!(headers.iter().any(|h| h.key == "X-Sign" && h.value.len() == 32));
        assert!(headers.iter().any(|h| h.key == "Authorization" && h.value == "Bearer tk-123"));
        assert!(headers.iter().any(|h| h.key.to_lowercase() == "content-type"));
        let expected_body = format!("{{\"a\":2,\"sign\":\"{}\"}}", headers.iter().find(|h| h.key == "X-Sign").unwrap().value);
        assert_eq!(out.req_url.as_deref(), Some("http://example.com/api/order/v2"));
        assert_eq!(out.req_body.as_deref(), Some(expected_body.as_str()));
        assert!(execute_script("pm.variables.set('x', 1);", &ctx).await.unwrap().req_headers.is_none());
    }

    #[tokio::test]
    async fn hmac_buffer_and_pm_test_assertions() {
        let ctx = ScriptContext::default();
        let ok_code = r#"
const crypto = require('node:crypto');
const hmac = crypto.createHmac('sha256', 'secret').update('hello').digest('hex');
const b64 = Buffer.from('hi').toString('base64');
pm.test('hmac 长度 64', () => pm.expect(hmac.length).toBe(64));
pm.test('base64 编码正确', () => pm.expect(b64).toBe('aGk='));
"#;
        let ok = execute_script(ok_code, &ctx).await.unwrap();
        assert!(ok.logs.iter().any(|l| l.contains("[PASS]")));

        let bad = execute_script("pm.test('业务码校验', () => pm.expect(500).toBe(200));", &ctx).await.unwrap_err();
        assert!(bad.to_string().contains("断言失败"), "{bad}");
    }

    #[test]
    fn resolve_node_program_prefers_custom_then_env() {
        assert_eq!(resolve_node_program("  D:\\tools\\node.exe "), "D:\\tools\\node.exe");
        assert_eq!(resolve_node_program("   "), resolve_node_program(""));
    }

    #[tokio::test]
    async fn worker_pool_isolates_contexts_and_cleans_timers_and_recovers() {
        if !node_available() {
            eprintln!("跳过：本机未找到 node");
            return;
        }
        // 同一 worker 多次执行：沙箱全局对象不串数据，未清理的 setInterval 不会泄漏到后续任务
        let s1 = "globalThis.__leak = 'x'; setInterval(() => { globalThis.__leak2 = 'y'; }, 5); pm.variables.set('n', '1');";
        let out1 = execute_script(s1, &context("pre")).await.unwrap();
        assert_eq!(out1.variables.get("n").map(String::as_str), Some("1"));

        for i in 0..6 {
            let s = format!("if (typeof globalThis.__leak !== 'undefined') throw new Error('上下文泄漏'); pm.variables.set('round', '{}');", i);
            let out = execute_script(&s, &context("pre")).await.unwrap();
            assert_eq!(out.variables.get("round").map(String::as_str), Some(i.to_string().as_str()));
        }

        // 死循环脚本触发超时错误后，worker/兜底路径仍可正常执行后续脚本
        let err = execute_script("while (true) {}", &context("pre")).await.unwrap_err();
        assert!(err.to_string().contains("超时") || err.to_string().contains("timed out"), "{err}");
        let after = execute_script("pm.variables.set('alive', 'yes');", &context("pre")).await.unwrap();
        assert_eq!(after.variables.get("alive").map(String::as_str), Some("yes"));

        // 8 个并发脚本在受限 worker 池下全部正确完成
        let mut set = tokio::task::JoinSet::new();
        for i in 0..8 {
            set.spawn(async move {
                let code = format!("(async () => {{ await new Promise(r => setTimeout(r, 20)); pm.variables.set('idx', '{}'); }})();", i);
                let out = execute_script(&code, &context("pre")).await.unwrap();
                out.variables.get("idx").cloned()
            });
        }
        let mut seen = Vec::new();
        while let Some(joined) = set.join_next().await {
            seen.push(joined.unwrap().unwrap_or_default());
        }
        seen.sort();
        assert_eq!(seen, (0..8).map(|i| i.to_string()).collect::<Vec<_>>());
    }
}
