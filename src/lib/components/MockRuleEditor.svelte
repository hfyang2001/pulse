<script lang="ts">
  import { onDestroy, untrack } from "svelte";
  import { app } from "../store.svelte";
  import { api, errorText } from "../api";
  import type { KV, MockRule } from "../types";
  import Icon from "./Icon.svelte";
  import KVEditor from "./KVEditor.svelte";
  import Select, { type SelectOption } from "./Select.svelte";
  import { methodSlug, uid } from "../format";

  interface Props {
    rule: MockRule;
    isNew: boolean;
    onSaved: (rule: MockRule) => void;
    onDeleted: (id: string) => void;
  }
  let { rule, isNew, onSaved, onDeleted }: Props = $props();

  interface MockForm {
    id: string;
    name: string;
    method: string;
    path: string;
    matchQuery: string;
    matchHeaders: KV[];
    statusCode: string;
    headers: KV[];
    body: string;
    delayMs: string;
    enabled: boolean;
    sortOrder: number;
    createdAt: number;
  }

  const METHODS = ["GET", "POST", "PUT", "PATCH", "DELETE", "HEAD", "OPTIONS", "ANY"];
  const METHOD_OPTIONS: SelectOption[] = METHODS.map((m) =>
    m === "ANY" ? { value: m, label: "ANY（任意方法）" } : { value: m, label: m, tone: methodSlug(m) },
  );
  const BODY_PLACEHOLDER =
    '{"code": 0, "message": "ok", "data": {"id": {{$randomInt}}, "uuid": "{{$uuid}}", "time": {{$timestamp}}}}';
  const VARIABLES = ["{{$randomInt}}", "{{$uuid}}", "{{$timestamp}}", "{{$date}}", "{{$timestampMs}}"];

  function cloneKV(rows: KV[] | undefined): KV[] {
    return (rows ?? []).map((r) => ({
      key: r?.key ?? "",
      value: r?.value ?? "",
      enabled: r?.enabled !== false,
      description: r?.description ?? "",
    }));
  }

  function toForm(r: MockRule): MockForm {
    return {
      id: r.id ?? "",
      name: r.name ?? "",
      method: r.method || "GET",
      path: r.path ?? "",
      matchQuery: r.matchQuery ?? "",
      matchHeaders: cloneKV(r.matchHeaders),
      statusCode: String(r.statusCode || 200),
      headers: cloneKV(r.headers),
      body: r.body ?? "",
      delayMs: String(r.delayMs ?? 0),
      enabled: r.enabled !== false,
      sortOrder: r.sortOrder ?? 0,
      createdAt: r.createdAt ?? 0,
    };
  }

  function cleanKV(rows: KV[]): KV[] {
    return rows
      .filter((r) => (r.key ?? "").trim() !== "" || (r.value ?? "").trim() !== "")
      .map((r) => ({
        key: (r.key ?? "").trim(),
        value: r.value ?? "",
        enabled: r.enabled !== false,
        description: r.description ?? "",
      }));
  }

  function clampInt(text: string, def: number, min: number, max: number): number {
    const v = Math.floor(Number(text));
    if (!Number.isFinite(v)) return def;
    return Math.min(max, Math.max(min, v));
  }

  let form = $state<MockForm>(untrack(() => toForm(rule)));
  let saving = $state(false);
  let deleting = $state(false);
  let confirmDelete = $state(false);
  let confirmTimer: number | null = null;

  function clearConfirm() {
    confirmDelete = false;
    if (confirmTimer !== null) {
      window.clearTimeout(confirmTimer);
      confirmTimer = null;
    }
  }

  async function save() {
    if (saving || deleting) return;
    const path = form.path.trim();
    if (!path) {
      app.toast("请填写匹配路径，如 /api/users", "err");
      return;
    }
    const pid = app.activeProjectId ?? rule.projectId ?? "";
    if (!pid) {
      app.toast("当前未选择项目，无法保存规则", "err");
      return;
    }
    const payload: MockRule = {
      id: form.id || uid(),
      projectId: pid,
      name: form.name.trim() || path,
      method: form.method || "GET",
      path,
      matchQuery: form.matchQuery.trim(),
      matchHeaders: cleanKV(form.matchHeaders),
      statusCode: clampInt(form.statusCode, 200, 100, 599),
      headers: cleanKV(form.headers),
      body: form.body,
      delayMs: clampInt(form.delayMs, 0, 0, 60000),
      enabled: form.enabled !== false,
      sortOrder: form.sortOrder ?? 0,
      createdAt: form.createdAt ?? 0,
      updatedAt: 0,
    };
    saving = true;
    try {
      const saved = await api.saveMockRule(payload);
      form.id = saved.id || payload.id;
      form.createdAt = saved.createdAt ?? payload.createdAt;
      form.sortOrder = saved.sortOrder ?? payload.sortOrder;
      form.statusCode = String(saved.statusCode || payload.statusCode);
      form.delayMs = String(saved.delayMs ?? payload.delayMs);
      form.path = saved.path ?? payload.path;
      form.method = saved.method || payload.method;
      form.name = saved.name ?? payload.name;
      app.toast("Mock 规则已保存", "ok");
      onSaved(saved);
    } catch (e) {
      app.toast("保存 Mock 规则失败：" + errorText(e), "err");
    } finally {
      saving = false;
    }
  }

  async function doDelete() {
    if (saving || deleting || isNew || !form.id) return;
    deleting = true;
    try {
      await api.deleteMockRule(form.id);
      app.toast("Mock 规则已删除", "ok");
      onDeleted(form.id);
    } catch (e) {
      app.toast("删除 Mock 规则失败：" + errorText(e), "err");
    } finally {
      deleting = false;
    }
  }

  function onDeleteClick() {
    if (saving || deleting || isNew || !form.id) return;
    if (!confirmDelete) {
      confirmDelete = true;
      if (confirmTimer !== null) window.clearTimeout(confirmTimer);
      confirmTimer = window.setTimeout(() => {
        confirmDelete = false;
        confirmTimer = null;
      }, 3500);
      return;
    }
    clearConfirm();
    void doDelete();
  }

  onDestroy(() => {
    if (confirmTimer !== null) window.clearTimeout(confirmTimer);
  });
