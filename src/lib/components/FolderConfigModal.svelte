<script lang="ts">
  import { onMount } from "svelte";
  import { app, emptyAuth, normalizeAuth } from "../store.svelte";
  import { api, errorText } from "../api";
  import type { AuthConfig } from "../types";
  import Modal from "./Modal.svelte";
  import Icon from "./Icon.svelte";
  import Select, { type SelectOption } from "./Select.svelte";

  const AUTH_KINDS: SelectOption[] = [
    { value: "none", label: "不配置（不参与继承）" },
    { value: "bearer", label: "Bearer Token" },
    { value: "apiKey", label: "API Key" },
    { value: "basic", label: "Basic Auth" },
    { value: "jwt", label: "JWT 自动签发（HMAC）" },
  ];
  const APIKEY_IN: SelectOption[] = [
    { value: "header", label: "请求头（Header）" },
    { value: "query", label: "查询参数（Query）" },
  ];
  const JWT_ALGS: SelectOption[] = [
    { value: "HS256", label: "HS256" },
    { value: "HS384", label: "HS384" },
    { value: "HS512", label: "HS512" },
  ];

  let loading = $state(true);
  let saving = $state(false);
  let loadError = $state<string | null>(null);
  let authKind = $state("none");
  let auth = $state<AuthConfig>(emptyAuth());
  let preScript = $state("");
  let postScript = $state("");

  const folder = $derived(app.folderConfigTarget);

  onMount(() => {
    void load();
  });

  async function load() {
    if (!folder) {
      loading = false;
      return;
    }
    loading = true;
    loadError = null;
    try {
      const cfg = await api.getFolderConfig(folder.id);
      const a = normalizeAuth(cfg.auth);
      auth = a;
      authKind = cfg.auth && a.kind && a.kind !== "none" ? a.kind : "none";
      preScript = cfg.preScript ?? "";
      postScript = cfg.postScript ?? "";
    } catch (e) {
      loadError = errorText(e);
    } finally {
      loading = false;
    }
  }

  function close() {
    app.modal = null;
    app.folderConfigTarget = null;
  }

  async function save() {
    if (!folder || saving) return;
    saving = true;
    try {
      const payloadAuth: AuthConfig | null =
        authKind === "none" ? null : { ...($state.snapshot(auth) as AuthConfig), kind: authKind };
      await api.saveFolderConfig({
        folderId: folder.id,
        auth: payloadAuth,
        preScript,
        postScript,
        updatedAt: 0,
      });
      app.toast("目录鉴权与脚本已保存", "ok");
      close();
    } catch (e) {
      app.toast("保存目录配置失败：" + errorText(e), "err");
    } finally {
      saving = false;
    }
  }
</script>

