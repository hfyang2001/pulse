<script lang="ts">
  import Icon from "../Icon.svelte";
  import { parseCron, CRON_PRESETS, fmtDateLocal } from "../../toolkit/timeTools";
  import { getToolState, copyToolText, pasteToolText } from "./toolState.svelte";

  const s = getToolState("time-cron", () => ({
    expr: "0 30 9 ? * MON-FRI",
    customBase: false,
    baseText: "",
  }));

  const baseMs = $derived.by(() => {
    if (!s.customBase || !s.baseText.trim()) return Date.now();
    const t = Date.parse(s.baseText.trim().replace(" ", "T"));
    return Number.isNaN(t) ? Date.now() : t;
  });
  const baseIsoText = $derived(fmtDateLocal(baseMs));

  const res = $derived(parseCron(s.expr, baseMs, 5));
</script>

<div class="cron-tool">
  <div class="cr-top">
    <div class="cr-input-card">
      <div class="cr-label">
        <span><Icon name="timer" size={14} /> Cron 表达式</span>
        <span class="cr-fmt-tip">5 段：分 时 日 月 周（Linux crontab）｜ 6 段：秒 分 时 日 月 周（Spring / Quartz）</span>
      </div>
      <div class="cr-input-row">
        <input class="input cr-input mono" bind:value={s.expr} placeholder="如 0 */5 * * * ?（空格分隔字段）" aria-label="Cron 表达式" spellcheck="false" />
        <button type="button" class="btn btn-ghost" onclick={() => void pasteToolText((t) => (s.expr = t.trim()))}>粘贴</button>
        <button type="button" class="btn btn-ghost" onclick={() => (s.expr = "")}>清空</button>
      </div>
      <div class="cr-presets">
        {#each CRON_PRESETS as p (p.label)}
          <button type="button" class={["cr-chip", { active: s.expr === p.expr }]} onclick={() => (s.expr = p.expr)}>{p.label}</button>
        {/each}
      </div>
    </div>
  </div>

  {#if res.error}
    <div class="cr-error"><Icon name="warning" size={14} /> <span>{res.error}</span></div>
  {:else if res.ok}
    <div class="cr-summary-card">
      <div class="crs-left">
        <span class="crs-tag">执行规则</span>
        <span class="crs-text">{res.summary}</span>
      </div>
      <div class="crs-right">
        <span class="crs-badge">{res.fieldsCount} 段格式</span>
        <button type="button" class="btn btn-ghost btn-sm" onclick={() => void copyToolText(s.expr, "已复制 Cron 表达式")}>
          <Icon name="copy" size={11} /> 复制表达式
        </button>
      </div>
    </div>

    <div class="cr-main-grid">
      <!-- 左：字段解释与起算时间 -->
      <div class="cr-panel">
        <div class="crp-head">字段含义逐项拆解</div>
        <div class="cr-fields">
          {#each res.fieldExplanations as f (f.label)}
            <div class="cr-field-row">
              <span class="crf-name">{f.label}</span>
              <code class="crf-raw mono">{f.raw}</code>
              <span class="crf-text">{f.text}</span>
            </div>
          {/each}
        </div>

        <div class="cr-base-box">
          <label class="cr-base-check">
            <input type="checkbox" bind:checked={s.customBase} /> 自定义起算时间（默认从现在起算）
          </label>
          {#if s.customBase}
            <div class="cr-base-input-row">
              <input class="input input-sm mono" bind:value={s.baseText} placeholder="2027-01-01 20:00:00" aria-label="自定义起算时间" />
            </div>
          {/if}
          <div class="cr-base-hint">当前起算基准：<span class="mono">{baseIsoText}</span></div>
        </div>
      </div>

      <!-- 右：未来执行时间 -->
      <div class="cr-panel">
        <div class="crp-head crp-head-row">
          <span>未来 {res.nextRuns.length} 次执行时间</span>
          <button type="button" class="btn btn-ghost btn-xs" onclick={() => void copyToolText(res.nextRunsIso.join("\n"), "已复制全部执行时间")}>
            <Icon name="copy" size={11} /> 复制时间列表
          </button>
        </div>
        <div class="cr-runs">
          {#each res.nextRuns as r, i (r)}
            <div class="cr-run-row">
              <span class="crr-idx mono">{i + 1}</span>
              <span class="crr-time mono">{r}</span>
              <button type="button" class="cr-run-copy" onclick={() => void copyToolText(res.nextRunsIso[i], "已复制该次执行时间")} title="复制时间">
                <Icon name="copy" size={11} />
              </button>
            </div>
          {:else}
            <div class="cr-no-runs">未来 5 年内未匹配到执行时间，请检查表达式条件</div>
          {/each}
        </div>
        <div class="cr-syntax-tip">
          <div><strong>支持语法</strong>：通配符 <code>*</code> 与 <code>?</code>（不限）、逗号列表 <code>1,15</code>、范围 <code>1-5</code>、步长 <code>*/5</code> 或 <code>10-30/5</code>。</div>
          <div><strong>星期与日期</strong>：周字段 <code>0</code> 和 <code>7</code> 均表示周日、<code>1</code> 为周一（推荐用 <code>MON-FRI</code> 英文避免歧义）；日字段支持 <code>L</code> 表示月末最后一天。</div>
        </div>
      </div>
    </div>
  {/if}
</div>

<style>
  .cron-tool {
    flex: 1;
    min-height: 0;
    overflow-y: auto;
    padding: 14px 16px 20px;
    background: var(--panel-inset);
  }
  .cr-input-card {
    border: 1px solid var(--border);
    border-radius: var(--r-md);
    background: var(--panel);
    padding: 12px 14px;
    margin-bottom: 12px;
  }
  .cr-label { display: flex; align-items: center; justify-content: space-between; gap: 10px; margin-bottom: 8px; flex-wrap: wrap; }
  .cr-label > span:first-child { display: inline-flex; align-items: center; gap: 6px; font-size: var(--text-sm); font-weight: var(--weight-semibold); color: var(--text-strong); }
  .cr-fmt-tip { font-size: 11px; color: var(--text-faint); }
  .cr-input-row { display: flex; align-items: center; gap: 8px; }
  .cr-input { flex: 1; height: 36px; font-size: 15px; letter-spacing: 0.5px; }
  .cr-presets { display: flex; flex-wrap: wrap; gap: 6px; margin-top: 10px; }
  .cr-chip {
    border: 1px solid var(--border);
    background: var(--panel-inset);
    color: var(--text-dim);
    font-size: 11.5px;
    padding: 3px 9px;
    border-radius: var(--r-full);
    cursor: pointer;
  }
  .cr-chip:hover { border-color: var(--accent-border); color: var(--accent-ink); }
  .cr-chip.active { background: var(--accent-soft); border-color: var(--accent-border); color: var(--accent-ink); }

  .cr-error {
    display: flex; align-items: center; gap: 8px;
    padding: 12px 14px; border-radius: var(--r-md);
    background: rgba(240, 98, 110, 0.1); color: var(--danger);
    border: 1px solid rgba(240, 98, 110, 0.3); font-size: var(--text-sm);
  }

  .cr-summary-card {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 12px;
    padding: 12px 14px;
    margin-bottom: 12px;
    border-radius: var(--r-md);
    background: var(--accent-soft);
    border: 1px solid var(--accent-border);
    border-left: 3px solid var(--accent);
  }
  .crs-left { display: flex; align-items: center; gap: 10px; min-width: 0; flex-wrap: wrap; }
  .crs-tag { font-size: 11px; padding: 2px 7px; border-radius: var(--r-xs); background: var(--panel); color: var(--accent-ink); font-weight: var(--weight-semibold); flex-shrink: 0; }
  .crs-text { font-size: var(--text-lg); font-weight: var(--weight-semibold); color: var(--text-strong); }
  .crs-right { display: flex; align-items: center; gap: 8px; flex-shrink: 0; }
  .crs-badge { font-size: 11px; color: var(--accent-ink); }

  .cr-main-grid {
    display: grid;
    grid-template-columns: minmax(0, 1fr) minmax(0, 1fr);
    gap: 12px;
  }
  .cr-panel {
    border: 1px solid var(--border);
    border-radius: var(--r-md);
    background: var(--panel);
    overflow: hidden;
  }
  .crp-head {
    display: flex; align-items: center; justify-content: space-between;
    padding: 8px 12px; font-size: var(--text-xs); font-weight: var(--weight-semibold);
    color: var(--text-dim); background: var(--panel-inset); border-bottom: 1px solid var(--border);
  }
  .crp-head-row button { font-size: 11px; }
  .cr-field-row {
    display: grid;
    grid-template-columns: 48px 90px minmax(0, 1fr);
    align-items: center;
    gap: 8px;
    padding: 7px 12px;
    border-bottom: 1px solid var(--border);
    font-size: 12px;
  }
  .crf-name { color: var(--text-dim); }
  .crf-raw {
    font-family: var(--mono); font-size: 11.5px; color: var(--accent-ink);
    background: var(--accent-soft); padding: 1px 5px; border-radius: var(--r-xs); width: fit-content;
  }
  .crf-text { color: var(--text-strong); }

  .cr-base-box { padding: 10px 12px; }
  .cr-base-check { display: flex; align-items: center; gap: 6px; font-size: 11.5px; color: var(--text-dim); cursor: pointer; }
  .cr-base-check input { accent-color: var(--accent); margin: 0; }
  .cr-base-input-row { margin-top: 8px; }
  .cr-base-input-row input { width: 100%; }
  .cr-base-hint { margin-top: 8px; font-size: 11px; color: var(--text-faint); }

  .cr-run-row {
    display: flex; align-items: center; gap: 10px;
    padding: 8px 12px; border-bottom: 1px solid var(--border);
  }
  .cr-run-row:hover { background: var(--surface-1); }
  .crr-idx {
    width: 20px; height: 20px; border-radius: 50%;
    background: var(--accent-soft); color: var(--accent-ink);
    font-size: 11px; display: inline-flex; align-items: center; justify-content: center; flex-shrink: 0;
  }
  .crr-time { flex: 1; font-size: 12.5px; color: var(--text-strong); }
  .cr-run-copy {
    display: inline-flex; align-items: center; justify-content: center;
    width: 24px; height: 24px; border: 0; border-radius: var(--r-xs);
    background: transparent; color: var(--text-faint); cursor: pointer;
  }
  .cr-run-copy:hover { background: var(--surface-2); color: var(--accent-ink); }
  .cr-syntax-tip { padding: 10px 12px; font-size: 11px; color: var(--text-faint); line-height: 1.7; }
  .cr-syntax-tip code { font-family: var(--mono); color: var(--accent-ink); background: var(--surface-1); padding: 0 4px; border-radius: 2px; }
  .cr-no-runs { padding: 20px; text-align: center; font-size: var(--text-xs); color: var(--text-faint); }
</style>