</script>

<div class="mre">
  <div class="mre-head">
    <div class="mre-title">
      <span class={["tag", isNew ? "accent" : "ok"]}>{isNew ? "新建规则" : "编辑规则"}</span>
      <span class="mre-path mono" title={form.path}>{form.path || "未设置路径"}</span>
    </div>
    <div class="mre-actions">
      <button type="button" class="btn btn-primary" onclick={save} disabled={saving || deleting}>
        <Icon name="save" size={13} /> {saving ? "保存中…" : "保存规则"}
      </button>
      {#if !isNew}
        <button type="button" class="btn btn-danger" onclick={onDeleteClick} disabled={saving || deleting}>
          <Icon name={confirmDelete ? "warning" : "trash"} size={13} />
          {deleting ? "删除中…" : confirmDelete ? "确认删除？" : "删除规则"}
        </button>
      {/if}
    </div>
  </div>

  <div class="mre-group">
    <div class="grp-head">
      <span class="grp-ico"><Icon name="route" size={13} /></span>
      <h4>匹配条件</h4>
      <span class="grp-hint">按请求方法、路径、查询串与请求头匹配进入的请求</span>
    </div>

    <div class="grid2">
      <label class="field">
        <span class="field-lbl">名称</span>
        <input class="input" bind:value={form.name} placeholder="如：获取用户列表" spellcheck="false" autocomplete="off" />
      </label>
      <div class="field">
        <span class="field-lbl">匹配方法</span>
        <Select
          value={form.method}
          options={METHOD_OPTIONS}
          onchange={(v) => (form.method = v)}
          width="100%"
          searchable={false}
          ariaLabel="匹配请求方法"
        />
      </div>
    </div>

    <div class="grid2">
      <label class="field">
        <span class="field-lbl">匹配路径 <i class="req">*</i></span>
        <input
          class="input mono"
          bind:value={form.path}
          placeholder="/api/users 或 /api/users/*"
          spellcheck="false"
          autocomplete="off"
        />
      </label>
      <label class="field">
        <span class="field-lbl">期望查询串（可空）</span>
        <input
          class="input mono"
          bind:value={form.matchQuery}
          placeholder="如 a=1&b=2"
          spellcheck="false"
          autocomplete="off"
        />
      </label>
    </div>

    <div class="field">
      <span class="field-lbl">期望请求头（可空，需全部匹配）</span>
      <KVEditor rows={form.matchHeaders} allowBulk={false} keyPlaceholder="Header" valuePlaceholder="Value" />
    </div>
  </div>

  <div class="mre-group">
    <div class="grp-head">
      <span class="grp-ico"><Icon name="send" size={13} /></span>
      <h4>响应设置</h4>
      <span class="grp-hint">命中后按此状态码、响应头、响应体与延迟返回</span>
    </div>

    <div class="grid3">
      <label class="field">
        <span class="num-lbl"><span>响应状态码</span><span class="range num">100–599</span></span>
        <input
          class="input mono num-input"
          type="number"
          min="100"
          max="599"
          value={form.statusCode}
          oninput={(e) => (form.statusCode = e.currentTarget.value)}
        />
      </label>
      <label class="field">
        <span class="num-lbl"><span>延迟</span><span class="range num">0–60000</span></span>
        <span class="num-wrap">
          <input
            class="input mono num-input"
            type="number"
            min="0"
            max="60000"
            value={form.delayMs}
            oninput={(e) => (form.delayMs = e.currentTarget.value)}
          />
          <span class="unit">ms</span>
        </span>
      </label>
      <label class="switch sw-enable">
        <input type="checkbox" bind:checked={form.enabled} />
        <span class="track"></span>
        <span class="sw-txt">启用该规则</span>
      </label>
    </div>

    <div class="field">
      <span class="field-lbl">响应头（如 Content-Type: application/json）</span>
      <KVEditor rows={form.headers} allowBulk={false} keyPlaceholder="Header" valuePlaceholder="Value" />
    </div>

    <label class="field">
      <span class="field-lbl">响应体</span>
      <textarea
        class="input mono body-area"
        bind:value={form.body}
        placeholder={BODY_PLACEHOLDER}
        spellcheck="false"
        rows="6"
      ></textarea>
    </label>

    <p class="hint">
      响应体支持动态模板变量，如 {#each VARIABLES as v, i (v)}{i > 0 ? "、" : ""}<code>{v}</code>{/each}
      等，每次请求时按规则展开为随机值或当前时间。
    </p>
  </div>
</div>

<style>
  .mre {
    display: flex;
    flex-direction: column;
    gap: var(--sp-5);
    min-width: 0;
  }
  .mre-head {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: var(--sp-4);
    flex-wrap: wrap;
    padding-bottom: var(--sp-4);
    border-bottom: 1px solid var(--divider);
  }
  .mre-title {
    display: flex;
    align-items: center;
    gap: var(--sp-4);
    min-width: 0;
  }
  .mre-path {
    min-width: 0;
    font-size: var(--text-xs);
    color: var(--text-dim);
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
    max-width: 260px;
  }
  .mre-actions {
    display: flex;
    align-items: center;
    gap: var(--sp-3);
    flex-wrap: wrap;
  }
  .mre-group {
    display: flex;
    flex-direction: column;
    gap: var(--sp-5);
    padding: var(--sp-6);
    border-radius: var(--r-lg);
    border: 1px solid var(--border);
    background: var(--surface-1);
  }
  .grp-head {
    display: flex;
    align-items: center;
    gap: var(--sp-4);
    flex-wrap: wrap;
  }
  .grp-ico {
    display: inline-flex;
    align-items: center;
    justify-content: center;
    width: 24px;
    height: 24px;
    flex-shrink: 0;
    border-radius: var(--r-sm);
    background: var(--accent-soft);
    border: 1px solid var(--accent-border);
    color: var(--accent-ink);
  }
  .grp-head h4 {
    margin: 0;
    font-size: var(--text-base);
    font-weight: var(--weight-semibold);
    color: var(--text-strong);
    line-height: var(--lh-tight);
  }
  .grp-hint {
    font-size: var(--text-xs);
    color: var(--text-faint);
    line-height: var(--lh-base);
  }
  .grid2 {
    display: grid;
    grid-template-columns: minmax(0, 1fr) minmax(0, 1fr);
    gap: var(--sp-5);
  }
  .grid3 {
    display: grid;
    grid-template-columns: 150px 180px minmax(0, 1fr);
    gap: var(--sp-5);
    align-items: end;
  }
  .field {
    display: flex;
    flex-direction: column;
    gap: var(--sp-2);
    min-width: 0;
  }
  .field-lbl {
    font-size: var(--text-xs);
    font-weight: var(--weight-medium);
    color: var(--text-dim);
  }
  .req {
    color: var(--danger);
    font-style: normal;
  }
  .num-lbl {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: var(--sp-3);
    font-size: var(--text-xs);
    font-weight: var(--weight-medium);
    color: var(--text-dim);
  }
  .range {
    font-size: var(--text-2xs);
    color: var(--text-faint);
    padding: 0 var(--sp-2);
    height: 16px;
    display: inline-flex;
    align-items: center;
    border-radius: var(--r-xs);
    background: var(--surface-2);
    border: 1px solid var(--border);
  }
  .num-wrap {
    position: relative;
    display: block;
  }
  .num-input {
    width: 100%;
    font-family: var(--mono);
  }
  .num-wrap .num-input {
    padding-right: 36px;
  }
  .num-wrap input[type="number"]::-webkit-inner-spin-button,
  .num-wrap input[type="number"]::-webkit-outer-spin-button {
    -webkit-appearance: none;
    appearance: none;
    margin: 0;
  }
  .unit {
    position: absolute;
    right: var(--sp-4);
    top: 50%;
    transform: translateY(-50%);
    font-size: var(--text-2xs);
    color: var(--text-faint);
    pointer-events: none;
  }
  .sw-enable {
    height: 32px;
    color: var(--text);
    font-size: var(--text-base);
  }
  .sw-enable .track {
    margin-top: 0;
  }
  .sw-txt {
    color: var(--text);
    font-size: var(--text-base);
    white-space: nowrap;
  }
  .body-area {
    min-height: 132px;
    font-size: var(--text-sm);
    line-height: var(--lh-base);
  }
  .hint {
    margin: 0;
    font-size: var(--text-xs);
    line-height: var(--lh-loose);
    color: var(--text-faint);
  }
  .hint code {
    font-family: var(--mono);
    font-size: var(--text-2xs);
    padding: 1px var(--sp-3);
    border-radius: var(--r-xs);
    background: var(--accent-soft);
    border: 1px solid var(--accent-border);
    color: var(--accent-ink);
  }
</style>
