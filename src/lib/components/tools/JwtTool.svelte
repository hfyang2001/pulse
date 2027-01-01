<script lang="ts">
  import Icon from "../Icon.svelte";
  import { parseJwtToken, verifyJwtHmac, computeHmac } from "../../toolkit/cryptoTools";
  import { tokenizeJson } from "../../toolkit/highlightJson";
  import { getToolState, copyToolText, pasteToolText } from "./toolState.svelte";

  const s = getToolState("jwt-tool", () => ({
    token: "", secret: "", secretB64: false,
  }));

  const JWT_SAMPLE_SECRET = "pulse-demo-hs256-secret-2027";

  // 生成与示例密钥匹配的真实可用 JWT 示例
  function buildSampleToken(): string {
    const header = base64Url(new TextEncoder().encode(JSON.stringify({ alg: "HS256", typ: "JWT" })));
    const nowSec = Math.floor(Date.now() / 1000);
    const payloadObj = {
      sub: "U10086", name: "林晓", role: "ADMIN",
      scope: ["order:read", "order:write"],
      iat: nowSec - 300, nbf: nowSec - 300, exp: nowSec + 3600 * 2,
      iss: "https://auth.pulse-demo.local",
    };
    const body = base64Url(new TextEncoder().encode(JSON.stringify(payloadObj)));
    const sig = computeHmac("SHA-256", JWT_SAMPLE_SECRET, `${header}.${body}`, "base64")
      .replace(/\+/g, "-").replace(/\//g, "_").replace(/=+$/, "");
    return `${header}.${body}.${sig}`;
  }
  function base64Url(u8: Uint8Array): string {
    let bin = "";
    for (const b of u8) bin += String.fromCharCode(b);
    return btoa(bin).replace(/\+/g, "-").replace(/\//g, "_").replace(/=+$/, "");
  }

  const parsed = $derived(parseJwtToken(s.token));
  const headerTokens = $derived(tokenizeJson(parsed.headerPretty));
  const payloadTokens = $derived(tokenizeJson(parsed.payloadPretty));
  const verifyRes = $derived(s.token.trim() && s.secret ? verifyJwtHmac(s.token, s.secret, s.secretB64) : null);

  function loadSample() {
    s.token = buildSampleToken();
    s.secret = JWT_SAMPLE_SECRET;
    s.secretB64 = false;
  }
</script>

<div class="jwt-tool">
  <!-- 左栏：Token 输入与密钥验签 -->
  <div class="jwt-left">
    <div class="pane-head">
      <span class="pane-title"><Icon name="key" size={13} /> Token 输入</span>
      <div class="pane-acts">
        <button type="button" class="btn btn-ghost mini-btn" onclick={() => void pasteToolText((t) => (s.token = t))}>粘贴</button>
        <button type="button" class="btn btn-ghost mini-btn" onclick={loadSample}>示例</button>
        <button type="button" class="btn btn-ghost mini-btn" onclick={() => (s.token = "")} disabled={!s.token}>清空</button>
      </div>
    </div>
    <textarea
      class="jwt-input mono"
      bind:value={s.token}
      placeholder="粘贴 JWT Token（支持带 Bearer 前缀的请求头值），自动实时解析…"
      spellcheck="false"
    ></textarea>

    <div class="verify-card">
      <div class="vc-head">
        <span class="vc-title"><Icon name="shield" size={13} /> 签名校验（HMAC 对称密钥）</span>
        <span class="vc-alg mono">{parsed.ok && parsed.alg ? parsed.alg : "HS256/384/512"}</span>
      </div>
      <div class="vc-row">
        <input class="input input-sm mono vc-key" bind:value={s.secret} placeholder="填写签名密钥 Secret，实时自动验签…" aria-label="JWT 签名密钥" />
      </div>
      <label class="vc-b64">
        <input type="checkbox" bind:checked={s.secretB64} /> 密钥本身是 Base64 编码（自动解码后再验签）
      </label>

      {#if verifyRes}
        <div class={["vc-result", { pass: verifyRes.supported && verifyRes.ok, fail: verifyRes.supported && !verifyRes.ok, info: !verifyRes.supported }]}>
          <div class="vcr-line">
            <Icon name={verifyRes.supported && verifyRes.ok ? "checkCircle" : verifyRes.supported ? "xCircle" : "info"} size={13} />
            <span>{verifyRes.message}</span>
          </div>
          {#if verifyRes.computedSig}
            <div class="vcr-sig mono" title={verifyRes.computedSig}>
              期望签名：{verifyRes.computedSig.length > 44 ? verifyRes.computedSig.slice(0, 22) + "…" + verifyRes.computedSig.slice(-18) : verifyRes.computedSig}
            </div>
          {/if}
        </div>
      {:else if parsed.ok}
        <div class="vc-tip">输入密钥即可即时验证 Token 是否被篡改（全程本地计算，不会上传 Token 或密钥）。</div>
      {/if}
    </div>

    <div class="jwt-note">
      <Icon name="info" size={12} />
      <span>RS256 / ES256 为非对称算法（需公钥证书），当前工具提供常用 HS 系列对称密钥验签与通用字段解析。</span>
    </div>
  </div>

  <!-- 右栏：解析结果 -->
  <div class="jwt-right">
    {#if !s.token.trim()}
      <div class="jwt-empty">
        <Icon name="key" size={32} />
        <p>粘贴一个 JWT 以查看解析结果</p>
        <span>点击左上角「示例」可载入一份带有效签名与 exp/iat 时间声明的演示 Token</span>
      </div>
    {:else if !parsed.ok}
      <div class="jwt-error-box">
        <Icon name="warning" size={20} />
        <div>
          <div class="jeb-title">无法解析为普通 JWT</div>
          <div class="jeb-msg">{parsed.error}</div>
        </div>
      </div>
    {:else}
      <div class="jwt-scroll">
        <div class={["exp-banner", parsed.expStateKind]}>
          <span class="exp-dot"></span>
          <span class="exp-text">{parsed.expStateText}</span>
          <span class="exp-badges">
            {#if parsed.strippedPrefix}<span class="eb-badge">已剥离 Bearer</span>{/if}
            {#if parsed.alg}<span class="eb-badge alg mono">alg: {parsed.alg}</span>{/if}
          </span>
        </div>

        <div class="json-card">
          <div class="jc-head">
            <span class="jc-title"><span class="jc-dot hdr"></span> Header · 头部声明（算法与类型）</span>
            <button type="button" class="btn btn-ghost mini-btn" onclick={() => void copyToolText(parsed.headerPretty, "已复制 Header JSON")}>
              <Icon name="copy" size={11} /> 复制 JSON
            </button>
          </div>
          <pre class="json-pre mono">{#each headerTokens as t, i (i)}<span style={t.kind !== "plain" ? "color: var(--tk-" + t.kind + ")" : undefined}>{t.text}</span>{/each}</pre>
        </div>

        <div class="json-card">
          <div class="jc-head">
            <span class="jc-title"><span class="jc-dot pld"></span> Payload · 载荷数据（{Object.keys(parsed.payload).length} 个字段）</span>
            <button type="button" class="btn btn-ghost mini-btn" onclick={() => void copyToolText(parsed.payloadPretty, "已复制 Payload JSON")}>
              <Icon name="copy" size={11} /> 复制 JSON
            </button>
          </div>
          <pre class="json-pre mono">{#each payloadTokens as t, i (i)}<span style={t.kind !== "plain" ? "color: var(--tk-" + t.kind + ")" : undefined}>{t.text}</span>{/each}</pre>
        </div>

        {#if parsed.timeClaims.length > 0}
          <div class="time-card">
            <div class="tc-head">时间声明解读（标准秒/毫秒自动识别）</div>
            <div class="tc-table">
              <div class="tc-row tc-th">
                <span>声明字段</span><span>原始值</span><span>对应本地时间</span><span>相对现在</span><span>状态</span>
              </div>
              {#each parsed.timeClaims as tc (tc.name)}
                <div class="tc-row">
                  <span class="tc-name mono">{tc.name} <em>{tc.label}</em></span>
                  <span class="mono tc-dim">{tc.raw}</span>
                  <span class="mono">{tc.localText}</span>
                  <span class="tc-rel">{tc.relative}</span>
                  <span>
                    {#if tc.state === "expired"}<span class="tc-badge expired">已过期</span>
                    {:else if tc.state === "active"}<span class="tc-badge valid">{tc.name === "exp" ? "有效" : "已生效"}</span>
                    {:else if tc.state === "not-yet"}<span class="tc-badge pending">未生效</span>
                    {:else}<span class="tc-badge neutral">—</span>{/if}
                  </span>
                </div>
              {/each}
            </div>
          </div>
        {/if}
      </div>
    {/if}
  </div>
</div>

<style>
  .jwt-tool {
    flex: 1;
    min-height: 0;
    display: grid;
    grid-template-columns: minmax(320px, 5fr) minmax(0, 7fr);
  }
  .jwt-left {
    display: flex;
    flex-direction: column;
    min-height: 0;
    border-right: 1px solid var(--border);
    background: var(--panel);
  }
  .pane-head {
    flex-shrink: 0;
    display: flex;
    align-items: center;
    justify-content: space-between;
    min-height: 38px;
    padding: 0 12px;
    border-bottom: 1px solid var(--border);
    background: var(--panel);
  }
  .pane-title {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    font-size: var(--text-xs);
    font-weight: var(--weight-semibold);
    color: var(--text-dim);
  }
  .pane-acts { display: flex; gap: 2px; }
  .mini-btn { padding: 2px 7px; font-size: 11px; height: 24px; min-height: 24px; }

  .jwt-input {
    flex: 1;
    min-height: 100px;
    resize: none;
    border: 0;
    border-bottom: 1px solid var(--border);
    padding: 12px 14px;
    background: var(--inset);
    color: var(--text-code);
    font-family: var(--mono);
    font-size: 12.5px;
    line-height: 1.65;
    outline: none;
    word-break: break-all;
  }
  .jwt-input::placeholder { color: var(--text-faint); }

  .verify-card {
    flex-shrink: 0;
    margin: 12px;
    padding: 12px;
    border: 1px solid var(--border);
    border-radius: var(--r-md);
    background: var(--panel-inset);
  }
  .vc-head { display: flex; align-items: center; justify-content: space-between; margin-bottom: 10px; }
  .vc-title { display: inline-flex; align-items: center; gap: 6px; font-size: var(--text-sm); font-weight: var(--weight-semibold); color: var(--text-strong); }
  .vc-alg { font-size: 11px; color: var(--accent-ink); background: var(--accent-soft); padding: 1px 7px; border-radius: var(--r-sm); }
  .vc-row { margin-bottom: 8px; }
  .vc-key { width: 100%; }
  .vc-b64 { display: flex; align-items: center; gap: 5px; font-size: 11.5px; color: var(--text-dim); cursor: pointer; }
  .vc-b64 input { accent-color: var(--accent); margin: 0; }

  .vc-result {
    margin-top: 10px;
    padding: 8px 10px;
    border-radius: var(--r-sm);
    font-size: var(--text-xs);
    border: 1px solid transparent;
  }
  .vc-result.pass { background: rgba(46, 196, 141, 0.1); color: var(--ok); border-color: rgba(46, 196, 141, 0.25); }
  .vc-result.fail { background: rgba(240, 98, 110, 0.1); color: var(--danger); border-color: rgba(240, 98, 110, 0.25); }
  .vc-result.info { background: var(--surface-1); color: var(--text-dim); }
  .vcr-line { display: flex; align-items: flex-start; gap: 6px; line-height: 1.5; }
  .vcr-line :global(svg) { flex-shrink: 0; margin-top: 2px; }
  .vcr-sig { margin-top: 5px; font-size: 10.5px; color: var(--text-dim); word-break: break-all; }
  .vc-tip { margin-top: 10px; font-size: 11.5px; color: var(--text-faint); line-height: 1.5; }

  .jwt-note {
    flex-shrink: 0;
    display: flex;
    align-items: flex-start;
    gap: 6px;
    padding: 0 14px 12px;
    font-size: 11px;
    color: var(--text-faint);
    line-height: 1.5;
  }
  .jwt-note :global(svg) { flex-shrink: 0; margin-top: 2px; }

  .jwt-right {
    min-width: 0;
    min-height: 0;
    background: var(--panel-inset);
    display: flex;
    flex-direction: column;
  }
  .jwt-scroll {
    flex: 1;
    min-height: 0;
    overflow-y: auto;
    padding: 12px 14px 16px;
    display: flex;
    flex-direction: column;
    gap: 12px;
  }
  .jwt-empty {
    flex: 1;
    display: flex;
    flex-direction: column;
    align-items: center;
    justify-content: center;
    gap: 10px;
    color: var(--text-faint);
    text-align: center;
    padding: 24px;
  }
  .jwt-empty p { margin: 4px 0 0; font-size: var(--text-md); color: var(--text-dim); }
  .jwt-empty span { font-size: var(--text-xs); }

  .jwt-error-box {
    margin: 14px;
    padding: 14px;
    display: flex;
    gap: 10px;
    align-items: flex-start;
    border-radius: var(--r-md);
    background: rgba(240, 98, 110, 0.1);
    border: 1px solid rgba(240, 98, 110, 0.3);
    color: var(--danger);
  }
  .jeb-title { font-weight: var(--weight-semibold); margin-bottom: 4px; }
  .jeb-msg { font-size: var(--text-sm); color: var(--text-dim); line-height: 1.6; }

  .exp-banner {
    display: flex;
    align-items: center;
    gap: 8px;
    padding: 10px 12px;
    border-radius: var(--r-md);
    border: 1px solid var(--border);
    background: var(--panel);
  }
  .exp-dot { width: 8px; height: 8px; border-radius: 50%; flex-shrink: 0; }
  .exp-banner.valid .exp-dot { background: var(--ok); box-shadow: 0 0 0 3px rgba(46, 196, 141, 0.16); }
  .exp-banner.expired .exp-dot { background: var(--danger); box-shadow: 0 0 0 3px rgba(240, 98, 110, 0.16); }
  .exp-banner.none .exp-dot { background: var(--text-faint); }
  .exp-text { font-size: var(--text-sm); font-weight: var(--weight-medium); color: var(--text-strong); flex: 1; min-width: 0; }
  .exp-banner.expired .exp-text { color: var(--danger); }
  .exp-banner.valid .exp-text { color: var(--ok); }
  .exp-badges { display: flex; gap: 6px; flex-shrink: 0; }
  .eb-badge { font-size: 10.5px; padding: 2px 6px; border-radius: var(--r-xs); background: var(--surface-2); color: var(--text-dim); }
  .eb-badge.alg { background: var(--accent-soft); color: var(--accent-ink); }

  .json-card {
    border: 1px solid var(--border);
    border-radius: var(--r-md);
    background: var(--panel);
    overflow: hidden;
  }
  .jc-head {
    display: flex;
    align-items: center;
    justify-content: space-between;
    padding: 5px 10px 5px 12px;
    border-bottom: 1px solid var(--border);
    background: var(--panel-inset);
  }
  .jc-title { display: inline-flex; align-items: center; gap: 7px; font-size: var(--text-xs); font-weight: var(--weight-semibold); color: var(--text-strong); }
  .jc-dot { width: 7px; height: 7px; border-radius: 2px; }
  .jc-dot.hdr { background: #f472b6; }
  .jc-dot.pld { background: #38bdf8; }
  .json-pre {
    margin: 0;
    padding: 10px 12px;
    font-size: 12.5px;
    line-height: 1.6;
    white-space: pre-wrap;
    word-break: break-word;
    color: var(--text-code);
  }
  :global(html) { --tk-key: #0369a1; --tk-str: #15803d; --tk-num: #b45309; --tk-bool: #7e22ce; --tk-null: #64748b; }
  :global(html[data-theme="dark"]) { --tk-key: #7dd3fc; --tk-str: #4ade80; --tk-num: #fbbf24; --tk-bool: #c084fc; --tk-null: #94a3b8; }

  .time-card {
    border: 1px solid var(--border);
    border-radius: var(--r-md);
    background: var(--panel);
    overflow: hidden;
  }
  .tc-head { padding: 7px 12px; font-size: var(--text-xs); font-weight: var(--weight-semibold); color: var(--text-dim); border-bottom: 1px solid var(--border); background: var(--panel-inset); }
  .tc-row {
    display: grid;
    grid-template-columns: 1.2fr 1.1fr 1.45fr 0.9fr 0.7fr;
    align-items: center;
    gap: 8px;
    padding: 7px 12px;
    font-size: 11.5px;
    border-bottom: 1px solid var(--border);
  }
  .tc-row:last-child { border-bottom: 0; }
  .tc-th { font-size: 11px; color: var(--text-faint); background: var(--panel); }
  .tc-name { color: var(--accent-ink); font-weight: var(--weight-medium); }
  .tc-name em { font-style: normal; color: var(--text-faint); font-family: inherit; font-size: 10.5px; margin-left: 3px; }
  .tc-dim { color: var(--text-dim); }
  .tc-rel { color: var(--text-dim); }
  .tc-badge { display: inline-block; font-size: 10.5px; padding: 1px 7px; border-radius: var(--r-xs); }
  .tc-badge.expired { background: rgba(240, 98, 110, 0.12); color: var(--danger); }
  .tc-badge.valid { background: rgba(46, 196, 141, 0.12); color: var(--ok); }
  .tc-badge.pending { background: rgba(229, 174, 56, 0.14); color: var(--warn); }
  .tc-badge.neutral { background: var(--surface-2); color: var(--text-dim); }
</style>
