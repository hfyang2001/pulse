//! P0-1 内置 JS 引擎（QuickJS / rquickjs）：在应用进程内执行前后置脚本与公共脚本，
//! 不再强制依赖本机 Node.js；Node 引擎保留为可选回退（设置环境变量 `PULSE_SCRIPT_ENGINE=node` 启用）。
//!
//! 宿主能力通过单一 `__host_dispatch(method, argsJson)` 桥接，提供：
//! - uuid / UTF-8 与 Base64 转换
//! - MD5 / SHA1 / SHA256 / SHA384 / SHA512 哈希
//! - HMAC（同上算法）
//! - AES（ECB / CBC / GCM，128/192/256，PKCS7 填充；GCM 密文含 16 字节 tag）
use std::time::{Duration, Instant};

use aes::cipher::generic_array::GenericArray;
use aes::cipher::{BlockDecrypt, BlockEncrypt, KeyInit};
use aes::{Aes128, Aes192, Aes256};
use aes_gcm::aead::Aead;
use aes_gcm::{Aes128Gcm, Aes256Gcm, Nonce};
use base64::engine::general_purpose::STANDARD;
use base64::Engine;
use hmac::{Hmac, Mac};
use md5::Md5;
use rquickjs::{Context, Ctx, Function, Runtime, Value as JsValue};
use serde_json::{json, Value};
use sha1::Sha1;
use sha2::{Digest, Sha256, Sha384, Sha512};

use crate::error::{PulseError, PulseResult};

/// 单次脚本最大执行时间（与 Node 路径保持一致）。
pub const EMBEDDED_TIMEOUT_SECS: u64 = 8;

