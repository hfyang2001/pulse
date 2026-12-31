<script lang="ts">
  import type { Assertion, ResponseExample } from "../types";
  import Icon from "./Icon.svelte";
  import SetTagsInput from "./SetTagsInput.svelte";
  import Select, { type SelectOption } from "./Select.svelte";
  import { uid } from "../format";

  interface Props {
    assertions: Assertion[];
    examples?: ResponseExample[];
    showQuickAdd?: boolean;
  }
  let { assertions, examples = [], showQuickAdd = true }: Props = $props();

  interface KindDef {
    value: string;
    label: string;
    targetHint: string;
    expectedHint: string;
    ops: string[];
    defOp: string;
    defExpected: string;
    noTarget?: boolean;
    noExpected?: boolean;
  }

  const OP_LABELS: Record<string, string> = {
    eq: "等于",
    ne: "不等于",
    contains: "包含",
    notContains: "不包含",
    exists: "存在",
    notExists: "不存在",
    lt: "小于",
    gt: "大于",
    gte: "大于等于",
    lte: "小于等于",
    match: "正则匹配",
    notMatch: "正则不匹配",
    in: "属于集合",
    notIn: "不属于集合",
    isEmpty: "为空",
    isNotEmpty: "不为空",
  };

  const VALUE_OPS = ["eq", "ne", "contains", "notContains", "exists", "notExists", "match", "notMatch", "in", "notIn", "isEmpty", "isNotEmpty", "lt", "gt", "gte", "lte"];

  const KINDS: KindDef[] = [
    {
      value: "status",
      label: "状态码",
      targetHint: "无需填写",
      expectedHint: "如 200 或多值集合",
      ops: ["eq", "ne", "lt", "gt", "gte", "lte", "in", "notIn"],
      defOp: "eq",
      defExpected: "200",
      noTarget: true,
    },
    {
      value: "statusRange",
      label: "状态码范围",
      targetHint: "无需填写",
      expectedHint: "如 200-299",
      ops: ["eq", "ne"],
      defOp: "eq",
      defExpected: "200-299",
      noTarget: true,
    },
    {
      value: "jsonPath",
      label: "JSON 路径",
      targetHint: "如 $.data.id（支持 [-1]）",
      expectedHint: "期望值",
      ops: VALUE_OPS,
      defOp: "eq",
      defExpected: "",
    },
    {
      value: "schema",
      label: "契约校验",
      targetHint: "选择参考响应",
      expectedHint: "按参考响应 Schema 自动校验",
      ops: ["eq"],
      defOp: "eq",
      defExpected: "",
      noExpected: true,
    },
    {
      value: "header",
      label: "响应头",
      targetHint: "响应头名，如 Content-Type",
      expectedHint: "期望值，如 application/json",
      ops: ["eq", "ne", "contains", "notContains", "exists", "notExists", "match", "in", "notIn", "isEmpty", "isNotEmpty"],
      defOp: "eq",
      defExpected: "",
    },
    {
      value: "cookie",
      label: "响应 Cookie",
      targetHint: "Cookie 名，如 session_id",
      expectedHint: "期望值",
      ops: ["eq", "ne", "contains", "notContains", "exists", "notExists", "match", "isEmpty", "isNotEmpty"],
      defOp: "exists",
      defExpected: "",
    },
    {
      value: "duration",
      label: "耗时 ms",
      targetHint: "无需填写",
      expectedHint: "毫秒数，如 1000",
      ops: ["lt", "lte", "gt", "gte", "eq", "ne"],
      defOp: "lt",
      defExpected: "1000",
      noTarget: true,
    },
    {
      value: "text",
      label: "响应文本",
      targetHint: "无需填写",
      expectedHint: "响应体中包含的文本",
      ops: ["contains", "notContains", "eq", "ne", "match", "notMatch", "exists", "isEmpty", "isNotEmpty"],
      defOp: "contains",
      defExpected: "",
      noTarget: true,
    },
    {
      value: "regex",
      label: "正则匹配",
      targetHint: "正则表达式，如 token=(\\w+)",
      expectedHint: "期望匹配内容（可空）",
      ops: ["match", "notMatch", "eq", "contains"],
      defOp: "match",
      defExpected: "",
    },
  ];

  function kindDef(kind: string): KindDef {
    return KINDS.find((k) => k.value === kind) ?? KINDS[0];
  }

  const KIND_OPTIONS: SelectOption[] = KINDS.map((k) => ({ value: k.value, label: k.label }));
  const opCache = new Map<string, SelectOption[]>();

  function opOptions(kind: string): SelectOption[] {
    const ops = kindDef(kind).ops;
    const key = ops.join(",");
    let opt = opCache.get(key);
    if (!opt) {
      opt = ops.map((op) => ({ value: op, label: OP_LABELS[op] ?? op }));
      opCache.set(key, opt);
    }
    return opt;
  }

  const exampleOptions = $derived<SelectOption[]>([
    { value: "", label: "自动匹配状态码", hint: "推荐" },
    ...examples.map((ex) => ({
      value: ex.id,
      label: `${ex.name || "参考响应"}（${ex.statusCode}）`,
      hint: ex.schemaJson ? "含 Schema" : "按报文推断",
    })),
  ]);

  function changeKind(a: Assertion, kind: string) {
    const oldDef = kindDef(a.kind);
    const def = kindDef(kind);
    a.kind = kind;
    if (!def.ops.includes(a.operator)) a.operator = def.defOp;
    if (!a.expected.trim() || a.expected === oldDef.defExpected) a.expected = def.defExpected;
    if (def.noTarget) a.target = "";
  }

  function changeOp(a: Assertion, op: string) {
    const wasMulti = a.operator === "in" || a.operator === "notIn";
    const isMulti = op === "in" || op === "notIn";
    a.operator = op;
    if (isMulti && !wasMulti && a.expected.trim()) {
      // 单值切到集合时包装成多值数组，避免单值被当逗号字符串
      a.expected = JSON.stringify([a.expected.trim()]);
    }
    if ((op === "isEmpty" || op === "isNotEmpty" || op === "exists" || op === "notExists") && !a.expected) {
      a.expected = "";
    }
  }

  function isNoValueOp(a: Assertion): boolean {
    return a.operator === "exists" || a.operator === "notExists" || a.operator === "isEmpty" || a.operator === "isNotEmpty";
  }

  function parseSetTags(raw: string): string[] {
    const t = (raw ?? "").trim();
    if (!t) return [];
    if (t.startsWith("[")) {
      try {
        const arr = JSON.parse(t);
        if (Array.isArray(arr)) return arr.map((x) => String(x)).filter((s) => s.length > 0);
      } catch {
        /* fallback */
      }
    }
    return t.split(/[,，、\n]/).map((s) => s.trim()).filter(Boolean);
  }

  function formatSetTags(tags: string[]): string {
    return JSON.stringify(tags);
  }

  function isSetOp(a: Assertion): boolean {
    return a.operator === "in" || a.operator === "notIn";
  }

  function addAssertion(preset?: Partial<Assertion>) {
    assertions.push({
      id: uid(),
      kind: preset?.kind ?? "status",
      target: preset?.target ?? "",
      operator: preset?.operator ?? "eq",
      expected: preset?.expected ?? "200",
      enabled: true,
    });
  }

  function removeAt(i: number) {
    assertions.splice(i, 1);
  }
