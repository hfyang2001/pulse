<script lang="ts">
  import type { ToolId } from "../../toolkit/catalog";
  import DualToolLayout from "./DualToolLayout.svelte";
  import Select from "../Select.svelte";
  import Icon from "../Icon.svelte";
  import { getToolState } from "./toolState.svelte";
  import {
    computeHash, computeHmac, aesConvert,
    type HashAlg, type AesMode, type TextEncoding,
  } from "../../toolkit/cryptoTools";

  let { toolId }: { toolId: ToolId } = $props();

  const hash = getToolState("crypto-hash", () => ({
    input: "", alg: "SHA-256" as HashAlg, useHmac: false, secret: "my-secret-key",
    fmt: "hex" as "hex" | "base64", upper: false,
  }));
  const aes = getToolState("crypto-aes", () => ({
    input: "", encrypt: true,
    mode: "CBC" as AesMode,
    key: "1234567890abcdef", keyEnc: "utf8" as TextEncoding,
    iv: "abcdef1234567890", ivEnc: "utf8" as TextEncoding,
    cipherEnc: "base64" as "base64" | "hex", upperHex: false,
  }));

  const hashOut = $derived.by(() => {
    if (!hash.input) return { out: "", err: "" };
    try {
      const s = hash.useHmac
        ? computeHmac(hash.alg, hash.secret, hash.input, hash.fmt, hash.upper)
        : computeHash(hash.alg, hash.input, hash.fmt, hash.upper);
      return { out: s, err: "" };
    } catch (e) {
      return { out: "", err: e instanceof Error ? e.message : String(e) };
    }
  });

  const aesRes = $derived(aesConvert(aes.input, {
    mode: aes.mode, key: aes.key, keyEnc: aes.keyEnc, iv: aes.iv, ivEnc: aes.ivEnc,
    cipherEnc: aes.cipherEnc, upperHex: aes.upperHex,
  }, aes.encrypt));

  const algOptions = (["MD5", "SHA-1", "SHA-256", "SHA-384", "SHA-512"] as HashAlg[]).map((a) => ({ value: a, label: a }));
</script>