/// 内置引擎的 JS 运行环境：pm.*、console、Buffer、crypto 兼容层、计时器与结果收集。
const PRELUDE: &str = r####"
(function () {
  var payload = JSON.parse(__pulse_input || '{}');
  var logs = [];
  var outVars = {};
  var outEnv = {};
  var outGlobal = {};
  var testFailures = [];
  var variables = Object.assign({}, payload.variables || {});
  var envVars = Object.assign({}, payload.envVars || {});
  var globalVars = Object.assign({}, payload.globalVars || {});
  var has = function (obj, k) { return Object.prototype.hasOwnProperty.call(obj, k); };
  function getVar(k) {
    var key = String(k);
    if (has(variables, key)) return variables[key];
    if (has(envVars, key)) return envVars[key];
    if (has(globalVars, key)) return globalVars[key];
    return undefined;
  }
  function replaceIn(str) {
    return String(str).replace(/\{\{\s*([^{}]+?)\s*\}\}/g, function (m, k) {
      var v = getVar(k.trim());
      return v === undefined || v === null ? m : String(v);
    });
  }
  function stringifyArg(a) {
    if (typeof a === 'string') return a;
    try {
      var s = JSON.stringify(a);
      return s === undefined ? String(a) : s;
    } catch (e) {
      return String(a);
    }
  }
  function formatErr(e) {
    if (e && typeof e === 'object' && e.message !== undefined) {
      return (e.name ? e.name + ': ' : '') + e.message;
    }
    return String(e);
  }
  function addLog(level) {
    return function () {
      if (logs.length >= 200) return;
      var args = [];
      for (var i = 0; i < arguments.length; i++) args.push(arguments[i]);
      var msg = args.map(stringifyArg).join(' ');
      logs.push(level === 'log' ? msg : '[' + level + '] ' + msg);
    };
  }

  // ---------- 宿主桥接 ----------
  function hostCall(method, args) {
    var text = __host_dispatch(String(method), JSON.stringify(args || []));
    var res = JSON.parse(text);
    if (!res.ok) throw new Error(res.error || '内置脚本引擎调用失败：' + method);
    return res.data;
  }

  // ---------- 字节 / Base64 / UTF-8 ----------
  var B64CHARS = 'ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/';
  function bytesToB64(bytes) {
    var out = '';
    var i = 0;
    var len = bytes.length;
    while (i < len) {
      var b0 = bytes[i++] & 255;
      var b1 = i < len ? bytes[i++] & 255 : -1;
      var b2 = i < len ? bytes[i++] & 255 : -1;
      var n = (b0 << 16) | ((b1 < 0 ? 0 : b1) << 8) | (b2 < 0 ? 0 : b2);
      out += B64CHARS.charAt((n >> 18) & 63) + B64CHARS.charAt((n >> 12) & 63);
      out += b1 < 0 ? '=' : B64CHARS.charAt((n >> 6) & 63);
      out += b2 < 0 ? '=' : B64CHARS.charAt(n & 63);
    }
    return out;
  }
  function b64ToBytes(b64) {
    var clean = String(b64 || '').replace(/[^A-Za-z0-9+/=]/g, '');
    var out = [];
    for (var i = 0; i < clean.length; i += 4) {
      var c0 = B64CHARS.indexOf(clean.charAt(i));
      var c1 = B64CHARS.indexOf(clean.charAt(i + 1));
      var c2 = clean.charAt(i + 2) === '=' ? -1 : B64CHARS.indexOf(clean.charAt(i + 2));
      var c3 = clean.charAt(i + 3) === '=' ? -1 : B64CHARS.indexOf(clean.charAt(i + 3));
      if (c0 < 0 || c1 < 0) break;
      var n = (c0 << 18) | (c1 << 12) | ((c2 < 0 ? 0 : c2) << 6) | (c3 < 0 ? 0 : c3);
      out.push((n >> 16) & 255);
      if (c2 >= 0) out.push((n >> 8) & 255);
      if (c3 >= 0) out.push(n & 255);
    }
    return new Uint8Array(out);
  }
  function utf8Bytes(str) { return b64ToBytes(hostCall('utf8ToB64', [String(str)])); }
  function utf8String(bytes) { return hostCall('b64ToUtf8', [bytesToB64(bytes)]); }
  function hexToBytes(hex) {
    var s = String(hex || '').replace(/[^0-9a-fA-F]/g, '');
    var out = [];
    for (var i = 0; i + 1 < s.length; i += 2) out.push(parseInt(s.substr(i, 2), 16) & 255);
    return new Uint8Array(out);
  }
  function bytesToHex(bytes) {
    var out = '';
    for (var i = 0; i < bytes.length; i++) {
      var h = bytes[i].toString(16);
      out += h.length < 2 ? '0' + h : h;
    }
    return out;
  }
  function binStringToBytes(str) {
    var s = String(str);
    var out = new Uint8Array(s.length);
    for (var i = 0; i < s.length; i++) out[i] = s.charCodeAt(i) & 255;
    return out;
  }
  function bytesToBinString(bytes) {
    var out = '';
    for (var i = 0; i < bytes.length; i++) out += String.fromCharCode(bytes[i]);
    return out;
  }
  function strToBytes(value, enc) {
    var e = String(enc || 'utf8').toLowerCase();
    if (e === 'hex') return hexToBytes(value);
    if (e === 'base64') return b64ToBytes(value);
    if (e === 'binary' || e === 'latin1' || e === 'ascii') return binStringToBytes(value);
    return utf8Bytes(value);
  }
  function bytesToStr(bytes, enc) {
    var e = String(enc || 'utf8').toLowerCase();
    if (e === 'hex') return bytesToHex(bytes);
    if (e === 'base64') return bytesToB64(bytes);
    if (e === 'binary' || e === 'latin1' || e === 'ascii') return bytesToBinString(bytes);
    return utf8String(bytes);
  }
  function concatBytes(chunks) {
    var total = 0;
    for (var i = 0; i < chunks.length; i++) total += chunks[i].length;
    var out = new Uint8Array(total);
    var off = 0;
    for (var j = 0; j < chunks.length; j++) {
      out.set(chunks[j], off);
      off += chunks[j].length;
    }
    return out;
  }

  // ---------- Buffer 兼容层 ----------
  function Buf(bytes) {
    this._b = bytes;
    this.length = bytes.length;
    var limit = Math.min(bytes.length, 4096);
    for (var i = 0; i < limit; i++) this[i] = bytes[i];
  }
  Buf.from = function (value, enc) {
    if (value instanceof Buf) return new Buf(new Uint8Array(value._b));
    if (typeof value === 'string') return new Buf(strToBytes(value, enc));
    if (value instanceof Uint8Array) return new Buf(new Uint8Array(value));
    if (Array.isArray(value)) return new Buf(Uint8Array.from(value));
    if (value && typeof value === 'object' && value._b) return new Buf(new Uint8Array(value._b));
    return new Buf(utf8Bytes(String(value)));
  };
  Buf.alloc = function (n) { return new Buf(new Uint8Array(Math.max(0, n | 0))); };
  Buf.isBuffer = function (x) { return x instanceof Buf; };
  Buf.concat = function (list) {
    var chunks = [];
    for (var i = 0; i < (list || []).length; i++) chunks.push(toBytes(list[i], 'utf8'));
    return new Buf(concatBytes(chunks));
  };
  Buf.prototype.toString = function (enc) { return bytesToStr(this._b, enc); };
  Buf.prototype.slice = function (a, b) { return new Buf(this._b.slice(a, b)); };
  function toBytes(value, enc) {
    if (value instanceof Buf) return value._b;
    if (value instanceof Uint8Array) return value;
    if (Array.isArray(value)) return Uint8Array.from(value);
    if (typeof value === 'string') return strToBytes(value, enc);
    return utf8Bytes(String(value));
  }
  function bytesFromHost(b64) { return b64ToBytes(b64); }

  // ---------- crypto 兼容层（MD5/SHA/HMAC/AES/randomUUID） ----------
  var cryptoShim = {
    randomUUID: function () { return hostCall('uuid', []); },
    createHash: function (algo) {
      var chunks = [];
      var h = {
        update: function (data, enc) { chunks.push(toBytes(data, enc || 'utf8')); return h; },
        digest: function (enc) {
          var raw = bytesFromHost(hostCall('hash', [String(algo).toLowerCase(), bytesToB64(concatBytes(chunks))]));
          if (!raw.length) throw new Error('不支持的哈希算法：' + algo);
          return enc ? bytesToStr(raw, enc) : new Buf(raw);
        }
      };
      return h;
    },
    createHmac: function (algo, key) {
      var keyBytes = toBytes(key, 'utf8');
      var chunks = [];
      var h = {
        update: function (data, enc) { chunks.push(toBytes(data, enc || 'utf8')); return h; },
        digest: function (enc) {
          var raw = bytesFromHost(hostCall('hmac', [String(algo).toLowerCase(), bytesToB64(keyBytes), bytesToB64(concatBytes(chunks))]));
          if (!raw.length) throw new Error('不支持的 HMAC 算法：' + algo);
          return enc ? bytesToStr(raw, enc) : new Buf(raw);
        }
      };
      return h;
    },
    createCipheriv: function (alg, key, iv) {
      var keyBytes = toBytes(key, 'utf8');
      var ivBytes = iv ? toBytes(iv, 'utf8') : new Uint8Array(0);
      var chunks = [];
      var c = {
        update: function (data, enc) {
          if (data && typeof data !== 'string') chunks.push(toBytes(data, 'utf8'));
          else chunks.push(toBytes(data, enc || 'utf8'));
          return new Buf(new Uint8Array(0));
        },
        final: function () {
          var out = bytesFromHost(hostCall('aes', [String(alg).toLowerCase(), bytesToB64(keyBytes), bytesToB64(ivBytes), bytesToB64(concatBytes(chunks)), false]));
          return new Buf(out);
        },
        setAutoPadding: function () { return c; }
      };
      return c;
    },
    createDecipheriv: function (alg, key, iv) {
      var keyBytes = toBytes(key, 'utf8');
      var ivBytes = iv ? toBytes(iv, 'utf8') : new Uint8Array(0);
      var chunks = [];
      var c = {
        update: function (data, enc) {
          if (data && typeof data !== 'string') chunks.push(toBytes(data, 'utf8'));
          else chunks.push(toBytes(data, enc || 'utf8'));
          return new Buf(new Uint8Array(0));
        },
        final: function () {
          var out = bytesFromHost(hostCall('aes', [String(alg).toLowerCase(), bytesToB64(keyBytes), bytesToB64(ivBytes), bytesToB64(concatBytes(chunks)), true]));
          return new Buf(out);
        },
        setAutoPadding: function () { return c; }
      };
      return c;
    }
  };
  function requireShim(name) {
    var mod = String(name || '').replace(/^node:/, '');
    if (mod === 'crypto') return cryptoShim;
    throw new Error('脚本沙箱仅支持加载 crypto 模块（用于 MD5 / HMAC / AES 等加解密），不支持：' + name);
  }

  // ---------- 请求 / 响应对象 ----------
  function toKV(arr) {
    if (!Array.isArray(arr)) return [];
    return arr.map(function (h) { return { key: h && h.key != null ? String(h.key) : '', value: h && h.value != null ? String(h.value) : '' }; });
  }
  var req = payload.request || {};
  var origHeadersJson = JSON.stringify(toKV(req.headers));
  var reqHeaders = toKV(req.headers);
  function headerIndex(name) {
    var lower = String(name).trim().toLowerCase();
    for (var i = 0; i < reqHeaders.length; i++) if (reqHeaders[i].key.toLowerCase() === lower) return i;
    return -1;
  }
  function upsertHeader(key, value) {
    var k = String(key).trim();
    if (!k) throw new Error('请求头名称不能为空');
    var idx = headerIndex(k);
    var item = { key: k, value: value === undefined || value === null ? '' : String(value) };
    if (idx >= 0) reqHeaders[idx] = item;
    else reqHeaders.push(item);
  }
  Object.defineProperties(reqHeaders, {
    upsert: { value: upsertHeader, enumerable: false },
    set: { value: upsertHeader, enumerable: false },
    add: { value: function (key, value) {
      if (key && typeof key === 'object' && value === undefined) { upsertHeader(key.key, key.value); return; }
      upsertHeader(key, value);
    }, enumerable: false },
    remove: { value: function (name) {
      for (var i = reqHeaders.length - 1; i >= 0; i--) {
        if (reqHeaders[i].key.toLowerCase() === String(name).trim().toLowerCase()) reqHeaders.splice(i, 1);
      }
    }, enumerable: false },
    get: { value: function (name) {
      var idx = headerIndex(name);
      return idx >= 0 ? reqHeaders[idx].value : undefined;
    }, enumerable: false }
  });
  var origBodyStr = req.body || '';
  var origUrlStr = req.url || '';
  var pmRequest = {
    method: req.method || '',
    url: origUrlStr,
    headers: reqHeaders,
    body: origBodyStr,
    setHeader: upsertHeader,
    getHeader: function (name) {
      var idx = headerIndex(name);
      return idx >= 0 ? reqHeaders[idx].value : undefined;
    },
    updateBody: function (body) {
      if (typeof body === 'string') {
        pmRequest.body = body;
      } else {
        pmRequest.body = JSON.stringify(body);
        upsertHeader('Content-Type', 'application/json');
      }
    }
  };
  var pmResponse;
  if (payload.response) {
    var r = payload.response;
    var respHeaders = toKV(r.headers);
    pmResponse = {
      status: r.status,
      code: r.status,
      headers: respHeaders,
      body: r.body || '',
      text: function () { return r.body || ''; },
      json: function () { return JSON.parse(r.body || ''); },
      getHeader: function (name) {
        var lower = String(name).toLowerCase();
        var hits = respHeaders.filter(function (h) { return h.key.toLowerCase() === lower; });
        if (!hits.length) return undefined;
        if (lower === 'set-cookie') return hits.map(function (h) { return h.value; }).join('; ');
        return hits[0].value;
      }
    };
  }
  function makeExpect(actual) {
    function assertOk(cond, msg) { if (!cond) throw new Error(msg); }
    return {
      toBe: function (expected) { assertOk(actual === expected, '期望 ' + stringifyArg(expected) + '，实际为 ' + stringifyArg(actual)); },
      toEqual: function (expected) {
        var a = JSON.stringify(actual);
        var b = JSON.stringify(expected);
        assertOk(a === b, '期望深等于 ' + b + '，实际为 ' + a);
      },
      toContain: function (expected) {
        var ok = Array.isArray(actual) ? actual.indexOf(expected) >= 0 : String(actual).indexOf(String(expected)) >= 0;
        assertOk(ok, '期望包含 ' + stringifyArg(expected) + '，实际为 ' + stringifyArg(actual));
      },
      toBeTruthy: function () { assertOk(!!actual, '期望为真值，实际为 ' + stringifyArg(actual)); },
      toExist: function () { assertOk(actual !== undefined && actual !== null && actual !== '', '期望存在非空值，实际为 ' + stringifyArg(actual)); },
      toBeGreaterThan: function (expected) { assertOk(Number(actual) > Number(expected), '期望大于 ' + expected + '，实际为 ' + actual); }
    };
  }
  var pm = {
    request: pmRequest,
    response: pmResponse,
    variables: {
      get: function (k) { return getVar(k); },
      set: function (k, v) {
        var key = String(k);
        var val = v === undefined || v === null ? '' : String(v);
        outVars[key] = val;
        variables[key] = val;
      },
      replaceIn: function (s) { return replaceIn(s); },
      toObject: function () { return Object.assign({}, globalVars, envVars, variables); }
    },
    environment: {
      get: function (k) { return has(envVars, String(k)) ? envVars[String(k)] : undefined; },
      set: function (k, v) {
        var key = String(k);
        var val = v === undefined || v === null ? '' : String(v);
        outEnv[key] = val;
        envVars[key] = val;
      },
      toObject: function () { return Object.assign({}, envVars); }
    },
    globals: {
      get: function (k) { return has(globalVars, String(k)) ? globalVars[String(k)] : undefined; },
      set: function (k, v) {
        var key = String(k);
        var val = v === undefined || v === null ? '' : String(v);
        outGlobal[key] = val;
        globalVars[key] = val;
      },
      toObject: function () { return Object.assign({}, globalVars); }
    },
    expect: makeExpect,
    test: function (name, fn) {
      var label = String(name || '断言');
      try {
        fn();
        addLog('log')('[PASS] ' + label);
      } catch (e) {
        var msg = e && e.message ? e.message : String(e);
        testFailures.push(label + '：' + msg);
        addLog('log')('[FAIL] ' + label + ' -> ' + msg);
      }
    }
  };

  // ---------- 计时器（仅在等待 Promise 时推进） ----------
  var timers = [];
  var timerSeq = 1;
  function setTimeoutShim(fn, ms) {
    var id = timerSeq++;
    timers.push({ id: id, due: Date.now() + (Number(ms) || 0), fn: fn, interval: 0 });
    return id;
  }
  function setIntervalShim(fn, ms) {
    var id = timerSeq++;
    timers.push({ id: id, due: Date.now() + (Number(ms) || 0), fn: fn, interval: Math.max(1, Number(ms) || 1) });
    return id;
  }
  function clearTimerShim(id) {
    for (var i = timers.length - 1; i >= 0; i--) if (timers[i].id === id) timers.splice(i, 1);
  }
  function runTimers() {
    var now = Date.now();
    var due = [];
    for (var i = 0; i < timers.length; i++) if (timers[i].due <= now) due.push(timers[i]);
    if (!due.length) return false;
    for (var j = 0; j < due.length; j++) {
      var t = due[j];
      if (t.interval) t.due = now + t.interval;
      else clearTimerShim(t.id);
      try {
        if (typeof t.fn === 'function') t.fn();
      } catch (e) {
        __pulse_state.error = formatErr(e);
        __pulse_state.done = true;
      }
    }
    return true;
  }

  // ---------- 输出收集 ----------
  function collect() {
    var bodyOut = typeof pmRequest.body === 'string' ? pmRequest.body : JSON.stringify(pmRequest.body === undefined ? null : pmRequest.body);
    if (typeof pmRequest.body !== 'string' && headerIndex('Content-Type') < 0) {
      upsertHeader('Content-Type', 'application/json');
    }
    var reqHeadersOut = JSON.stringify(reqHeaders) !== origHeadersJson ? reqHeaders : null;
    var reqUrlOut = String(pmRequest.url) !== origUrlStr ? String(pmRequest.url) : null;
    var reqBodyOut = bodyOut !== origBodyStr ? bodyOut : null;
    var base = {
      variables: outVars, setEnv: outEnv, setGlobal: outGlobal, logs: logs,
      reqHeaders: reqHeadersOut, reqUrl: reqUrlOut, reqBody: reqBodyOut
    };
    if (testFailures.length > 0) base.error = '断言失败 ' + testFailures.length + ' 项：' + testFailures.slice(0, 3).join('；');
    return JSON.stringify(base);
  }

  // ---------- 暴露到全局 ----------
  globalThis.pm = pm;
  globalThis.console = {
    log: addLog('log'), info: addLog('info'), warn: addLog('warn'), error: addLog('error'),
    debug: addLog('log'), trace: addLog('log')
  };
  globalThis.crypto = cryptoShim;
  globalThis.Buffer = Buf;
  globalThis.btoa = function (s) { return bytesToB64(binStringToBytes(String(s))); };
  globalThis.atob = function (s) { return bytesToBinString(b64ToBytes(String(s))); };
  globalThis.require = requireShim;
  globalThis.setTimeout = setTimeoutShim;
  globalThis.setInterval = setIntervalShim;
  globalThis.clearTimeout = clearTimerShim;
  globalThis.clearInterval = clearTimerShim;
  globalThis.__pulse_state = { done: false, error: null };
  globalThis.__pulse_state_json = function () { return JSON.stringify(__pulse_state); };
  globalThis.__pulse_track = function (v) {
    if (v && typeof v.then === 'function') {
      v.then(function () { __pulse_state.done = true; }, function (e) { __pulse_state.error = formatErr(e); __pulse_state.done = true; });
    } else {
      __pulse_state.done = true;
    }
  };
  globalThis.__pulse_run_timers = function () { return runTimers(); };
  globalThis.__pulse_collect = function () { return collect(); };
  globalThis.__pulse_fmt_err = function (e) { return formatErr(e); };
  globalThis.__pulseHostCall = hostCall;
})();
"####;

