<script lang="ts">
  import { app } from "../store.svelte";
  import Modal from "./Modal.svelte";
  import Icon from "./Icon.svelte";
  import Select, { type SelectOption } from "./Select.svelte";
  import { uid } from "../format";
  import type { Cookie } from "../types";

  let cookies = $state<Cookie[]>($state.snapshot(app.cookies) as Cookie[]);
  let domainFilter = $state<string>("__all");
  let saving = $state(false);
  let dirty = $state(false);

  function normDomain(d: string): string {
    return d.trim().toLowerCase().replace(/^\./, "");
  }

  const domains = $derived.by(() => {
    const set = new Set<string>();
    for (const c of cookies) {
      const d = normDomain(c.domain);
      if (d) set.add(d);
    }
    return [...set].sort();
  });

  const filtered = $derived(
    domainFilter === "__all" ? cookies : cookies.filter((c) => normDomain(c.domain) === domainFilter),
  );

  const domainSelectOptions = $derived<SelectOption[]>([
    { value: "__all", label: "全部域", hint: String(cookies.length), icon: "globe" },
    ...domains.map((d) => ({ value: d, label: d, hint: String(countOfDomain(d)) })),
  ]);

  function countOfDomain(d: string): number {
    return cookies.filter((c) => normDomain(c.domain) === d).length;
  }

  function defaultDomain(): string {
    if (domainFilter !== "__all") return domainFilter;
    const url = app.draft?.url ?? "";
    try {
      const u = new URL(url.replace(/\{\{[^}]*\}\}/g, "placeholder"));
      if (u.hostname) return u.hostname;
    } catch {
      /* ignore */
    }
    return "localhost";
  }

  function addCookie() {
    cookies.push({
      id: uid(),
      projectId: app.activeProjectId ?? "",
      domain: defaultDomain(),
      name: "",
      value: "",
      path: "/",
      expiresAt: null,
      httpOnly: false,
      secure: false,
      sameSite: "Lax",
      enabled: true,
      createdAt: 0,
      updatedAt: 0,
    });
    dirty = true;
  }

  function removeAt(c: Cookie) {
    const idx = cookies.findIndex((x) => x.id === c.id);
    if (idx >= 0) cookies.splice(idx, 1);
    dirty = true;
  }

  function removeDomain() {
    if (domainFilter === "__all") return;
    for (let i = cookies.length - 1; i >= 0; i--) {
      if (normDomain(cookies[i].domain) === domainFilter) cookies.splice(i, 1);
    }
    domainFilter = "__all";
    dirty = true;
  }

  function toLocalInput(ms: number | null): string {
    if (ms == null) return "";
    const d = new Date(ms);
    if (Number.isNaN(d.getTime())) return "";
    const p = (n: number) => String(n).padStart(2, "0");
    return `${d.getFullYear()}-${p(d.getMonth() + 1)}-${p(d.getDate())}T${p(d.getHours())}:${p(d.getMinutes())}`;
  }

  function onExpiresChange(c: Cookie, raw: string) {
    if (!raw) {
      c.expiresAt = null;
      dirty = true;
      return;
    }
    const ms = new Date(raw).getTime();
    c.expiresAt = Number.isNaN(ms) ? null : ms;
    dirty = true;
  }

  async function save() {
    if (saving) return;
    saving = true;
    const ok = await app.saveCookies($state.snapshot(cookies) as Cookie[]);
    saving = false;
    if (ok) dirty = false;
  }

  const enabledCount = $derived(cookies.filter((c) => c.enabled).length);
</script>

