// 工具箱纯函数单元测试（运行：node --experimental-strip-types --test scripts/toolkit.test.mjs）
// 密码学部分与 Node 内置 crypto 标准库对拍验证。

import test from "node:test";
import assert from "node:assert/strict";
import nodeCrypto from "node:crypto";

import {
  convertBase64, extractImageDataUrl, convertUrl, convertHex, convertUnicode,
  convertHtmlEntity, gzipConvert,
} from "../src/lib/toolkit/encodeTools.ts";
import {
  computeHash, computeHmac, aesConvert, parseJwtToken, verifyJwtHmac,
  genUuidBatch, genPasswordBatch, passwordStrength,
} from "../src/lib/toolkit/cryptoTools.ts";
import { parseTimeInput, parseCron } from "../src/lib/toolkit/timeTools.ts";
import {
  diffText, testRegex, queryToJson, jsonToQuery, convertHeaders,
  propsToYaml, yamlToProps, calcIpv4Subnet,
} from "../src/lib/toolkit/textTools.ts";

test("Base64：中文 UTF-8、URL-safe 与图片预览", () => {
  const src = "你好，Pulse 🚀";
  const enc = convertBase64(src, "encode");
  assert.equal(enc.ok, true);
  assert.equal(Buffer.from(enc.output, "base64").toString("utf8"), src);
  const dec = convertBase64(enc.output, "decode");
  assert.equal(dec.output, src);
  const urlSafe = convertBase64("subjects?_d=1&x=?+", "encode", true, true);
  assert.ok(!urlSafe.output.includes("+") && !urlSafe.output.includes("/") && !urlSafe.output.includes("="));
  assert.equal(convertBase64(urlSafe.output, "decode").output, "subjects?_d=1&x=?+");

  const pngHead = Buffer.concat([Buffer.from([0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a]), Buffer.alloc(20)]);
  const b64Img = "data:image/png;base64," + pngHead.toString("base64");
  assert.ok(extractImageDataUrl(b64Img).startsWith("data:image/png;base64,"));
});

test("URL：多层循环解码与表单编码", () => {
  const origin = "https://example.com/callback?redirect=/支付成功&code=1";
  const l1 = encodeURIComponent(origin);
  const l2 = encodeURIComponent(l1);
  const l3 = encodeURIComponent(l2);
  const r = convertUrl(l3, "autoDecodeLoop");
  assert.equal(r.ok, true);
  assert.equal(r.output, origin);
  assert.equal(r.rounds, 3);
  assert.equal(convertUrl("a+b%2Bc", "decodeForm").output, "a b+c");
});

test("Hex / Unicode / HTML 实体", () => {
  const hex = convertHex("中文A", true, " ", true);
  assert.equal(hex.output, "E4 B8 AD E6 96 87 41");
  assert.equal(convertHex("0xE4B8AD 0xE69687", false).output, "中文");
  assert.equal(convertHex("ABC", false).ok, false);

  const u = convertUnicode("中文 \\ud83d\\ude00 \\u{1f600}", false);
  assert.equal(u.output, "中文 😀 😀");
  assert.equal(convertUnicode("中😀", true).output, "\\u4e2d\\ud83d\\ude00");

  assert.equal(convertHtmlEntity("<b>Tom & \"Jerry\"</b>", true).output, "&lt;b&gt;Tom &amp; &quot;Jerry&quot;&lt;/b&gt;");
  assert.equal(convertHtmlEntity("&lt;p&gt;&copy; &#x4E2D;&#22269;&nbsp;&lt;/p&gt;", false).output, "<p>© 中国 </p>");
});

test("Gzip 压缩解压往返", async () => {
  const text = "Hello 世界\n".repeat(500);
  const c = await gzipConvert(text, "compress");
  assert.equal(c.ok, true, c.error);
  const d = await gzipConvert(c.output, "decompress");
  assert.equal(d.ok, true, d.error);
  assert.equal(d.output, text);
});