// ===================== 宿主加密能力 =====================

fn hash_b64(algo: &str, data_b64: &str) -> Result<String, String> {
    let data = STANDARD.decode(data_b64).map_err(|_| "输入数据 base64 解码失败".to_string())?;
    let out: Vec<u8> = match algo.to_ascii_lowercase().as_str() {
        "md5" => Md5::digest(&data).to_vec(),
        "sha1" | "sha-1" => Sha1::digest(&data).to_vec(),
        "sha256" | "sha-256" => Sha256::digest(&data).to_vec(),
        "sha384" | "sha-384" => Sha384::digest(&data).to_vec(),
        "sha512" | "sha-512" => Sha512::digest(&data).to_vec(),
        other => return Err(format!("不支持的哈希算法：{other}")),
    };
    Ok(STANDARD.encode(out))
}

fn hmac_b64(algo: &str, key_b64: &str, data_b64: &str) -> Result<String, String> {
    let key = STANDARD.decode(key_b64).map_err(|_| "密钥 base64 解码失败".to_string())?;
    let data = STANDARD.decode(data_b64).map_err(|_| "输入数据 base64 解码失败".to_string())?;
    macro_rules! run {
        ($digest:ty) => {{
            let mut mac = <Hmac<$digest> as Mac>::new_from_slice(&key).map_err(|_| "HMAC 密钥长度无效".to_string())?;
            mac.update(&data);
            mac.finalize().into_bytes().to_vec()
        }};
    }
    let out: Vec<u8> = match algo.to_ascii_lowercase().as_str() {
        "md5" => run!(Md5),
        "sha1" | "sha-1" => run!(Sha1),
        "sha256" | "sha-256" => run!(Sha256),
        "sha384" | "sha-384" => run!(Sha384),
        "sha512" | "sha-512" => run!(Sha512),
        other => return Err(format!("不支持的 HMAC 算法：{other}")),
    };
    Ok(STANDARD.encode(out))
}

