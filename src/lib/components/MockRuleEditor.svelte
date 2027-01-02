<script lang="ts">
  import { onDestroy, untrack } from "svelte";
  import { app } from "../store.svelte";
  import { api, errorText } from "../api";
  import type { GenRule, KV, MockRule } from "../types";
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
    genMode: string;
    genRules: GenRule[];
    script: string;
  }

  const GEN_MODE_OPTIONS: Array<{ value: string; label: string; hint: string }> = [
    { value: "static", label: "静态模板", hint: "固定响应 + {{$uuid}} 等模板变量" },
    { value: "smart", label: "字段规则生成", hint: "JSON 字段按固定/枚举/序列/随机/Faker 规则变化" },
    { value: "script", label: "脚本生成", hint: "用 JS 自由生成响应（可用 request / faker / seq）" },
  ];

  const RULE_MODE_OPTIONS: SelectOption[] = [
    { value: "fixed", label: "固定值", hint: "每次请求保持不变" },
    { value: "enum", label: "枚举随机", hint: "从候选值中随机取一个" },
    { value: "sequence", label: "自增序列", hint: "流水号 / 编号递增" },
    { value: "randomInt", label: "随机整数" },
    { value: "randomFloat", label: "随机小数" },
    { value: "faker", label: "模拟数据（Faker）" },
    { value: "now", label: "当前时间" },
    { value: "uuid", label: "UUID" },
    { value: "template", label: "模板字符串" },
  ];

  const FAKER_KIND_OPTIONS: SelectOption[] = [
    { value: "name", label: "中文姓名" },
    { value: "phone", label: "手机号" },
    { value: "email", label: "邮箱" },
    { value: "idcard", label: "身份证号" },
    { value: "company", label: "公司名" },
    { value: "city", label: "城市" },
    { value: "address", label: "地址" },
    { value: "word", label: "单词" },
    { value: "sentence", label: "短句" },
    { value: "bool", label: "布尔值" },
    { value: "int", label: "整数" },
    { value: "color", label: "颜色" },
    { value: "ip", label: "IP 地址" },
    { value: "domain", label: "域名" },
    { value: "url", label: "URL" },
    { value: "date", label: "日期" },
    { value: "datetime", label: "日期时间" },
    { value: "time", label: "时间" },
    { value: "timestamp", label: "时间戳(ms)" },
    { value: "uuid", label: "UUID" },
  ];

  const NOW_FORMAT_OPTIONS: SelectOption[] = [
    { value: "ms", label: "毫秒时间戳" },
    { value: "s", label: "秒时间戳" },
    { value: "iso", label: "ISO 8601 字符串" },
  ];

  function emptyGenRule(): GenRule {
    return {
      path: "",
      mode: "fixed",
      value: "",
      values: [],
      start: 1,
      step: 1,
      prefix: "",
      format: "",
      min: 0,
      max: 100,
      digits: 2,
      enabled: true,
    };
  }

  function cloneGenRules(list: GenRule[] | undefined): GenRule[] {
    return (list ?? []).map((r) => ({ ...emptyGenRule(), ...r, values: [...(r.values ?? [])] }));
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
      genMode: r.genMode || "static",
      genRules: cloneGenRules(r.genRules),
      script: r.script ?? "",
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

  let previews = $state<string[]>([]);
  let previewError = $state<string | null>(null);
  let previewBusy = $state(false);

  function buildPayload(): MockRule | null {
    const path = form.path.trim();
    if (!path) return null;
    const pid = app.activeProjectId ?? rule.projectId ?? "";
    if (!pid) return null;
    return {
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
      genMode: form.genMode,
      genRules: form.genRules.map((r) => ({
        ...r,
        path: r.path.trim(),
        values: (r.values ?? []).map((v) => v.trim()).filter((v) => v !== ""),
      })),
      script: form.script,
    };
  }

  async function save() {
    if (saving || deleting) return;
    const payload = buildPayload();
    if (!payload) {
      app.toast(form.path.trim() ? "当前未选择项目，无法保存规则" : "请填写匹配路径，如 /api/users", "err");
      return;
    }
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
      form.genMode = saved.genMode || payload.genMode || "static";
      form.genRules = cloneGenRules(saved.genRules ?? payload.genRules);
      form.script = saved.script ?? payload.script ?? "";
      app.toast("Mock 规则已保存", "ok");
      onSaved(saved);
    } catch (e) {
      app.toast("保存 Mock 规则失败：" + errorText(e), "err");
    } finally {
      saving = false;
    }
  }

  async function runPreview() {
    if (previewBusy) return;
    previewError = null;
    const payload = buildPayload();
    if (!payload) {
      previewError = "请先填写匹配路径并选择项目";
      return;
    }
    if (payload.genMode === "smart" && !payload.body.trim()) {
      previewError = "请先填写 JSON 响应体骨架";
      return;
    }
    if (payload.genMode === "script" && !(payload.script ?? "").trim()) {
      previewError = "请先填写生成脚本";
      return;
    }
    previewBusy = true;
    try {
      previews = await api.previewMockRule(payload, 3);
    } catch (e) {
      previews = [];
      previewError = errorText(e);
    } finally {
      previewBusy = false;
    }
  }

  function addGenRule() {
    form.genRules = [...form.genRules, emptyGenRule()];
  }

  function removeGenRule(index: number) {
    form.genRules = form.genRules.filter((_, i) => i !== index);
  }

  function enumText(rule: GenRule): string {
    return (rule.values ?? []).join(", ");
  }

  function syncEnumValues(rule: GenRule, raw: string) {
    rule.values = raw.split(/[,，\n]/).map((s) => s.trim()).filter(Boolean);
  }

  // 从当前 JSON 响应体骨架一键生成字段规则：叶子字段默认固定值，数字默认随机整数（上限 = 当前值 + 100）
  function rulesFromBody() {
    const cleaned = form.body.replace(/\{\{\s*[^{}]+\s*\}\}/g, "0");
    let root: unknown;
    try {
      root = JSON.parse(cleaned);
    } catch {
      app.toast("当前响应体不是合法 JSON，无法自动生成字段规则", "err");
      return;
    }
    const existing = new Set(form.genRules.map((r) => r.path.trim()));
    const before = form.genRules.length;
    const next: GenRule[] = [...form.genRules];
    const addLeaf = (path: string, value: unknown) => {
      if (!path || existing.has(path) || next.length >= 300) return;
      existing.add(path);
      const g = emptyGenRule();
      g.path = path;
      if (typeof value === "number") {
        g.mode = "randomInt";
        g.min = Math.max(0, Math.floor(value));
        g.max = Math.floor(value) + 100;
      } else {
        g.mode = "fixed";
        g.value = typeof value === "string" ? value : JSON.stringify(value);
      }
      next.push(g);
    };
    const walk = (node: unknown, path: string, depth: number) => {
      if (depth > 8) return;
      if (Array.isArray(node)) {
        if (node.length === 0) addLeaf(`${path}[*]`, "");
        else walk(node[0], `${path}[*]`, depth + 1);
        return;
      }
      if (node && typeof node === "object") {
        for (const [k, v] of Object.entries(node as Record<string, unknown>)) {
          const p = path ? `${path}.${k}` : k;
          if (v && typeof v === "object") walk(v, p, depth + 1);
          else addLeaf(p, v);
        }
        return;
      }
      addLeaf(path, node);
    };
    walk(root, "", 0);
    form.genRules = next;
    const added = next.length - before;
    app.toast(added > 0 ? `已从响应体生成 ${added} 条字段规则` : "字段规则已覆盖响应体全部字段", "ok");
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

    <div class="gen-mode-row">
      <span class="field-lbl">响应生成方式</span>
      <div class="gen-modes" role="tablist" aria-label="响应生成方式">
        {#each GEN_MODE_OPTIONS as m (m.value)}
          <button
            type="button"
            role="tab"
            aria-selected={form.genMode === m.value}
            class={["gen-mode-btn", { active: form.genMode === m.value }]}
            onclick={() => {
              form.genMode = m.value;
              previews = [];
              previewError = null;
            }}
            title={m.hint}
          >
            {m.label}
          </button>
        {/each}
      </div>
      <span class="gen-mode-hint">{GEN_MODE_OPTIONS.find((m) => m.value === form.genMode)?.hint ?? ""}</span>
    </div>

    {#if form.genMode === "script"}
      <label class="field">
        <span class="field-lbl">生成脚本（JS，在应用内置引擎中执行）</span>
        <textarea
          class="input mono body-area script-area"
          bind:value={form.script}
          placeholder={`// request: { method, path, query, headers, body }\n// faker('name'|'phone'|'email'|'company'|...) 返回对应类型值\n// seq('order', 1001, 1) 返回递增流水号（跨请求持续累加）\nreturn {\n  code: 0,\n  data: {\n    orderNo: 'ORD' + seq('order', 1001, 1),\n    status: 'PAID',\n    channel: 'APP',\n    user: faker('name'),\n    createdAt: Date.now()\n  }\n};`}
          spellcheck="false"
          rows="10"
        ></textarea>
      </label>
      <p class="hint">
        脚本可 <code>return</code> 对象或字符串；<code>request.query</code> 可读取查询参数，<code>faker()</code> / <code>seq()</code> 提供本地模拟数据与跨请求累加的流水号。
      </p>
    {:else}
      <label class="field">
        <span class="field-lbl">{form.genMode === "smart" ? "响应体骨架（JSON，字段规则将按路径改写其中的值）" : "响应体"}</span>
        <textarea
          class="input mono body-area"
          bind:value={form.body}
          placeholder={BODY_PLACEHOLDER}
          spellcheck="false"
          rows="6"
        ></textarea>
      </label>
      {#if form.genMode === "static"}
        <p class="hint">
          响应体支持动态模板变量，如 {#each VARIABLES as v, i (v)}{i > 0 ? "、" : ""}<code>{v}</code>{/each}
          等，每次请求时按规则展开为随机值或当前时间；需要「部分字段固定、部分变化」时切换到「字段规则生成」或「脚本生成」。
        </p>
      {:else}
        <div class="gen-rules">
          <div class="gen-rules-head">
            <span class="field-lbl">字段规则（{form.genRules.length}）</span>
            <span style="flex: 1"></span>
            <button type="button" class="btn btn-ghost btn-sm" onclick={rulesFromBody}>
              <Icon name="zap" size={12} /> 从 Body 生成规则
            </button>
            <button type="button" class="btn btn-subtle btn-sm" onclick={addGenRule}>
              <Icon name="plus" size={12} /> 新增规则
            </button>
          </div>
          <p class="hint">
            路径示例：<code>data.orderId</code>（单个字段）、<code>data.items[*].sku</code>（数组每个元素）、<code>$.status</code>。固定值 / 枚举保持稳定，序列 / 随机 / Faker 每次请求变化。
          </p>
          {#if form.genRules.length === 0}
            <p class="hint">还没有字段规则：先填写上面的 JSON 骨架，再点「从 Body 生成规则」一键列出全部字段。</p>
          {:else}
            {#each form.genRules as g, i (i)}
              <div class="gen-rule-row">
                <input class="input mono gr-path" bind:value={g.path} placeholder="data.orderId 或 data.items[*].sku" spellcheck="false" aria-label="JSON 路径" />
                <div class="gr-mode">
                  <Select value={g.mode} options={RULE_MODE_OPTIONS} onchange={(v) => (g.mode = v)} size="sm" searchable={false} width="100%" ariaLabel="生成模式" />
                </div>
                <div class="gr-config">
                  {#if g.mode === "fixed"}
                    <input class="input mono gr-input" bind:value={g.value} placeholder="固定值（APP / 0 / true）" spellcheck="false" aria-label="固定值" />
                  {:else if g.mode === "enum"}
                    <input
                      class="input mono gr-input"
                      value={enumText(g)}
                      oninput={(e) => syncEnumValues(g, e.currentTarget.value)}
                      placeholder="候选值，逗号分隔：WAIT_PAY, PAID, CLOSED"
                      spellcheck="false"
                      aria-label="枚举候选值"
                    />
                  {:else if g.mode === "sequence"}
                    <span class="gr-inline">
                      <input class="input mono gr-num" type="number" bind:value={g.start} title="起始值" aria-label="序列起始值" />
                      <span class="gr-sep">+</span>
                      <input class="input mono gr-num" type="number" bind:value={g.step} title="步长" aria-label="序列步长" />
                      <input class="input mono gr-num-wide" bind:value={g.prefix} placeholder="前缀 ORD" title="前缀" aria-label="序列前缀" />
                      <input class="input mono gr-num-wide" bind:value={g.format} placeholder={"格式 ORD{n}（可空）"} title={"格式：{n} 替换为序号"} aria-label="序列格式" />
                    </span>
                  {:else if g.mode === "randomInt"}
                    <span class="gr-inline">
                      <input class="input mono gr-num" type="number" bind:value={g.min} title="最小值" aria-label="最小值" />
                      <span class="gr-sep">~</span>
                      <input class="input mono gr-num" type="number" bind:value={g.max} title="最大值" aria-label="最大值" />
                    </span>
                  {:else if g.mode === "randomFloat"}
                    <span class="gr-inline">
                      <input class="input mono gr-num" type="number" bind:value={g.min} title="最小值" aria-label="最小值" />
                      <span class="gr-sep">~</span>
                      <input class="input mono gr-num" type="number" bind:value={g.max} title="最大值" aria-label="最大值" />
                      <input class="input mono gr-num" type="number" min="0" max="6" bind:value={g.digits} title="小数位数" aria-label="小数位数" />
                    </span>
                  {:else if g.mode === "faker"}
                    <Select value={g.value || "name"} options={FAKER_KIND_OPTIONS} onchange={(v) => (g.value = v)} size="sm" searchable={false} width="100%" ariaLabel="Faker 类型" />
                  {:else if g.mode === "now"}
                    <Select value={g.format || "ms"} options={NOW_FORMAT_OPTIONS} onchange={(v) => (g.format = v)} size="sm" searchable={false} width="100%" ariaLabel="时间格式" />
                  {:else if g.mode === "template"}
                    <input class="input mono gr-input" bind:value={g.value} placeholder={"模板：{{$uuid}} / {{request.query.id}}"} spellcheck="false" aria-label="模板字符串" />
                  {:else}
                    <span class="gr-none">无需配置 · 每次生成随机 UUID</span>
                  {/if}
                </div>
                <label class="gr-enable" title="启用该字段规则">
                  <input type="checkbox" bind:checked={g.enabled} aria-label="启用字段规则" />
                </label>
                <button type="button" class="icon-btn sm danger" onclick={() => removeGenRule(i)} title="删除该字段规则" aria-label="删除字段规则">
                  <Icon name="close" size={12} />
                </button>
              </div>
            {/each}
          {/if}
        </div>
      {/if}
    {/if}

    <div class="gen-preview">
      <div class="gen-preview-head">
        <button type="button" class="btn btn-subtle btn-sm" onclick={runPreview} disabled={previewBusy}>
          <Icon name="play" size={12} /> {previewBusy ? "生成中…" : "预览 3 次生成结果"}
        </button>
        <span class="hint">按真实生成逻辑连续取 3 份样本；不会消耗真实流水号。</span>
      </div>
      {#if previewError}
        <div class="gen-error"><Icon name="warning" size={13} /> <span>{previewError}</span></div>
      {/if}
      {#if previews.length > 0}
        <div class="gen-preview-list">
          {#each previews as p, i (i)}
            <div class="gen-preview-item">
              <span class="gen-preview-no">#{i + 1}</span>
              <pre class="gen-preview-body">{p}</pre>
            </div>
          {/each}
        </div>
      {/if}
    </div>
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

  /* ---------- P2-1 数据生成 ---------- */
  .gen-mode-row {
    display: flex;
    align-items: center;
    flex-wrap: wrap;
    gap: var(--sp-4);
  }
  .gen-modes {
    display: inline-flex;
    padding: 2px;
    border-radius: var(--r-md);
    border: 1px solid var(--border);
    background: var(--surface-2);
    gap: 2px;
  }
  .gen-mode-btn {
    height: 26px;
    padding: 0 10px;
    border: 1px solid transparent;
    border-radius: var(--r-sm);
    background: transparent;
    color: var(--text-dim);
    font-size: var(--text-xs);
    font-weight: var(--weight-medium);
    cursor: pointer;
    white-space: nowrap;
    transition: background var(--dur-1) var(--ease), color var(--dur-1) var(--ease);
  }
  .gen-mode-btn:hover {
    color: var(--text);
    background: var(--hover);
  }
  .gen-mode-btn.active {
    background: var(--accent-soft);
    border-color: var(--accent-border);
    color: var(--accent-ink);
  }
  .gen-mode-hint {
    font-size: var(--text-xs);
    color: var(--text-faint);
  }
  .gen-rules {
    display: flex;
    flex-direction: column;
    gap: 6px;
    padding: 10px;
    border: 1px solid var(--border);
    border-radius: var(--r-lg);
    background: var(--panel-inset);
  }
  .gen-rules-head {
    display: flex;
    align-items: center;
    gap: var(--sp-3);
    flex-wrap: wrap;
  }
  .gen-rule-row {
    display: grid;
    grid-template-columns: minmax(140px, 1.1fr) 128px minmax(160px, 1.4fr) 24px 24px;
    gap: 6px;
    align-items: center;
  }
  .gr-path,
  .gr-input {
    height: 28px;
    padding: 0 8px;
    font-size: var(--text-xs);
  }
  .gr-config {
    min-width: 0;
  }
  .gr-inline {
    display: flex;
    align-items: center;
    gap: 4px;
    min-width: 0;
  }
  .gr-num {
    width: 62px;
    height: 28px;
    padding: 0 6px;
    font-size: var(--text-xs);
  }
  .gr-num-wide {
    flex: 1;
    min-width: 60px;
    height: 28px;
    padding: 0 6px;
    font-size: var(--text-xs);
  }
  .gr-sep {
    color: var(--text-faint);
    font-size: var(--text-xs);
  }
  .gr-none {
    font-size: var(--text-2xs);
    color: var(--text-faint);
  }
  .gr-enable {
    display: flex;
    align-items: center;
    justify-content: center;
  }
  .script-area {
    min-height: 190px;
  }
  .gen-preview {
    display: flex;
    flex-direction: column;
    gap: 6px;
    padding-top: 4px;
  }
  .gen-preview-head {
    display: flex;
    align-items: center;
    gap: var(--sp-4);
    flex-wrap: wrap;
  }
  .gen-error {
    display: flex;
    align-items: flex-start;
    gap: 6px;
    padding: 6px 8px;
    border-radius: var(--r-md);
    border: 1px solid rgba(251, 113, 133, 0.28);
    background: rgba(251, 113, 133, 0.09);
    color: var(--danger);
    font-size: var(--text-xs);
  }
  .gen-preview-list {
    display: flex;
    flex-direction: column;
    gap: 6px;
  }
  .gen-preview-item {
    display: flex;
    gap: 8px;
    align-items: flex-start;
    padding: 8px;
    border: 1px solid var(--border);
    border-radius: var(--r-md);
    background: var(--surface-2);
  }
  .gen-preview-no {
    flex-shrink: 0;
    font-family: var(--mono);
    font-size: var(--text-2xs);
    color: var(--text-faint);
    padding-top: 2px;
  }
  .gen-preview-body {
    margin: 0;
    min-width: 0;
    white-space: pre-wrap;
    word-break: break-all;
    font-family: var(--mono);
    font-size: var(--text-2xs);
    line-height: 1.55;
    color: var(--text);
  }
  @media (max-width: 900px) {
    .gen-rule-row {
      grid-template-columns: minmax(0, 1fr) 120px minmax(0, 1fr) 24px 24px;
    }
  }
</style>