<Modal title="目录鉴权与脚本" width={640} onclose={close}>
  {#if loading}
    <p class="hint">正在读取目录配置…</p>
  {:else if loadError}
    <div class="err"><Icon name="warning" size={14} /> <span>{loadError}</span></div>
  {:else if folder}
    <div class="form">
      <div class="note-card">
        <Icon name="info" size={14} />
        <span>
          为目录 <b>{folder.name || "未命名目录"}</b> 配置统一鉴权与前置/后置脚本：子目录接口的认证设为「继承目录认证」时会沿目录树向上查找最近一套配置；
          目录脚本按 <b>根目录 → 当前目录 → 接口自身</b> 顺序执行，并共享同一沙箱上下文。
        </span>
      </div>

      <div class="group">
        <div class="group-title"><Icon name="sliders" size={13} /> 目录鉴权</div>
        <div class="frow">
          <label class="lbl" for="fc-auth-kind">认证方式</label>
          <Select
            id="fc-auth-kind"
            value={authKind}
            options={AUTH_KINDS}
            onchange={(v) => (authKind = v)}
            width="100%"
            searchable={false}
            ariaLabel="目录认证方式"
          />
        </div>
        {#if authKind === "bearer"}
          <label class="frow-col">
            <span class="lbl">Token</span>
            <input class="input mono" bind:value={auth.token} placeholder={"例如 {{token}}，发送时替换为变量"} spellcheck="false" />
          </label>
        {:else if authKind === "apiKey"}
          <div class="grid2">
            <label class="frow-col">
              <span class="lbl">Key 名称</span>
              <input class="input mono" bind:value={auth.apiKey} placeholder="X-API-Key" spellcheck="false" />
            </label>
            <label class="frow-col">
              <span class="lbl">Key 值</span>
              <input class="input mono" bind:value={auth.apiKeyValue} placeholder={"{{apiKey}}"} spellcheck="false" />
            </label>
          </div>
          <label class="frow-col">
            <span class="lbl">写入位置</span>
            <Select
              value={auth.apiKeyIn || "header"}
              options={APIKEY_IN}
              onchange={(v) => (auth.apiKeyIn = v)}
              width="100%"
              searchable={false}
              ariaLabel="API Key 写入位置"
            />
          </label>
        {:else if authKind === "basic"}
          <div class="grid2">
            <label class="frow-col">
              <span class="lbl">用户名</span>
              <input class="input mono" bind:value={auth.username} placeholder="username" spellcheck="false" />
            </label>
            <label class="frow-col">
              <span class="lbl">密码</span>
              <input class="input mono" type="password" bind:value={auth.password} placeholder="password" spellcheck="false" />
            </label>
          </div>
        {:else if authKind === "jwt"}
          <div class="grid2">
            <label class="frow-col">
              <span class="lbl">签名算法</span>
              <Select
                value={auth.jwtAlgorithm || "HS256"}
                options={JWT_ALGS}
                onchange={(v) => (auth.jwtAlgorithm = v)}
                width="100%"
                searchable={false}
                ariaLabel="JWT 签名算法"
              />
            </label>
            <label class="frow-col">
              <span class="lbl">签名密钥</span>
              <input class="input mono" type="password" bind:value={auth.jwtSecret} placeholder={"{{jwtSecret}}"} spellcheck="false" />
            </label>
          </div>
          <div class="grid2">
            <label class="frow-col">
              <span class="lbl">有效期（秒）</span>
              <input class="input mono" type="number" min="0" bind:value={auth.jwtExpSeconds} placeholder="3600" spellcheck="false" />
            </label>
            <label class="frow-col">
              <span class="lbl">自定义声明（JSON）</span>
              <input class="input mono" bind:value={auth.jwtClaims} placeholder={'{"sub":"u1","role":"admin"}'} spellcheck="false" />
            </label>
          </div>
        {:else}
          <p class="hint">当前目录不配置鉴权；子目录与接口继承时会继续向上查找。</p>
        {/if}
      </div>

      <div class="group">
        <div class="group-title"><Icon name="code" size={13} /> 继承脚本</div>
        <label class="frow-col">
          <span class="lbl">前置脚本（可读写变量、修改请求头 / URL / Body）</span>
          <textarea
            class="input mono script-area"
            rows="4"
            bind:value={preScript}
            placeholder={"// 例：为目录下所有请求统一加时间戳与租户头\nvar ts = String(Date.now());\npm.request.headers.upsert('X-Tenant', pm.variables.get('tenantId') || 'default');"}
            spellcheck="false"
          ></textarea>
        </label>
        <label class="frow-col">
          <span class="lbl">后置脚本（可读取响应、提取变量、断言）</span>
          <textarea
            class="input mono script-area"
            rows="4"
            bind:value={postScript}
            placeholder={"// 例：统一记录业务码\nvar j = pm.response.json();\nconsole.log('code', j.code);"}
            spellcheck="false"
          ></textarea>
        </label>
        <p class="hint">继承脚本与接口脚本共享变量和函数；接口自身脚本为空时也会执行目录脚本。脚本在应用内置引擎中运行（单次 8 秒超时）。</p>
      </div>

      <div class="actions">
        <span style="flex: 1"></span>
        <button class="btn btn-ghost" onclick={close} disabled={saving}>取消</button>
        <button class="btn btn-primary" onclick={() => void save()} disabled={saving}>
          <Icon name="save" size={13} /> {saving ? "保存中…" : "保存目录配置"}
        </button>
      </div>
    </div>
  {/if}
</Modal>

<style>
  .form {
    display: flex;
    flex-direction: column;
    gap: var(--sp-5);
  }
  .note-card {
    display: flex;
    align-items: flex-start;
    gap: 6px;
    padding: 8px 10px;
    border-radius: var(--r-lg);
    border: 1px solid rgba(var(--accent-rgb), 0.2);
    background: var(--accent-soft);
    color: var(--text-dim);
    font-size: var(--text-xs);
    line-height: var(--lh-base);
  }
  .note-card > :global(svg) {
    flex-shrink: 0;
    margin-top: 2px;
    color: var(--accent-ink);
  }
  .group {
    display: flex;
    flex-direction: column;
    gap: var(--sp-4);
    padding: 12px;
    border: 1px solid var(--border);
    border-radius: var(--r-lg);
    background: var(--surface-1);
  }
  .group-title {
    display: flex;
    align-items: center;
    gap: 6px;
    font-size: var(--text-sm);
    font-weight: var(--weight-semibold);
    color: var(--text-strong);
  }
  .frow {
    display: grid;
    grid-template-columns: 110px minmax(0, 1fr);
    align-items: center;
    gap: var(--sp-4);
  }
  .frow-col {
    display: flex;
    flex-direction: column;
    gap: 4px;
    min-width: 0;
  }
  .grid2 {
    display: grid;
    grid-template-columns: minmax(0, 1fr) minmax(0, 1fr);
    gap: var(--sp-4);
  }
  .lbl {
    font-size: var(--text-xs);
    color: var(--text-dim);
    font-weight: var(--weight-medium);
  }
  .script-area {
    min-height: 88px;
    font-size: var(--text-xs);
    line-height: 1.55;
  }
  .hint {
    margin: 0;
    font-size: var(--text-xs);
    line-height: var(--lh-loose);
    color: var(--text-faint);
  }
  .err {
    display: flex;
    align-items: flex-start;
    gap: 6px;
    padding: 8px 10px;
    border-radius: var(--r-md);
    border: 1px solid rgba(251, 113, 133, 0.28);
    background: rgba(251, 113, 133, 0.09);
    color: var(--danger);
    font-size: var(--text-xs);
  }
  .actions {
    display: flex;
    align-items: center;
    gap: var(--sp-4);
  }
</style>