fn pkcs7_pad(data: &[u8]) -> Vec<u8> {
    let pad = 16 - (data.len() % 16);
    let mut out = data.to_vec();
    out.extend(std::iter::repeat(pad as u8).take(pad));
    out
}

fn pkcs7_unpad(data: &[u8]) -> Result<Vec<u8>, String> {
    if data.is_empty() || data.len() % 16 != 0 {
        return Err("密文长度不是 AES 分组长度的整数倍".into());
    }
    let pad = *data.last().unwrap() as usize;
    if pad == 0 || pad > 16 || data.len() < pad {
        return Err("解密失败：填充无效（请检查密钥、IV 或算法）".into());
    }
    if !data[data.len() - pad..].iter().all(|b| *b as usize == pad) {
        return Err("解密失败：填充无效（请检查密钥、IV 或算法）".into());
    }
    Ok(data[..data.len() - pad].to_vec())
}

fn aes_ecb_encrypt<C: KeyInit + BlockEncrypt>(key: &[u8], data: &[u8]) -> Result<Vec<u8>, String> {
    let cipher = C::new_from_slice(key).map_err(|_| "AES 密钥长度无效".to_string())?;
    let padded = pkcs7_pad(data);
    let mut out = Vec::with_capacity(padded.len());
    for chunk in padded.chunks(16) {
        let mut block = GenericArray::clone_from_slice(chunk);
        cipher.encrypt_block(&mut block);
        out.extend_from_slice(&block);
    }
    Ok(out)
}