<Modal title="Cookies 管理" width={1000} onclose={() => (app.modal = null)}>
  <div class="ck-toolbar">
    <div class="ck-filter">
      <label class="lbl" for="ck-domain">域筛选</label>
      <Select
        value={domainFilter}
        options={domainSelectOptions}
        onchange={(v) => (domainFilter = v)}
        width="260px"
        ariaLabel="按域筛选 Cookie"
        id="ck-domain"
      />
    </div>
    <button
      class="btn btn-ghost btn-sm"
      onclick={removeDomain}
      disabled={domainFilter === "__all" || filtered.length === 0}
      title="删除当前筛选域下的全部 Cookie"
    >
      <Icon name="trash" size={13} /> 删除该域全部
    </button>
    <span style="flex: 1"></span>
    <button class="btn btn-subtle btn-sm" onclick={addCookie}>
      <Icon name="plus" size={13} /> 添加 Cookie
    </button>
  </div>

  <div class="kv">
    {#if filtered.length === 0}
      <div class="empty">
        <span class="empty-ico"><Icon name="cookie" size={20} /></span>
        {#if cookies.length === 0}
          <div class="empty-title">还没有保存的 Cookie</div>
          <div class="empty-sub">发送请求时，响应中的 Set-Cookie 会自动入库并用于后续请求；也可以点击右上角「添加 Cookie」手动创建。</div>
        {:else}
          <div class="empty-title">当前筛选域下没有 Cookie</div>
          <div class="empty-sub">切换域筛选，或点击右上角「添加 Cookie」新增。</div>
        {/if}
      </div>
    {:else}
      <div class="kv-scroll">
        <div class="ck-head">
          <span title="启用">启用</span>
          <span>域</span>
          <span>名称</span>
          <span>值</span>
          <span>路径</span>
          <span>过期时间（空 = 会话）</span>
          <span class="c-flag" title="HttpOnly">H</span>
          <span class="c-flag" title="Secure">S</span>
          <span></span>
        </div>
        {#each filtered as c (c.id)}
          <div class={["ck-row", { off: !c.enabled }]}>
            <span class="c-flag"><input type="checkbox" bind:checked={c.enabled} aria-label="启用该 Cookie" /></span>
            <input class="cell" bind:value={c.domain} oninput={() => (dirty = true)} placeholder="example.com" spellcheck="false" autocomplete="off" aria-label="Cookie 域" />
            <input class="cell" bind:value={c.name} oninput={() => (dirty = true)} placeholder="name" spellcheck="false" autocomplete="off" aria-label="Cookie 名称" />
            <input class="cell" bind:value={c.value} oninput={() => (dirty = true)} placeholder="value" spellcheck="false" autocomplete="off" aria-label="Cookie 值" />
            <input class="cell center" bind:value={c.path} oninput={() => (dirty = true)} placeholder="/" spellcheck="false" autocomplete="off" aria-label="Cookie 路径" />
            <input
              class="cell expires"
              type="datetime-local"
              value={toLocalInput(c.expiresAt)}
              onchange={(e) => onExpiresChange(c, e.currentTarget.value)}
              aria-label="Cookie 过期时间"
            />
            <span class="c-flag"><input type="checkbox" bind:checked={c.httpOnly} onchange={() => (dirty = true)} aria-label="HttpOnly" title="HttpOnly" /></span>
            <span class="c-flag"><input type="checkbox" bind:checked={c.secure} onchange={() => (dirty = true)} aria-label="Secure" title="Secure" /></span>
            <span class="c-act">
              <button class="icon-btn sm danger del" onclick={() => removeAt(c)} title="删除该 Cookie" aria-label="删除该 Cookie">
                <Icon name="close" size={13} />
              </button>
            </span>
          </div>
        {/each}
      </div>
    {/if}
  </div>

  <p class="ck-hint">
    启用的 Cookie 在发送请求时按域名 / 路径 / Secure 匹配并附加 <code>Cookie</code> 请求头（同名按更具体路径优先，手动设置的 <code>Cookie</code> 请求头会保留并追加）；响应 <code>Set-Cookie</code> 会自动写入（<code>Max-Age=0</code> 或已过期则删除）。
  </p>

  {#snippet footer()}
    <span class="ck-count"><span class="num">{cookies.length}</span> 条 Cookie · <span class="num">{enabledCount}</span> 条启用</span>
    <span style="flex: 1"></span>
    {#if dirty}<span class="dirty-note"><i></i> 有未保存的修改</span>{/if}
    <button class="btn btn-ghost" onclick={() => (app.modal = null)}>取消</button>
    <button class="btn btn-primary" onclick={save} disabled={saving}>{saving ? "保存中…" : "保存 Cookie"}</button>
  {/snippet}
</Modal>

<style>
  .ck-toolbar {
    display: flex;
    align-items: center;
    gap: var(--sp-5);
    margin-bottom: var(--sp-6);
  }
  .ck-filter {
    display: flex;
    align-items: center;
    gap: var(--sp-4);
  }
  .lbl {
    font-size: var(--text-sm);
    font-weight: var(--weight-medium);
    color: var(--text-dim);
    white-space: nowrap;
  }
  .kv {
    border: 1px solid var(--border);
    border-radius: var(--r-lg);
    background: var(--surface-1);
    overflow: hidden;
  }
  .kv-scroll {
    max-height: 320px;
    overflow-y: auto;
    overscroll-behavior: contain;
  }
  .ck-head,
  .ck-row {
    display: grid;
    grid-template-columns: 40px 128px 108px minmax(110px, 1fr) 54px 168px 24px 24px 30px;
    gap: var(--sp-4);
    align-items: center;
  }
  .ck-head {
    position: sticky;
    top: 0;
    z-index: 1;
    height: 30px;
    padding: 0 var(--sp-5);
    background: var(--surface-2);
    border-bottom: 1px solid var(--border);
    font-size: var(--text-2xs);
    font-weight: var(--weight-semibold);
    letter-spacing: var(--tracking-wide);
    text-transform: uppercase;
    color: var(--text-faint);
  }
  .ck-head > span:first-child {
    text-align: center;
  }
  .c-flag {
    display: flex;
    justify-content: center;
  }
  .c-act {
    display: flex;
    justify-content: center;
  }
  .ck-row {
    padding: 2px var(--sp-5);
    border-bottom: 1px solid var(--divider);
    transition: background var(--dur-1) var(--ease);
  }
  .ck-row:last-child {
    border-bottom: none;
  }
  .ck-row:hover,
  .ck-row:focus-within {
    background: var(--hover);
  }
  .ck-row.off .cell {
    opacity: 0.45;
    text-decoration: line-through;
  }
  .cell {
    width: 100%;
    min-width: 0;
    height: 30px;
    padding: 0 8px;
    border-radius: var(--r-sm);
    border: 1px solid transparent;
    background: transparent;
    color: var(--text);
    font-family: var(--mono);
    font-size: var(--text-sm);
    outline: none;
    transition: border-color var(--dur-1) var(--ease), background var(--dur-1) var(--ease),
      box-shadow var(--dur-2) var(--ease);
  }
  .cell.center {
    text-align: center;
  }
  .cell::placeholder {
    color: var(--text-faint);
    font-family: var(--font);
  }
  .cell:hover {
    background: var(--surface-2);
  }
  .cell:focus {
    border-color: rgba(var(--accent-rgb), 0.6);
    background: var(--surface-2);
    box-shadow: var(--ring);
  }
  .cell.expires {
    font-family: var(--font);
    font-size: var(--text-xs);
    padding: 0 4px;
    color: var(--text-dim);
  }
  .del {
    opacity: 0;
    transition: opacity var(--dur-1) var(--ease);
  }
  .ck-row:hover .del,
  .ck-row:focus-within .del,
  .del:focus-visible {
    opacity: 1;
  }
  .empty {
    display: flex;
    flex-direction: column;
    align-items: center;
    gap: 4px;
    padding: 42px 20px;
    text-align: center;
  }
  .empty-ico {
    display: inline-flex;
    align-items: center;
    justify-content: center;
    width: 38px;
    height: 38px;
    margin-bottom: 4px;
    border-radius: var(--r-lg);
    background: var(--surface-2);
    border: 1px solid var(--border);
    color: var(--text-faint);
  }
  .empty-title {
    font-size: var(--text-base);
    font-weight: var(--weight-medium);
    color: var(--text-dim);
  }
  .empty-sub {
    max-width: 420px;
    font-size: var(--text-xs);
    line-height: var(--lh-loose);
    color: var(--text-faint);
  }
  .ck-hint {
    margin: var(--sp-6) 0 0;
    font-size: var(--text-xs);
    line-height: var(--lh-loose);
    color: var(--text-faint);
  }
  .ck-hint code {
    font-family: var(--mono);
    font-size: var(--text-xs);
    padding: 1px 5px;
    border-radius: var(--r-xs);
    background: rgba(var(--tint), 0.07);
    color: var(--accent-ink);
  }
  .ck-count {
    font-size: var(--text-xs);
    color: var(--text-faint);
  }
  .dirty-note {
    display: inline-flex;
    align-items: center;
    gap: 5px;
    font-size: var(--text-xs);
    font-weight: var(--weight-medium);
    color: var(--warn);
  }
  .dirty-note i {
    width: 6px;
    height: 6px;
    border-radius: 50%;
    background: var(--warn);
    box-shadow: 0 0 8px rgba(251, 191, 36, 0.75);
  }
</style>
