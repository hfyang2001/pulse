<script lang="ts">
  import Icon from "../Icon.svelte";
  import { parseTimeInput } from "../../toolkit/timeTools";
  import { getToolState, copyToolText, pasteToolText } from "./toolState.svelte";

  const s = getToolState("time-timestamp", () => ({ input: "" }));
  let nowMs = $state(Date.now());

  // 输入为空时每秒刷新当前时间显示
  $effect(() => {
    if (s.input.trim()) return;
    nowMs = Date.now();
    const timer = setInterval(() => (nowMs = Date.now()), 1000);
    return () => clearInterval(timer);
  });

  const res = $derived(parseTimeInput(s.input, s.input.trim() ? nowMs : nowMs));

  const cards = $derived(res.ok ? [
    { label: "Unix 时间戳（秒）", value: String(res.timestampSec), hint: "10 位 · 后端 / Linux date +%s" },
    { label: "Unix 时间戳（毫秒）", value: String(res.timestampMs), hint: "13 位 · Java System.currentTimeMillis()" },
    { label: "本地时间（24 小时制）", value: res.local, hint: `${res.weekday} · ${res.timezoneOffset}` },
    { label: "北京时间（UTC+8 固定）", value: res.beijing, hint: "跨服务器时区排查常用" },
    { label: "本地时间（含毫秒）", value: res.localWithMs, hint: "日志精确时间对齐" },
    { label: "ISO 8601（UTC）", value: res.isoUtc, hint: "JSON 日期与前后端序列化标准格式" },
    { label: "RFC 2822 / HTTP Date", value: res.rfc2822, hint: "HTTP Expires / Last-Modified 头格式" },
    { label: "相对当前时间", value: res.relative, hint: `当前输入类型：${res.inputKind}` },
  ] : []);

  function shift(msDelta: number) {
    const base = res.ok ? res.timestampMs : Date.now();
    const next = base + msDelta;
    s.input = s.input.trim().length <= 12 && /^\d+$/.test(s.input.trim()) && s.input.trim().length <= 11
      ? String(Math.floor(next / 1000))
      : String(next);
  }
</script>

<div class="time-tool">
  <div class="tt-top">
    <div class="tt-input-card">
      <div class="tt-label">
        <span><Icon name="clock" size={14} /> 输入时间戳（秒/毫秒）或日期时间字符串</span>
        <span class="tt-kind">{res.ok ? res.inputKind : ""}</span>
      </div>
      <div class="tt-input-row">
        <input
          class="input tt-input mono"
          bind:value={s.input}
          placeholder="如 1798002500、1798002500000、2027-01-01 15:30:00（留空实时显示当前时间）"
          aria-label="时间输入"
          spellcheck="false"
        />
        <button type="button" class="btn btn-subtle" onclick={() => (s.input = String(Date.now()))}>
          <Icon name="refresh" size={12} /> 当前毫秒
        </button>
        <button type="button" class="btn btn-ghost" onclick={() => void pasteToolText((t) => (s.input = t.trim()))}>粘贴</button>
        <button type="button" class="btn btn-ghost" onclick={() => (s.input = "")} disabled={!s.input}>清空</button>
      </div>

      <div class="tt-shifts">
        <span class="ts-lbl">快捷偏移（在当前结果上增减）：</span>
        {#each [
          { label: "-1 天", ms: -86400000 },
          { label: "-1 小时", ms: -3600000 },
          { label: "-10 分钟", ms: -600000 },
          { label: "-5 分钟", ms: -300000 },
        ] as b (b.label)}
          <button type="button" class="btn btn-ghost btn-sm" onclick={() => shift(b.ms)} disabled={!res.ok}>{b.label}</button>
        {/each}
        <span class="ts-sep">|</span>
        {#each [
          { label: "+5 分钟", ms: 300000 },
          { label: "+10 分钟", ms: 600000 },
          { label: "+1 小时", ms: 3600000 },
          { label: "+1 天", ms: 86400000 },
        ] as b (b.label)}
          <button type="button" class="btn btn-ghost btn-sm" onclick={() => shift(b.ms)} disabled={!res.ok}>{b.label}</button>
        {/each}
      </div>
    </div>
  </div>

  {#if res.error}
    <div class="tt-error"><Icon name="warning" size={14} /> <span>{res.error}</span></div>
  {:else}
    <div class="tt-grid">
      {#each cards as c (c.label)}
        <div class="tt-card">
          <div class="ttc-head">
            <span class="ttc-label">{c.label}</span>
            <button type="button" class="ttc-copy" onclick={() => void copyToolText(c.value, `已复制：${c.label}`)} title="复制该值">
              <Icon name="copy" size={12} />
            </button>
          </div>
          <div class="ttc-value mono" title={c.value}>{c.value}</div>
          <div class="ttc-hint" title={c.hint}>{c.hint}</div>
        </div>
      {/each}
    </div>
  {/if}
</div>

<style>
  .time-tool {
    flex: 1;
    min-height: 0;
    overflow-y: auto;
    padding: 14px 16px 20px;
    background: var(--panel-inset);
  }
  .tt-input-card {
    border: 1px solid var(--border);
    border-radius: var(--r-md);
    background: var(--panel);
    padding: 12px 14px;
    margin-bottom: 14px;
  }
  .tt-label {
    display: flex;
    align-items: center;
    justify-content: space-between;
    margin-bottom: 8px;
    font-size: var(--text-xs);
    color: var(--text-dim);
  }
  .tt-label > span:first-child { display: inline-flex; align-items: center; gap: 6px; font-weight: var(--weight-semibold); color: var(--text-strong); }
  .tt-kind { color: var(--accent-ink); font-size: 11px; }
  .tt-input-row { display: flex; align-items: center; gap: 8px; }
  .tt-input { flex: 1; height: 36px; font-size: 14px; }
  .tt-shifts {
    display: flex;
    align-items: center;
    flex-wrap: wrap;
    gap: 4px;
    margin-top: 10px;
  }
  .ts-lbl { font-size: 11.5px; color: var(--text-faint); margin-right: 4px; }
  .ts-sep { color: var(--border-strong); margin: 0 4px; }
  .tt-grid {
    display: grid;
    grid-template-columns: repeat(auto-fill, minmax(290px, 1fr));
    gap: 10px;
  }
  .tt-card {
    border: 1px solid var(--border);
    border-radius: var(--r-md);
    background: var(--panel);
    padding: 10px 12px;
  }
  .ttc-head { display: flex; align-items: center; justify-content: space-between; margin-bottom: 6px; }
  .ttc-label { font-size: var(--text-xs); color: var(--text-dim); font-weight: var(--weight-medium); }
  .ttc-copy {
    display: inline-flex; align-items: center; justify-content: center;
    width: 24px; height: 24px; border: 0; border-radius: var(--r-xs);
    background: transparent; color: var(--text-faint); cursor: pointer;
  }
  .ttc-copy:hover { background: var(--surface-2); color: var(--accent-ink); }
  .ttc-value {
    font-size: 14.5px;
    font-weight: var(--weight-medium);
    color: var(--text-strong);
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
    margin-bottom: 4px;
    user-select: text;
  }
  .ttc-hint { font-size: 11px; color: var(--text-faint); white-space: nowrap; overflow: hidden; text-overflow: ellipsis; }
  .tt-error {
    display: flex; align-items: center; gap: 8px;
    padding: 12px 14px; border-radius: var(--r-md);
    background: rgba(240, 98, 110, 0.1); color: var(--danger);
    border: 1px solid rgba(240, 98, 110, 0.3); font-size: var(--text-sm);
  }
</style>