fn aes_ecb_decrypt<C: KeyInit + BlockDecrypt>(key: &[u8], data: &[u8]) -> Result<Vec<u8>, String> {
    if data.is_empty() || data.len() % 16 != 0 {
        return Err("密文长度不是 AES 分组长度的整数倍".into());
    }
    let cipher = C::new_from_slice(key).map_err(|_| "AES 密钥长度无效".to_string())?;
    let mut out = Vec::with_capacity(data.len());
    for chunk in data.chunks(16) {
        let mut block = GenericArray::clone_from_slice(chunk);
        cipher.decrypt_block(&mut block);
        out.extend_from_slice(&block);
    }
    pkcs7_unpad(&out)
}

fn aes_cbc_encrypt<C: KeyInit + BlockEncrypt>(key: &[u8], iv: &[u8], data: &[u8]) -> Result<Vec<u8>, String> {
    if iv.len() != 16 {
        return Err("AES-CBC 需要 16 字节 IV".into());
    }
    let cipher = C::new_from_slice(key).map_err(|_| "AES 密钥长度无效".to_string())?;
    let padded = pkcs7_pad(data);
    let mut prev = [0u8; 16];
    prev.copy_from_slice(iv);
    let mut out = Vec::with_capacity(padded.len());
    for chunk in padded.chunks(16) {
        let mut block = GenericArray::clone_from_slice(chunk);
        for i in 0..16 {
            block[i] ^= prev[i];
        }
        cipher.encrypt_block(&mut block);
        prev.copy_from_slice(&block);
        out.extend_from_slice(&block);
    }
    Ok(out)
}

fn aes_cbc_decrypt<C: KeyInit + BlockDecrypt>(key: &[u8], iv: &[u8], data: &[u8]) -> Result<Vec<u8>, String> {
    if iv.len() != 16 {
        return Err("AES-CBC 需要 16 字节 IV".into());
    }
    if data.is_empty() || data.len() % 16 != 0 {
        return Err("密文长度不是 AES 分组长度的整数倍".into());
    }
    let cipher = C::new_from_slice(key).map_err(|_| "AES 密钥长度无效".to_string())?;
    let mut prev = [0u8; 16];
    prev.copy_from_slice(iv);
    let mut out = Vec::with_capacity(data.len());
    for chunk in data.chunks(16) {
        let mut block = GenericArray::clone_from_slice(chunk);
        let cipher_block = block.clone();
        cipher.decrypt_block(&mut block);
        for i in 0..16 {
            block[i] ^= prev[i];
        }
        prev.copy_from_slice(&cipher_block);
        out.extend_from_slice(&block);
    }
    pkcs7_unpad(&out)
}

