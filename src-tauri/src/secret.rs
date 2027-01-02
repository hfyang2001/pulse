//! P0-4：导出包口令加密（AES-256-GCM + Argon2id）与敏感值清洗。
use aes_gcm::aead::{Aead, KeyInit};
use aes_gcm::{Aes256Gcm, Nonce};
use argon2::Argon2;
use base64::engine::general_purpose::STANDARD;
use base64::Engine;
use serde_json::Value;

use crate::error::{PulseError, PulseResult};

/// 加密文件头：明文 JSON 仍可直接导入；带该前缀的文件必须先解密。
pub const ENC_PREFIX: &str = "PULSE-ENC-V1:";
const SALT_LEN: usize = 16;
const NONCE_LEN: usize = 12;

fn require_password(password: Option<&str>) -> PulseResult<&str> {
    let pwd = password.map(str::trim).filter(|s| !s.is_empty());
    match pwd {
        Some(p) => Ok(p),
        None => Err(PulseError::BadInput("该导出包已加密，请输入导出时设置的口令".into())),
    }
}

fn derive_key(password: &str, salt: &[u8]) -> PulseResult<[u8; 32]> {
    let mut key = [0u8; 32];
    Argon2::default()
        .hash_password_into(password.as_bytes(), salt, &mut key)
        .map_err(|e| PulseError::Other(format!("派生加密密钥失败：{e}")))?;
    Ok(key)
}

/// 用口令加密任意文本，输出 `PULSE-ENC-V1:<base64(salt|nonce|ciphertext)>`。
pub fn encrypt_text(plaintext: &str, password: &str) -> PulseResult<String> {
    let pwd = require_password(Some(password))?;
    // 两个 UUID v4 提供 32 字节随机数，切成 16 字节盐 + 12 字节 nonce，避免额外引入随机数依赖
    let r1 = *uuid::Uuid::new_v4().as_bytes();
    let r2 = *uuid::Uuid::new_v4().as_bytes();
    let mut rand = [0u8; 32];
    rand[..16].copy_from_slice(&r1);
    rand[16..].copy_from_slice(&r2);
    let salt = &rand[..SALT_LEN];
    let nonce_bytes = &rand[SALT_LEN..SALT_LEN + NONCE_LEN];

    let key = derive_key(pwd, salt)?;
    let cipher = Aes256Gcm::new_from_slice(&key).map_err(|e| PulseError::Other(format!("初始化加密器失败：{e}")))?;
    let ciphertext = cipher
        .encrypt(Nonce::from_slice(nonce_bytes), plaintext.as_bytes())
        .map_err(|e| PulseError::Other(format!("加密失败：{e}")))?;

    let mut packed = Vec::with_capacity(SALT_LEN + NONCE_LEN + ciphertext.len());
    packed.extend_from_slice(&rand[..SALT_LEN + NONCE_LEN]);
    packed.extend_from_slice(&ciphertext);
    Ok(format!("{ENC_PREFIX}{}", STANDARD.encode(packed)))
}

/// 判断文本是否为 Pulse 口令加密包。
pub fn is_encrypted(text: &str) -> bool {
    text.trim_start().starts_with(ENC_PREFIX)
}

/// 解密 `encrypt_text` 的输出；口令错误或内容被篡改时返回中文错误。
pub fn decrypt_text(payload: &str, password: Option<&str>) -> PulseResult<String> {
    let pwd = require_password(password)?;
    let body = payload
        .trim_start()
        .strip_prefix(ENC_PREFIX)
        .ok_or_else(|| PulseError::BadInput("不是有效的加密导出包".into()))?
        .trim();
    let packed = STANDARD
        .decode(body)
        .map_err(|_| PulseError::BadInput("加密导出包内容损坏（base64 解码失败）".into()))?;
    if packed.len() < SALT_LEN + NONCE_LEN + 16 {
        return Err(PulseError::BadInput("加密导出包内容不完整".into()));
    }
    let (salt, rest) = packed.split_at(SALT_LEN);
    let (nonce_bytes, ciphertext) = rest.split_at(NONCE_LEN);
    let key = derive_key(pwd, salt)?;
    let cipher = Aes256Gcm::new_from_slice(&key).map_err(|e| PulseError::Other(format!("初始化解密器失败：{e}")))?;
    let plain = cipher
        .decrypt(Nonce::from_slice(nonce_bytes), ciphertext)
        .map_err(|_| PulseError::BadInput("口令错误，或导出包内容已被篡改".into()))?;
    String::from_utf8(plain).map_err(|_| PulseError::BadInput("解密结果不是有效的 UTF-8 文本".into()))
}