{#if toolId === "hash"}
  <DualToolLayout
    inputValue={hash.input}
    outputValue={hashOut.out}
    onInput={(v) => (hash.input = v)}
    inputTitle="待摘要文本"
    outputTitle={hash.useHmac ? `HMAC-${hash.alg} 签名结果` : `${hash.alg} 摘要结果`}
    note={hashOut.out ? `输出编码：${hash.fmt === "hex" ? "Hex" + (hash.upper ? "（大写）" : "（小写）") : "Base64"} · 本地纯 TS 计算，密钥不离开浏览器` : ""}
    error={hashOut.err}
    sample="orderNo=SO20270101&amount=29900&nonce=abc123"
    showSwap={false}
  >
    {#snippet options()}
      <span class="opt-lbl">算法</span>
      <Select value={hash.alg} options={algOptions} onchange={(v) => (hash.alg = v as HashAlg)} width="125px" size="sm" searchable={false} ariaLabel="哈希算法" />
      <div class="seg">
        <button type="button" class={{ active: !hash.useHmac }} onclick={() => (hash.useHmac = false)}>普通哈希</button>
        <button type="button" class={{ active: hash.useHmac }} onclick={() => (hash.useHmac = true)}>HMAC（带密钥）</button>
      </div>
      {#if hash.useHmac}
        <div class="hmac-key-box">
          <span class="opt-lbl">密钥</span>
          <input class="input input-sm mono key-input" bind:value={hash.secret} placeholder="输入 HMAC 密钥" aria-label="HMAC 密钥" />
        </div>
      {/if}
      <Select
        value={hash.fmt}
        options={[{ value: "hex", label: "Hex 十六进制" }, { value: "base64", label: "Base64 编码" }]}
        onchange={(v) => (hash.fmt = v as "hex" | "base64")}
        width="140px"
        size="sm"
        searchable={false}
        ariaLabel="输出格式"
      />
      {#if hash.fmt === "hex"}
        <label class="opt-check"><input type="checkbox" bind:checked={hash.upper} /> 大写</label>
      {/if}
    {/snippet}
    {#snippet outputExtraActions()}
      {#if hashOut.out}
        <button type="button" class="btn btn-ghost btn-xs-sm" onclick={() => { hash.fmt = hash.fmt === "hex" ? "base64" : "hex"; }} title="切换 Hex / Base64 输出格式">
          <Icon name="refresh" size={11} /> 转 {hash.fmt === "hex" ? "Base64" : "Hex"}
        </button>
      {/if}
    {/snippet}
  </DualToolLayout>
{:else if toolId === "aes"}
  <DualToolLayout
    inputValue={aes.input}
    outputValue={aesRes.output}
    onInput={(v) => (aes.input = v)}
    inputTitle={aes.encrypt ? "明文输入" : "密文输入"}
    outputTitle={aes.encrypt ? "加密密文输出" : "解密明文输出"}
    note={aes.input.trim() ? aesRes.note : ""}
    error={aesRes.error}
    inputPlaceholder={aes.encrypt ? "输入需要加密的原始文本…" : "粘贴 AES 加密后的 Base64 / Hex 密文…"}
    sample=""
    onSample={() => {
      if (aes.encrypt) {
        aes.input = '{"userId":"U10086","payAmount":29900,"timestamp":1798002500}';
      } else {
        const demo = aesConvert('{"userId":"U10086","payAmount":29900,"timestamp":1798002500}', {
          mode: aes.mode, key: aes.key, keyEnc: aes.keyEnc, iv: aes.iv, ivEnc: aes.ivEnc, cipherEnc: aes.cipherEnc, upperHex: aes.upperHex,
        }, true);
        if (demo.ok) aes.input = demo.output;
        aes.encrypt = false;
      }
    }}
    sampleLabel={aes.encrypt ? "载入示例明文" : "生成示例密文"}
    showSwap={false}
  >
    {#snippet options()}
      <div class="seg">
        <button type="button" class={{ active: aes.encrypt }} onclick={() => { if (!aes.encrypt && aesRes.output) aes.input = aesRes.output; aes.encrypt = true; }}>加密（明文 → 密文）</button>
        <button type="button" class={{ active: !aes.encrypt }} onclick={() => { if (aes.encrypt && aesRes.output) aes.input = aesRes.output; aes.encrypt = false; }}>解密（密文 → 明文）</button>
      </div>
      <Select
        value={aes.mode}
        options={[
          { value: "CBC", label: "CBC 模式（推荐，需 IV）" },
          { value: "ECB", label: "ECB 模式（无需 IV）" },
          { value: "GCM", label: "GCM 认证模式（自动校验 Tag）" },
        ]}
        onchange={(v) => (aes.mode = v as AesMode)}
        width="210px"
        size="sm"
        searchable={false}
        ariaLabel="AES 工作模式"
      />
      <Select
        value={aes.cipherEnc}
        options={[{ value: "base64", label: "密文格式：Base64" }, { value: "hex", label: "密文格式：Hex" }]}
        onchange={(v) => (aes.cipherEnc = v as "base64" | "hex")}
        width="165px"
        size="sm"
        searchable={false}
        ariaLabel="密文格式"
      />
      {#if aes.cipherEnc === "hex"}
        <label class="opt-check"><input type="checkbox" bind:checked={aes.upperHex} /> Hex 大写</label>
      {/if}
    {/snippet}
    {#snippet headerExtra()}
      <div class="aes-params">
        <div class="aes-param-item">
          <div class="aes-param-head">
            <span>密钥 Key（16 / 24 / 32 字节）</span>
            <Select
              value={aes.keyEnc}
              options={[{ value: "utf8", label: "UTF-8 文本" }, { value: "hex", label: "Hex" }, { value: "base64", label: "Base64" }]}
              onchange={(v) => (aes.keyEnc = v as TextEncoding)}
              width="108px"
              size="sm"
              searchable={false}
              ariaLabel="密钥编码"
            />
          </div>
          <input class="input input-sm mono full-in" bind:value={aes.key} placeholder="输入 AES 密钥（字节长度须为 16 / 24 / 32）" aria-label="AES 密钥" />
        </div>
        <div class="aes-param-item">
          <div class="aes-param-head">
            <span>{aes.mode === "CBC" ? "初始向量 IV（16 字节）" : aes.mode === "GCM" ? "随机数 Nonce / IV（建议 12 字节）" : "初始向量 IV（ECB 模式不使用）"}</span>
            <Select
              value={aes.ivEnc}
              options={[{ value: "utf8", label: "UTF-8 文本" }, { value: "hex", label: "Hex" }, { value: "base64", label: "Base64" }]}
              onchange={(v) => (aes.ivEnc = v as TextEncoding)}
              width="108px"
              size="sm"
              searchable={false}
              disabled={aes.mode === "ECB"}
              ariaLabel="IV 编码"
            />
          </div>
          <div class="iv-row">
            <input class="input input-sm mono full-in" bind:value={aes.iv} disabled={aes.mode === "ECB"} placeholder={aes.mode === "ECB" ? "ECB 模式无需 IV" : aes.mode === "GCM" ? "留空则加密时自动生成 12 字节随机 IV" : "输入 16 字节 IV"} aria-label="AES IV" />
          </div>
        </div>
      </div>
    {/snippet}
  </DualToolLayout>
{/if}

<style>
  .opt-check {
    display: inline-flex;
    align-items: center;
    gap: 5px;
    font-size: var(--text-xs);
    color: var(--text-dim);
    cursor: pointer;
    user-select: none;
  }
  .opt-check input { accent-color: var(--accent); margin: 0; }
  .opt-lbl { font-size: var(--text-xs); color: var(--text-dim); white-space: nowrap; }
  .hmac-key-box { display: inline-flex; align-items: center; gap: 6px; }
  .key-input { width: 200px; }
  .aes-params {
    display: grid;
    grid-template-columns: minmax(0, 1fr) minmax(0, 1fr);
    gap: 12px;
  }
  .aes-param-head {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 8px;
    margin-bottom: 5px;
    font-size: var(--text-xs);
    color: var(--text-dim);
  }
  .full-in { width: 100%; }
</style>