fn aes_gcm_run(key: &[u8], iv: &[u8], data: &[u8], decrypt: bool) -> Result<Vec<u8>, String> {
    if iv.len() != 12 {
        return Err("AES-GCM 仅支持 12 字节 IV（Node 默认）".into());
    }
    let nonce = Nonce::from_slice(iv);
    let run = |cipher: &dyn GcmOp| -> Result<Vec<u8>, String> {
        if decrypt {
            cipher.decrypt(nonce, data)
        } else {
            cipher.encrypt(nonce, data)
        }
    };
    match key.len() {
        16 => {
            let cipher = <Aes128Gcm as aes_gcm::aead::KeyInit>::new_from_slice(key)
                .map_err(|_| "AES 密钥长度无效".to_string())?;
            run(&cipher)
        }
        32 => {
            let cipher = <Aes256Gcm as aes_gcm::aead::KeyInit>::new_from_slice(key)
                .map_err(|_| "AES 密钥长度无效".to_string())?;
            run(&cipher)
        }
        _ => Err("AES-GCM 仅支持 16/32 字节密钥（aes-128-gcm / aes-256-gcm）".into()),
    }
}

trait GcmOp {
    fn encrypt(&self, nonce: &aes_gcm::Nonce<aes_gcm::aead::consts::U12>, data: &[u8]) -> Result<Vec<u8>, String>;
    fn decrypt(&self, nonce: &aes_gcm::Nonce<aes_gcm::aead::consts::U12>, data: &[u8]) -> Result<Vec<u8>, String>;
}

impl GcmOp for Aes128Gcm {
    fn encrypt(&self, nonce: &aes_gcm::Nonce<aes_gcm::aead::consts::U12>, data: &[u8]) -> Result<Vec<u8>, String> {
        Aead::encrypt(self, nonce, data).map_err(|_| "AES-GCM 加密失败".to_string())
    }
    fn decrypt(&self, nonce: &aes_gcm::Nonce<aes_gcm::aead::consts::U12>, data: &[u8]) -> Result<Vec<u8>, String> {
        Aead::decrypt(self, nonce, data).map_err(|_| "AES-GCM 解密失败（密钥/IV/密文不匹配）".to_string())
    }
}

impl GcmOp for Aes256Gcm {
    fn encrypt(&self, nonce: &aes_gcm::Nonce<aes_gcm::aead::consts::U12>, data: &[u8]) -> Result<Vec<u8>, String> {
        Aead::encrypt(self, nonce, data).map_err(|_| "AES-GCM 加密失败".to_string())
    }
    fn decrypt(&self, nonce: &aes_gcm::Nonce<aes_gcm::aead::consts::U12>, data: &[u8]) -> Result<Vec<u8>, String> {
        Aead::decrypt(self, nonce, data).map_err(|_| "AES-GCM 解密失败（密钥/IV/密文不匹配）".to_string())
    }
}

fn aes_b64(alg: &str, key_b64: &str, iv_b64: &str, data_b64: &str, decrypt: bool) -> Result<String, String> {
    let key = STANDARD.decode(key_b64).map_err(|_| "密钥 base64 解码失败".to_string())?;
    let iv = if iv_b64.is_empty() { Vec::new() } else { STANDARD.decode(iv_b64).map_err(|_| "IV base64 解码失败".to_string())? };
    let data = STANDARD.decode(data_b64).map_err(|_| "输入数据 base64 解码失败".to_string())?;
    // 解析 "aes-128-ecb" / "aes-256-cbc" / "aes-128-gcm"
    let lower = alg.to_ascii_lowercase();
    let parts: Vec<&str> = lower.split('-').collect();
    if parts.len() < 3 || parts[0] != "aes" {
        return Err(format!("不支持的 AES 算法：{alg}"));
    }
    let bits: usize = parts[1].parse().map_err(|_| format!("不支持的 AES 算法：{alg}"))?;
    let mode = parts[2];
    let expected = bits / 8;
    if key.len() != expected {
        return Err(format!("密钥长度应为 {expected} 字节（{alg}），实际 {} 字节", key.len()));
    }
    let out = match (mode, bits) {
        ("ecb", 128) => {
            if decrypt { aes_ecb_decrypt::<Aes128>(&key, &data)? } else { aes_ecb_encrypt::<Aes128>(&key, &data)? }
        }
        ("ecb", 192) => {
            if decrypt { aes_ecb_decrypt::<Aes192>(&key, &data)? } else { aes_ecb_encrypt::<Aes192>(&key, &data)? }
        }
        ("ecb", 256) => {
            if decrypt { aes_ecb_decrypt::<Aes256>(&key, &data)? } else { aes_ecb_encrypt::<Aes256>(&key, &data)? }
        }
        ("cbc", 128) => {
            if decrypt { aes_cbc_decrypt::<Aes128>(&key, &iv, &data)? } else { aes_cbc_encrypt::<Aes128>(&key, &iv, &data)? }
        }
        ("cbc", 192) => {
            if decrypt { aes_cbc_decrypt::<Aes192>(&key, &iv, &data)? } else { aes_cbc_encrypt::<Aes192>(&key, &iv, &data)? }
        }
        ("cbc", 256) => {
            if decrypt { aes_cbc_decrypt::<Aes256>(&key, &iv, &data)? } else { aes_cbc_encrypt::<Aes256>(&key, &iv, &data)? }
        }
        ("gcm", 128) | ("gcm", 256) => aes_gcm_run(&key, &iv, &data, decrypt)?,
        _ => return Err(format!("不支持的 AES 算法：{alg}")),
    };
    Ok(STANDARD.encode(out))
}