/// 递归清洗 JSON：删除敏感字段 / 把 `secret: true` 的值置空；用于「导出不包含敏感值」。
pub fn scrub_secrets(value: &mut Value) {
    match value {
        Value::Object(map) => {
            // 1) 带 secret 标记的对象（KV / Variable）：值置空
            let flagged = map.get("secret").and_then(|v| v.as_bool()).unwrap_or(false);
            if flagged {
                if map.contains_key("value") {
                    map.insert("value".into(), Value::String(String::new()));
                }
                if map.contains_key("apiKeyValue") {
                    map.insert("apiKeyValue".into(), Value::String(String::new()));
                }
            }
            // 2) 鉴权与密钥类字段直接清空
            const SENSITIVE_KEYS: [&str; 15] = [
                "token",
                "password",
                "clientSecret",
                "refreshToken",
                "hmacSecret",
                "apiKeyValue",
                "clientCertPassword",
                "cookie",
                "cookies",
                "authorization",
                "setCookie",
                "srcValue",
                "username",
                "accessToken",
                "secret",
            ];
            for key in SENSITIVE_KEYS {
                if let Some(v) = map.get_mut(key) {
                    match v {
                        Value::String(s) if !s.is_empty() => *s = String::new(),
                        Value::Array(items) => {
                            for it in items.iter_mut() {
                                if let Some(obj) = it.as_object_mut() {
                                    if obj.contains_key("value") {
                                        obj.insert("value".into(), Value::String(String::new()));
                                    }
                                }
                            }
                        }
                        _ => {}
                    }
                }
            }
            // 3) 递归子节点
            for v in map.values_mut() {
                scrub_secrets(v);
            }
        }
        Value::Array(items) => {
            for it in items.iter_mut() {
                scrub_secrets(it);
            }
        }
        _ => {}
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn encrypt_decrypt_roundtrip_and_wrong_password() {
        let plain = r#"{"format":"pulse","secret":"信息"}"#;
        let enc = encrypt_text(plain, "pulse-2027").unwrap();
        assert!(is_encrypted(&enc));
        assert_ne!(enc, plain);
        assert_eq!(decrypt_text(&enc, Some("pulse-2027")).unwrap(), plain);
        assert!(decrypt_text(&enc, Some("wrong")).is_err());
        assert!(decrypt_text(&enc, None).is_err());
        // 同一明文两次加密得到不同密文（随机盐 + nonce）
        let enc2 = encrypt_text(plain, "pulse-2027").unwrap();
        assert_ne!(enc, enc2);
    }

    #[test]
    fn tampered_ciphertext_is_rejected() {
        let enc = encrypt_text("hello", "pw").unwrap();
        let mut bytes = enc.into_bytes();
        let last = bytes.len() - 2;
        bytes[last] = if bytes[last] == b'A' { b'B' } else { b'A' };
        let tampered = String::from_utf8(bytes).unwrap();
        assert!(decrypt_text(&tampered, Some("pw")).is_err());
    }

    #[test]
    fn scrub_secrets_clears_auth_and_flagged_variables() {
        let mut v = json!({
            "project": { "name": "p" },
            "interfaces": [{
                "auth": { "kind": "bearer", "token": "abc", "password": "pwd", "clientSecret": "s" },
                "headers": [
                    { "key": "Authorization", "value": "Bearer x", "enabled": true },
                    { "key": "X-Token", "value": "t", "enabled": true, "secret": true }
                ]
            }],
            "variables": [
                { "key": "token", "value": "secret-value", "secret": true },
                { "key": "baseUrl", "value": "http://x", "secret": false }
            ]
        });
        scrub_secrets(&mut v);
        assert_eq!(v["interfaces"][0]["auth"]["token"], "");
        assert_eq!(v["interfaces"][0]["auth"]["password"], "");
        assert_eq!(v["interfaces"][0]["headers"][1]["value"], "");
        assert_eq!(v["variables"][0]["value"], "");
        // 非敏感变量保留
        assert_eq!(v["variables"][1]["value"], "http://x");
    }
}