test("哈希与 Node crypto 全算法对拍", () => {
  const cases = ["", "abc", "中文测试 🚀\n多行内容", "x".repeat(65536 + 17)];
  for (const text of cases) {
    const map = { MD5: "md5", "SHA-1": "sha1", "SHA-256": "sha256", "SHA-384": "sha384", "SHA-512": "sha512" };
    for (const [alg, nodeAlg] of Object.entries(map)) {
      const expected = nodeCrypto.createHash(nodeAlg).update(text, "utf8").digest("hex");
      assert.equal(computeHash(alg, text, "hex"), expected, `${alg} hex mismatch`);
      const expectedB64 = nodeCrypto.createHash(nodeAlg).update(text, "utf8").digest("base64");
      assert.equal(computeHash(alg, text, "base64"), expectedB64, `${alg} b64 mismatch`);
      assert.equal(computeHash(alg, text, "hex", true), expected.toUpperCase());
    }
  }
});

test("HMAC 与 Node crypto 对拍", () => {
  for (const key of ["secret", "k".repeat(200), "中文密钥🔑"]) {
    for (const [alg, nodeAlg] of [["MD5", "md5"], ["SHA-256", "sha256"], ["SHA-512", "sha512"]]) {
      const expected = nodeCrypto.createHmac(nodeAlg, Buffer.from(key, "utf8")).update("payload=123", "utf8").digest("hex");
      assert.equal(computeHmac(alg, key, "payload=123", "hex"), expected);
    }
  }
});

function nodeAesEncryptHex(algo, keyHex, ivHex, plain, format = "base64") {
  const c = nodeCrypto.createCipheriv(algo, Buffer.from(keyHex, "hex"), ivHex ? Buffer.from(ivHex, "hex") : null);
  const out = Buffer.concat([c.update(plain, "utf8"), c.final()]);
  return format === "base64" ? out.toString("base64") : out.toString("hex");
}

test("AES ECB / CBC 与 Node crypto 对拍（128/192/256 位）", () => {
  for (const keyLen of [16, 24, 32]) {
    const keyHex = "00112233445566778899aabbccddeeff" + "ffeeddccbbaa99887766554433221100";
    const key = keyHex.slice(0, keyLen * 2);
    const ivHex = "0102030405060708090a0b0c0d0e0f10";
    const plain = "订单加密报文：{id: 10086, amount: 199.00} 🚀";
    for (const mode of ["ECB", "CBC"]) {
      const opts = {
        mode, key, keyEnc: "hex", iv: mode === "CBC" ? ivHex : "", ivEnc: "hex", cipherEnc: "base64",
      };
      const mine = aesConvert(plain, opts, true);
      assert.equal(mine.ok, true, mine.error);
      const expected = nodeAesEncryptHex(`aes-${keyLen * 8}-${mode.toLowerCase()}`, key, mode === "CBC" ? ivHex : null, plain);
      assert.equal(mine.output, expected, `${mode}-${keyLen} 密文与 Node 不一致`);

      const back = aesConvert(mine.output, opts, false);
      assert.equal(back.ok, true, back.error);
      assert.equal(back.output, plain);
    }
  }
  const badKey = aesConvert("hello", { mode: "ECB", key: "short", keyEnc: "utf8", iv: "", ivEnc: "utf8", cipherEnc: "base64" }, true);
  assert.equal(badKey.ok, false);
});