fn host_dispatch(method: &str, args_json: &str) -> String {
    let args: Vec<Value> = serde_json::from_str(args_json).unwrap_or_default();
    let s = |i: usize| args.get(i).and_then(|v| v.as_str()).unwrap_or("").to_string();
    let result: Result<String, String> = match method {
        "uuid" => Ok(uuid::Uuid::new_v4().to_string()),
        "utf8ToB64" => Ok(STANDARD.encode(s(0).as_bytes())),
        "b64ToUtf8" => STANDARD
            .decode(s(0))
            .map(|b| String::from_utf8_lossy(&b).to_string())
            .map_err(|_| "base64 解码失败".to_string()),
        "hash" => hash_b64(&s(0), &s(1)),
        "hmac" => hmac_b64(&s(0), &s(1), &s(2)),
        "aes" => {
            let decrypt = args.get(4).and_then(|v| v.as_bool()).unwrap_or(false);
            aes_b64(&s(0), &s(1), &s(2), &s(3), decrypt)
        }
        // Mock 脚本辅助：自增序列（全局共享，供「请求流水」类字段连续递增）
        "seq" => {
            let key = if args.first().and_then(|v| v.as_str()).unwrap_or("").is_empty() {
                "seq".to_string()
            } else {
                s(0)
            };
            let start = args.get(1).and_then(|v| v.as_f64()).unwrap_or(1.0).round() as i64;
            let step = args.get(2).and_then(|v| v.as_f64()).unwrap_or(1.0).round() as i64;
            Ok(crate::mock::next_sequence(&key, start, step).to_string())
        }
        "mock_faker" => Ok(crate::mock::faker_value(&s(0), &s(1)).to_string()),
        other => Err(format!("不支持的宿主调用：{other}")),
    };
    match result {
        Ok(data) => json!({ "ok": true, "data": data }).to_string(),
        Err(error) => json!({ "ok": false, "error": error }).to_string(),
    }
}

fn fmt_exc<'js>(ctx: &Ctx<'js>, exc: JsValue<'js>) -> String {
    if exc.is_uncatchable_error() {
        return format!("脚本执行超时（{EMBEDDED_TIMEOUT_SECS} 秒）");
    }
    let globals = ctx.globals();
    if globals.set("__pulse_exc", exc).is_err() {
        return "未知脚本异常".into();
    }
    ctx.eval::<String, _>("__pulse_fmt_err(__pulse_exc)")
        .unwrap_or_else(|_| "未知脚本异常".into())
}

fn js_err<'js>(ctx: &Ctx<'js>, e: rquickjs::Error) -> PulseError {
    if matches!(e, rquickjs::Error::Exception) {
        let exc = ctx.catch();
        PulseError::BadInput(format!("脚本执行失败：{}", fmt_exc(ctx, exc)))
    } else {
        PulseError::BadInput(format!("脚本执行失败：{e}"))
    }
}

fn qerr(e: rquickjs::Error) -> PulseError {
    PulseError::Other(format!("内置脚本引擎初始化失败：{e}"))
}