</script>

<div class="al">
  {#if showQuickAdd}
    <div class="al-quick">
      <span class="al-quick-lbl">快捷添加</span>
      <button type="button" class="al-qa-btn" onclick={() => addAssertion({ kind: "status", operator: "eq", expected: "200" })}>状态码 200</button>
      <button type="button" class="al-qa-btn" onclick={() => addAssertion({ kind: "jsonPath", target: "$.code", operator: "in", expected: JSON.stringify(["0000", "0", "200", "SUCCESS"]) })}>业务成功码 ∈ 集合</button>
      <button type="button" class="al-qa-btn" onclick={() => addAssertion({ kind: "duration", operator: "lt", expected: "1000" })}>耗时 &lt; 1000ms</button>
      <button type="button" class="al-qa-btn" onclick={() => addAssertion({ kind: "schema", target: "", operator: "eq", expected: "" })} title="按接口的参考响应 Schema 校验返回体结构与状态码">契约校验</button>
      <button type="button" class="al-qa-btn" onclick={() => addAssertion({ kind: "cookie", target: "session", operator: "exists", expected: "" })}>Cookie 存在</button>
    </div>
  {/if}

  {#if assertions.length === 0}
    <div class="al-empty">
      <span class="al-empty-icon"><Icon name="shield" size={18} /></span>
      <div class="al-empty-text">
        <p class="al-empty-title">暂无断言规则</p>
        <p class="hint">支持 JSON 路径、集合、空值、响应头、Cookie、耗时与契约 Schema 校验；点上方「快捷添加」一键插入</p>
      </div>
      <button class="btn btn-subtle btn-sm" onclick={() => addAssertion()}><Icon name="plus" size={13} /> 添加断言</button>
    </div>
  {:else}
    <div class="al-table">
      <div class="al-head">
        <span class="col-en">启用</span>
        <span title="断言类型">类型</span>
        <span title="比较方式">比较方式</span>
        <span title="断言目标">目标 / 路径</span>
        <span title="期望值">期望值（集合支持回车多值）</span>
        <span class="col-op">操作</span>
      </div>
      {#each assertions as a, i (a.id + ":" + i)}
        <div class={["al-row", { off: !a.enabled }]}>
          <span class="al-en">
            <input type="checkbox" bind:checked={a.enabled} title="启用该断言" aria-label="启用该断言" />
          </span>
          <div class="al-cell-wrap">
            <Select
              value={a.kind}
              options={KIND_OPTIONS}
              onchange={(v) => changeKind(a, v)}
              size="sm"
              searchable={false}
              width="100%"
              minWidth={124}
              ariaLabel="断言类型"
            />
          </div>
          <div class="al-cell-wrap">
            {#if a.kind === "schema"}
              <span class="al-fixed-op" title="契约校验同时核对 HTTP 状态码与响应 JSON Schema">结构+状态码</span>
            {:else}
              <Select
                value={a.operator}
                options={opOptions(a.kind)}
                onchange={(v) => changeOp(a, v)}
                size="sm"
                searchable={false}
                width="100%"
                minWidth={130}
                ariaLabel="比较方式"
              />
            {/if}
          </div>
          {#if kindDef(a.kind).noTarget}
            <input class="input input-sm al-input mono" placeholder="无需填写" disabled title="该断言类型无需填写目标" />
          {:else if a.kind === "schema"}
            <div class="al-cell-wrap">
              <Select
                value={a.target}
                options={exampleOptions}
                onchange={(v) => (a.target = v)}
                size="sm"
                searchable="auto"
                width="100%"
                minWidth={200}
                ariaLabel="选择契约参考响应"
              />
            </div>
          {:else}
            <input
              class="input input-sm al-input mono"
              placeholder={kindDef(a.kind).targetHint}
              bind:value={a.target}
              spellcheck="false"
              autocomplete="off"
              aria-label="断言目标"
            />
          {/if}

          {#if a.kind === "schema"}
            <span class="al-schema-hint">比对返回 JSON 是否符合所选参考响应字段类型</span>
          {:else if isSetOp(a)}
            <SetTagsInput value={a.expected} onChange={(v) => (a.expected = v)} />
          {:else if isNoValueOp(a)}
            <input class="input input-sm al-input mono" placeholder="无需填写期望值" value="" disabled />
          {:else}
            <input
              class="input input-sm al-input mono"
              placeholder={kindDef(a.kind).expectedHint}
              bind:value={a.expected}
              spellcheck="false"
              autocomplete="off"
              aria-label="期望值"
            />
          {/if}

          <span class="op-cell">
            <button type="button" class="icon-btn sm danger al-rm" onclick={() => removeAt(i)} title="删除断言" aria-label="删除断言">
              <Icon name="close" size={13} />
            </button>
          </span>
        </div>
      {/each}
      <button type="button" class="al-add" onclick={() => addAssertion()}><Icon name="plus" size={13} /> 添加断言</button>
    </div>
  {/if}
</div>

<style>
  .al {
    display: flex;
    flex-direction: column;
    gap: var(--sp-3);
    min-width: 0;
  }
  .al-quick {
    display: flex;
    align-items: center;
    flex-wrap: wrap;
    gap: 6px;
  }
  .al-quick-lbl {
    font-size: var(--text-xs);
    color: var(--text-faint);
    margin-right: 2px;
  }
  .al-qa-btn {
    height: 24px;
    padding: 0 9px;
    border: 1px solid var(--border);
    border-radius: var(--r-sm, 6px);
    background: var(--surface-1);
    color: var(--text-dim);
    font-size: var(--text-xs);
    cursor: pointer;
    transition: background var(--dur-1) var(--ease), color var(--dur-1) var(--ease), border-color var(--dur-1) var(--ease);
  }
  .al-qa-btn:hover {
    color: var(--accent-ink);
    border-color: rgba(var(--accent-rgb), 0.45);
    background: rgba(var(--accent-rgb), 0.08);
  }
  .al-table {
    border: 1px solid var(--border);
    border-radius: var(--r-md);
    background: var(--panel-inset);
    overflow: hidden;
  }
  .al-head,
  .al-row {
    display: grid;
    grid-template-columns: 28px 112px 112px minmax(110px, 1fr) minmax(130px, 1.25fr) 28px;
    align-items: center;
    column-gap: 8px;
    padding: 0 8px;
  }
  .al-head {
    height: 28px;
    background: var(--surface-1);
    border-bottom: 1px solid var(--divider);
    font-size: var(--text-2xs);
    font-weight: var(--weight-semibold);
    letter-spacing: 0.03em;
    color: var(--text-faint);
    white-space: nowrap;
  }
  .col-en,
  .col-op {
    text-align: center;
  }
  .al-row {
    min-height: 34px;
    padding-top: 3px;
    padding-bottom: 3px;
    border-bottom: 1px solid var(--divider);
  }
  .al-row:hover {
    background: var(--hover);
  }
  .al-row.off .al-cell-wrap,
  .al-row.off .al-input {
    opacity: 0.45;
  }
  .al-en,
  .op-cell {
    display: flex;
    align-items: center;
    justify-content: center;
    min-width: 0;
  }
  .al-cell-wrap {
    min-width: 0;
  }
  .al-input {
    height: 28px;
    min-width: 0;
    width: 100%;
    padding: 0 8px;
    border-color: transparent;
    background: transparent;
    box-shadow: none;
    font-family: var(--mono);
    font-size: var(--text-sm);
    color: var(--text);
    border-radius: var(--r-sm, 6px);
  }
  .al-input:hover:not(:disabled) {
    border-color: var(--border);
    background: var(--surface-1);
  }
  .al-input:focus {
    opacity: 1;
    border-color: rgba(var(--accent-rgb), 0.65);
    background: var(--surface-2);
  }
  .al-input::placeholder {
    color: var(--text-faint);
  }
  .al-fixed-op {
    display: inline-flex;
    align-items: center;
    height: 26px;
    padding: 0 8px;
    font-size: var(--text-xs);
    color: var(--accent-ink);
    background: rgba(var(--accent-rgb), 0.08);
    border-radius: var(--r-sm, 6px);
    white-space: nowrap;
  }
  .al-schema-hint {
    font-size: var(--text-xs);
    color: var(--text-faint);
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .al-rm {
    opacity: 0;
  }
  .al-row:hover .al-rm,
  .al-row:focus-within .al-rm,
  .al-rm:focus-visible {
    opacity: 1;
  }
  .al-empty {
    display: flex;
    align-items: center;
    gap: var(--sp-5);
    padding: var(--sp-6);
    border: 1px dashed var(--border-strong);
    border-radius: var(--r-md);
    background: var(--panel-inset);
  }
  .al-empty-icon {
    display: inline-flex;
    align-items: center;
    justify-content: center;
    width: 34px;
    height: 34px;
    flex-shrink: 0;
    border-radius: var(--r-md);
    border: 1px solid var(--border);
    background: var(--surface-2);
    color: var(--text-dim);
  }
  .al-empty-text {
    flex: 1;
    min-width: 0;
    display: flex;
    flex-direction: column;
    gap: 2px;
  }
  .al-empty-title {
    margin: 0;
    font-size: var(--text-base);
    font-weight: var(--weight-medium);
    color: var(--text);
  }
  .al-empty-text .hint {
    margin: 0;
    font-size: var(--text-xs);
  }
  .al-add {
    display: flex;
    align-items: center;
    gap: 5px;
    width: 100%;
    height: 30px;
    padding: 0 10px;
    border: 0;
    background: transparent;
    color: var(--text-dim);
    font-size: var(--text-xs);
    font-weight: var(--weight-medium);
    text-align: left;
    cursor: pointer;
  }
  .al-add:hover {
    color: var(--accent-ink);
    background: rgba(var(--accent-rgb), 0.07);
  }
</style>