test("AES GCM 与 Node crypto 对拍（含 Tag 校验）", () => {
  for (const keyLen of [16, 32]) {
    const keyHex = "000102030405060708090a0b0c0d0e0f101112131415161718191a1b1c1d1e1f".slice(0, keyLen * 2);
    const ivHex = "a1b2c3d4e5f60718293a4b5c";
    const plain = "Hello GCM 中文密文测试！多次对齐 16 字节块: AAAAAAAAAAAAAAAAAAAAAA";
    const opts = { mode: "GCM", key: keyHex, keyEnc: "hex", iv: ivHex, ivEnc: "hex", cipherEnc: "base64" };
    const enc = aesConvert(plain, opts, true);
    assert.equal(enc.ok, true, enc.error);

    const nc = nodeCrypto.createCipheriv(`aes-${keyLen * 8}-gcm`, Buffer.from(keyHex, "hex"), Buffer.from(ivHex, "hex"));
    const ncCipher = Buffer.concat([nc.update(plain, "utf8"), nc.final()]);
    const nodeTag = nc.getAuthTag().toString("hex");
    const myRaw = Buffer.from(enc.output, "base64");
    assert.equal(myRaw.subarray(0, myRaw.length - 16).toString("hex"), ncCipher.toString("hex"), "GCM 密文部分与 Node 不一致");
    assert.equal(myRaw.subarray(myRaw.length - 16).toString("hex"), nodeTag, "GCM Tag 与 Node 不一致");

    const dec = aesConvert(enc.output, opts, false);
    assert.equal(dec.ok, true, dec.error);
    assert.equal(dec.output, plain);

    // 篡改密文应触发 Tag 失败
    const tampered = Buffer.from(myRaw);
    tampered[0] ^= 1;
    const badDec = aesConvert(tampered.toString("base64"), opts, false);
    assert.equal(badDec.ok, false);
  }
});

test("JWT 解析、过期识别与 HS256 验签", () => {
  const now = Date.now();
  const header = Buffer.from(JSON.stringify({ alg: "HS256", typ: "JWT" })).toString("base64url");
  const payloadObj = { sub: "U10086", name: "林晓", role: "ADMIN", exp: Math.floor(now / 1000) + 3600, iat: Math.floor(now / 1000) - 60 };
  const payload = Buffer.from(JSON.stringify(payloadObj)).toString("base64url");
  const sig = nodeCrypto.createHmac("sha256", "my-secret").update(`${header}.${payload}`).digest("base64url");
  const token = `${header}.${payload}.${sig}`;

  const parsed = parseJwtToken("Bearer " + token, now);
  assert.equal(parsed.ok, true, parsed.error);
  assert.equal(parsed.strippedPrefix, true);
  assert.equal(parsed.payload.name, "林晓");
  assert.equal(parsed.expStateKind, "valid");
  assert.ok(parsed.timeClaims.length >= 2);

  const v1 = verifyJwtHmac(token, "my-secret");
  assert.equal(v1.ok, true, v1.message);
  assert.equal(v1.supported, true);
  const v2 = verifyJwtHmac(token, "wrong-secret");
  assert.equal(v2.ok, false);
  const rsToken = Buffer.from(JSON.stringify({ alg: "RS256", typ: "JWT" })).toString("base64url");
  assert.equal(verifyJwtHmac(`${rsToken}.${payload}.sig`, "x").supported, false);

  // 过期测试
  const expired = { ...payloadObj, exp: Math.floor(now / 1000) - 120 };
  const ep = Buffer.from(JSON.stringify(expired)).toString("base64url");
  assert.equal(parseJwtToken(`${header}.${ep}.${sig}`, now).expStateKind, "expired");
});

test("UUID 与随机密码", () => {
  const uuids = genUuidBatch(100, true, true);
  assert.equal(uuids.length, 100);
  assert.equal(new Set(uuids).size, 100);
  assert.ok(/^[0-9A-F]{32}$/.test(uuids[0]));
  assert.ok(genUuidBatch(1)[0].length === 36);

  const opts = { length: 20, lower: true, upper: true, digits: true, symbols: true, excludeAmbiguous: true };
  const pwds = genPasswordBatch(10, opts);
  for (const p of pwds) {
    assert.equal(p.length, 20);
    assert.match(p, /[a-z]/);
    assert.match(p, /[A-Z]/);
    assert.match(p, /[0-9]/);
    assert.ok(!/[0O1lI]/.test(p));
  }
  assert.equal(passwordStrength(opts).tone, "strong");
});