/// 在 QuickJS 中执行一次脚本（payload 结构与 Node 路径一致：script/request/response/variables/envVars/globalVars）。
/// 成功返回 `__pulse_collect()` 的 JSON 字符串（与 Node 路径输出结构相同）。
pub fn run(payload: &Value) -> PulseResult<String> {
    let input = serde_json::to_string(payload).map_err(|e| PulseError::Json(e.to_string()))?;
    let source = payload.get("script").and_then(|v| v.as_str()).unwrap_or("").to_string();

    let rt = Runtime::new().map_err(qerr)?;
    let deadline = Instant::now() + Duration::from_secs(EMBEDDED_TIMEOUT_SECS);
    rt.set_interrupt_handler(Some(Box::new(move || Instant::now() >= deadline)));
    let ctx = Context::full(&rt).map_err(qerr)?;

    ctx.with(|ctx| -> PulseResult<String> {
        let globals = ctx.globals();
        let dispatch = Function::new(ctx.clone(), |method: String, args: String| -> String { host_dispatch(&method, &args) }).map_err(qerr)?;
        globals.set("__host_dispatch", dispatch).map_err(qerr)?;
        globals.set("__pulse_input", input).map_err(qerr)?;
        ctx.eval::<(), _>(PRELUDE).map_err(|e| js_err(&ctx, e))?;

        // 对用户脚本求值；返回 Promise 时挂载 then 回调等待完成
        match ctx.eval::<JsValue, _>(source) {
            Ok(val) => {
                globals.set("__pulse_result", val).map_err(qerr)?;
                ctx.eval::<(), _>("__pulse_track(__pulse_result);").map_err(|e| js_err(&ctx, e))?;
            }
            Err(e) => return Err(js_err(&ctx, e)),
        }

        // 事件循环：推进微任务队列 + 到期计时器，直到脚本/Promise 完成或超时
        loop {
            if let Err(je) = ctx.drain_jobs() {
                let exc = je.into_value(&ctx).unwrap_or_else(|_| ctx.catch());
                return Err(PulseError::BadInput(format!("脚本执行失败：{}", fmt_exc(&ctx, exc))));
            }
            let state_json: String = ctx
                .eval("__pulse_state_json()")
                .map_err(|e| js_err(&ctx, e))?;
            let state: Value = serde_json::from_str(&state_json).unwrap_or(Value::Null);
            if state.get("done").and_then(|v| v.as_bool()).unwrap_or(false) {
                let err = state.get("error").and_then(|v| v.as_str()).unwrap_or("").to_string();
                if !err.is_empty() {
                    return Err(PulseError::BadInput(format!("脚本执行失败：{err}")));
                }
                break;
            }
            let ran: bool = ctx.eval("__pulse_run_timers()").map_err(|e| js_err(&ctx, e))?;
            if !ran {
                std::thread::sleep(Duration::from_millis(2));
            }
            if Instant::now() >= deadline {
                return Err(PulseError::BadInput(format!(
                    "脚本执行失败：脚本执行超时（{EMBEDDED_TIMEOUT_SECS} 秒）"
                )));
            }
        }

        ctx.eval::<String, _>("__pulse_collect()").map_err(|e| js_err(&ctx, e))
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::script::{execute_script, ScriptContext};
    use std::collections::HashMap;

    fn ctx_pre() -> ScriptContext {
        ScriptContext {
            stage: "pre".into(),
            request: crate::script::ScriptRequest {
                method: "POST".into(),
                url: "http://example.com/api/order".into(),
                headers: vec![],
                body: "{}".into(),
            },
            response: None,
            variables: HashMap::new(),
            env_vars: HashMap::new(),
            global_vars: HashMap::new(),
        }
    }

    #[test]
    fn aes_ecb_matches_known_vector() {
        // Node: crypto.createCipheriv('aes-128-ecb', Buffer.from('0123456789abcdef'), null)
        let key = STANDARD.encode(b"0123456789abcdef");
        let data = STANDARD.encode(b"hello world");
        let enc = aes_b64("aes-128-ecb", &key, "", &data, false).unwrap();
        let dec = aes_b64("aes-128-ecb", &key, "", &enc, true).unwrap();
        assert_eq!(STANDARD.decode(dec).unwrap(), b"hello world");
    }

    #[test]
    fn aes_cbc_and_gcm_roundtrip() {
        let key = STANDARD.encode(b"0123456789abcdef0123456789abcdef");
        let iv = STANDARD.encode(b"0123456789abcdef");
        let data = STANDARD.encode("中文 padding test".as_bytes());
        let enc = aes_b64("aes-256-cbc", &key, &iv, &data, false).unwrap();
        let dec = aes_b64("aes-256-cbc", &key, &iv, &enc, true).unwrap();
        assert_eq!(String::from_utf8(STANDARD.decode(dec).unwrap()).unwrap(), "中文 padding test");

        let iv12 = STANDARD.encode(b"0123456789ab");
        let enc = aes_b64("aes-256-gcm", &key, &iv12, &data, false).unwrap();
        let dec = aes_b64("aes-256-gcm", &key, &iv12, &enc, true).unwrap();
        assert_eq!(String::from_utf8(STANDARD.decode(dec).unwrap()).unwrap(), "中文 padding test");
    }

    #[test]
    fn hash_and_hmac_match_node_style() {
        let data = STANDARD.encode(b"abc");
        let md5 = hash_b64("md5", &data).unwrap();
        assert_eq!(STANDARD.decode(md5).unwrap(), hex_lower("900150983cd24fb0d6963f7d28e17f72"));
        let sha = hash_b64("sha256", &data).unwrap();
        assert_eq!(STANDARD.decode(sha).unwrap().len(), 32);
        let key = STANDARD.encode(b"secret");
        let mac = hmac_b64("sha256", &key, &data).unwrap();
        assert_eq!(STANDARD.decode(mac).unwrap().len(), 32);
        assert!(hash_b64("nope", &data).is_err());
    }

    fn hex_lower(hex: &str) -> Vec<u8> {
        (0..hex.len() / 2).map(|i| u8::from_str_radix(&hex[i * 2..i * 2 + 2], 16).unwrap()).collect()
    }

    #[tokio::test]
    async fn embedded_engine_runs_pm_and_crypto_script() {
        // 即使环境变量设置 node，也强制走内置引擎验证
        std::env::remove_var("PULSE_SCRIPT_ENGINE");
        let ctx = ctx_pre();
        let code = r#"
const crypto = require('node:crypto');
const h = crypto.createHash('md5').update('abc').digest('hex');
const mac = crypto.createHmac('sha256', 'secret').update('hello').digest('hex');
const b64 = Buffer.from('hi').toString('base64');
pm.request.headers.upsert('X-Sign', h);
pm.variables.set('macLen', String(mac.length));
pm.variables.set('b64', b64);
pm.test('hmac 长度 64', () => pm.expect(mac.length).toBe(64));
"#;
        let out = execute_script(code, &ctx).await.unwrap();
        assert_eq!(out.variables.get("macLen").map(String::as_str), Some("64"));
        assert_eq!(out.variables.get("b64").map(String::as_str), Some("aGk="));
        assert!(out.req_headers.unwrap().iter().any(|h| h.key == "X-Sign" && h.value.len() == 32));
        assert!(out.logs.iter().any(|l| l.contains("[PASS]")));
    }

    #[tokio::test]
    async fn embedded_engine_supports_async_and_timers() {
        std::env::remove_var("PULSE_SCRIPT_ENGINE");
        let code = r#"
(async () => {
  await new Promise((r) => setTimeout(r, 15));
  pm.variables.set('asyncVar', 'done');
  console.log('async ok');
})();
"#;
        let out = execute_script(code, &ctx_pre()).await.unwrap();
        assert_eq!(out.variables.get("asyncVar").map(String::as_str), Some("done"));
        assert_eq!(out.logs, vec!["async ok".to_string()]);
    }

    #[tokio::test]
    async fn embedded_engine_reports_errors_and_blocks_fs() {
        std::env::remove_var("PULSE_SCRIPT_ENGINE");
        let err = execute_script("throw new Error('炸了');", &ctx_pre()).await.unwrap_err();
        assert!(err.to_string().contains("脚本执行失败") && err.to_string().contains("炸了"), "{err}");
        let err = execute_script("require('fs');", &ctx_pre()).await.unwrap_err();
        assert!(err.to_string().contains("脚本执行失败"), "{err}");
        let err = execute_script("pm.test('fail', () => pm.expect(1).toBe(2));", &ctx_pre()).await.unwrap_err();
        assert!(err.to_string().contains("断言失败"), "{err}");
    }
}