test("时间戳转换与偏移识别", () => {
  const r1 = parseTimeInput("1798002500", 0);
  assert.equal(r1.ok, true);
  assert.equal(r1.timestampMs, 1798002500000);
  assert.equal(r1.timestampSec, 1798002500);
  const r2 = parseTimeInput("1798002500000", 0);
  assert.equal(r2.timestampMs, r1.timestampMs);
  const r3 = parseTimeInput("2027-01-01 15:30:00", 0);
  assert.equal(r3.ok, true);
  assert.equal(r3.local, "2027-01-01 15:30:00");
  assert.equal(r3.timestampMs % 1000, 0);
  assert.equal(parseTimeInput("not a date").ok, false);
});

test("Cron 解析与未来触发时间", () => {
  // 2027-01-01 是周五
  const base = new Date(2027, 0, 1, 10, 1, 23, 0).getTime();
  const r1 = parseCron("*/5 * * * *", base);
  assert.equal(r1.ok, true, r1.error);
  assert.equal(r1.fieldsCount, 5);
  assert.equal(r1.nextRunsIso[0], "2027-01-01 10:05:00");

  const r2 = parseCron("0 30 9 ? * MON-FRI", base);
  assert.equal(r2.ok, true, r2.error);
  // 周五 10:01 之后 → 下周一 1 月 4 日 09:30:00
  assert.equal(r2.nextRunsIso[0], "2027-01-04 09:30:00");

  const r3 = parseCron("0 0 2 L * ?", base);
  assert.equal(r3.ok, true, r3.error);
  assert.equal(r3.nextRunsIso[0], "2027-01-31 02:00:00");

  const r4 = parseCron("0 0 0 1 JAN *", base);
  assert.equal(r4.ok, true, r4.error);
  assert.equal(r4.nextRunsIso[0], "2028-01-01 00:00:00");

  assert.equal(parseCron("* * *", base).ok, false);
  assert.equal(parseCron("0 99 * * * ?", base).ok, false);
});

test("Diff 性质不变量与统计", () => {
  const a = "line1\nline2\nline3\nline4";
  const b = "line1\nline2-new\nline3\nline4\nline5";
  const r = diffText(a, b);
  assert.equal(r.added, 2);
  assert.equal(r.removed, 1);
  const rebuildA = r.rows.filter((x) => x.type !== "add").map((x) => x.text).join("\n");
  const rebuildB = r.rows.filter((x) => x.type !== "del").map((x) => x.text).join("\n");
  assert.equal(rebuildA, a);
  assert.equal(rebuildB, b);

  // 随机文本不变量压力测试
  let seed = 42;
  const rnd = () => { seed = (seed * 1103515245 + 12345) & 0x7fffffff; return seed; };
  for (let iter = 0; iter < 50; iter++) {
    const pool = ["a", "b", "c", "d", "e"];
    const gen = () => Array.from({ length: rnd() % 25 }, () => pool[rnd() % pool.length]);
    const sa = gen(), sb = gen();
    const d = diffText(sa.join("\n"), sb.join("\n"));
    assert.deepEqual(d.rows.filter((x) => x.type !== "add").map((x) => x.text), sa);
    assert.deepEqual(d.rows.filter((x) => x.type !== "del").map((x) => x.text), sb);
  }
});

test("正则匹配、零宽保护与高亮分段", () => {
  const r = testRegex("(\\w+)@(\\w+)", "", "a@b c@d", "[$1]");
  assert.equal(r.ok, true);
  assert.equal(r.count, 2);
  assert.deepEqual(r.matches[0].groups, ["a", "b"]);
  assert.equal(r.replacedText, "[a] c@d"); // 未勾 g 时替换第一处
  const rg = testRegex("(\\w+)@(\\w+)", "g", "a@b c@d", "[$1]");
  assert.equal(rg.replacedText, "[a] [c]");

  const zero = testRegex("^|(?=e)", "g", "eee");
  assert.equal(zero.ok, true);
  assert.ok(zero.count <= 4);
  assert.equal(testRegex("(", "g", "abc").ok, false);
});

test("Query 与 Header 互转", () => {
  const q = queryToJson("https://example.com/api/user?tag=a&tag=b&name=%E5%BC%A0%E4%B8%89#hash");
  assert.equal(q.ok, true, q.error);
  assert.deepEqual(JSON.parse(q.output), { tag: ["a", "b"], name: "张三" });
  const back = jsonToQuery('{"id": 12, "user": {"name": "张三"}}');
  assert.equal(back.output, "id=12&user.name=%E5%BC%A0%E4%B8%89");

  const rawHdr = "POST /api/order HTTP/1.1\r\nHost: api.example.com\r\nAuthorization: Bearer abc:def\r\nUser-Agent: curl/8.0";
  const hj = convertHeaders(rawHdr, "json");
  assert.equal(hj.ok, true, hj.error);
  assert.equal(JSON.parse(hj.output).Authorization, "Bearer abc:def");
  const hc = convertHeaders(rawHdr, "curl");
  assert.ok(hc.output.includes("-H 'Authorization: Bearer abc:def'"));
  const hm = convertHeaders(rawHdr, "markdown");
  assert.ok(hm.output.includes("| Header | 示例值 | 说明 |"));

  const h2 = convertHeaders(":authority: example.com\ncontent-type: application/json", "json");
  assert.equal(JSON.parse(h2.output)[":authority"], "example.com");
});

test("Properties ↔ YAML 互转与往返一致", () => {
  const props = [
    "# Spring 配置",
    "server.port=8080",
    "spring.datasource.url=jdbc:mysql://127.0.0.1:3306/order_db?useUnicode=true",
    "spring.profiles.active=prod",
    "app.switches.retry=false",
    "myapp.versions=00123",
    "servers[0].host=10.0.0.1",
    "servers[0].port=9001",
    "servers[1].host=10.0.0.2",
  ].join("\n");
  const y = propsToYaml(props);
  assert.equal(y.ok, true, y.error);
  assert.ok(y.output.includes("datasource:"));
  assert.ok(y.output.includes("  - host: 10.0.0.1"));

  const back = yamlToProps(y.output);
  assert.equal(back.ok, true, back.error);
  // 关键值往返保留
  assert.ok(back.output.includes("server.port=8080"));
  assert.ok(back.output.includes("spring.datasource.url=jdbc:mysql://127.0.0.1:3306/order_db?useUnicode=true"));
  assert.ok(back.output.includes("myapp.versions=00123"));
  assert.ok(back.output.includes("servers[0].host=10.0.0.1"));
  assert.ok(back.output.includes("servers[1].host=10.0.0.2"));

  // 列表内嵌对象 YAML 解析
  const y2 = "app:\n  list:\n    - name: 张三\n      age: 20\n    - name: 李四\n      age: 22\n  enabled: true\n";
  const p2 = yamlToProps(y2);
  assert.equal(p2.ok, true, p2.error);
  assert.ok(p2.output.includes("app.list[0].name=张三"), p2.output);
  assert.ok(p2.output.includes("app.list[1].age=22"));
  assert.ok(p2.output.includes("app.enabled=true"));
});

test("IPv4 子网计算", () => {
  const r = calcIpv4Subnet("192.168.1.130", "26", "192.168.1.150");
  assert.equal(r.ok, true, r.error);
  const map = Object.fromEntries(r.rows.map((row) => [row.label, row.value]));
  assert.equal(map["网络地址（子网 ID）"], "192.168.1.128");
  assert.equal(map["子网掩码"], "255.255.255.192");
  assert.equal(map["广播地址"], "192.168.1.191");
  assert.equal(map["通配符 / 反掩码"], "0.0.0.63");
  assert.equal(map["可用主机范围"], "192.168.1.129  –  192.168.1.190");
  assert.equal(r.containsTone, "ok");
  assert.equal(calcIpv4Subnet("192.168.1.130/26", "", "192.168.1.200").containsTone, "err");
  assert.equal(calcIpv4Subnet("192.168.1.130", "255.255.255.192").ok, true);
  assert.equal(calcIpv4Subnet("999.1.1.1", "24").ok, false);
});
