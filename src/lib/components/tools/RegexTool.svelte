<script lang="ts">
  import Icon from "../Icon.svelte";
  import { testRegex, REGEX_PRESETS } from "../../toolkit/textTools";
  import { getToolState, copyToolText, pasteToolText } from "./toolState.svelte";

  const SAMPLE_TEXT = `2027-01-01 15:30:01.123 [http-nio-8080-exec-1] INFO  OrderService - 下单成功 orderId=SO10086 ip=192.168.10.25 traceId=9f8a7c6d5b4e3210
2027-01-01 15:30:02.456 [http-nio-8080-exec-2] ERROR PayGateway - 回调超时 trace_id: a1b2c3d4e5f60708 url=https://api.example.com/pay/notify?status=FAIL mobile=13812345678`;

  const s = getToolState("text-regex", () => ({
    pattern: "trace_?id\\s*[=:]\\s*([0-9a-f]{8,})",
    flags: { g: true, i: true, m: true, s: false, u: false },
    text: SAMPLE_TEXT,
    replacement: "trace=$1",
    rightTab: "matches" as "matches" | "replace",
  }));

  const flagStr = $derived(Object.entries(s.flags).filter(([, v]) => v).map(([k]) => k).join(""));
  const res = $derived(testRegex(s.pattern, flagStr, s.text, s.replacement));

  function applyPreset(p: { pattern: string; sample?: string }) {
    s.pattern = p.pattern;
    if (p.sample) s.text = p.sample;
  }
</script>

<div class="rx-tool">
  <div class="rx-bar">
    <div class="rx-pattern-wrap mono">
      <span class="rx-slash">/</span>
      <input class="rx-pattern-input mono" bind:value={s.pattern} placeholder="输入正则表达式，如 (\w+)=(\d+)" aria-label="正则表达式" spellcheck="false" />
      <span class="rx-slash">/{flagStr}</span>
    </div>
    <div class="rx-flags">
      {#each [["g", "全局替换"], ["i", "忽略大小写"], ["m", "多行 ^$"], ["s", "点号跨行"], ["u", "Unicode"]] as [f, tip] (f)}
        <button
          type="button"
          class={["rx-flag mono", { active: s.flags[f as keyof typeof s.flags] }]}
          onclick={() => (s.flags = { ...s.flags, [f]: !s.flags[f as keyof typeof s.flags] })}
          title={tip}
          aria-label={"flag-" + f}
        >{f}</button>
      {/each}
    </div>
    <span class="rx-grow"></span>
    <button type="button" class="btn btn-ghost btn-sm" onclick={() => void pasteToolText((t) => (s.text = t))}>粘贴文本</button>
    <button type="button" class="btn btn-ghost btn-sm" onclick={() => { s.text = SAMPLE_TEXT; s.pattern = "(?:traceId=)([0-9a-f]{8,})"; }}>示例</button>
    <button type="button" class="btn btn-ghost btn-sm" onclick={() => (s.pattern = "")}>清空</button>
  </div>

  <div class="rx-presets">
    <span class="rxp-lbl">常用正则速查</span>
    {#each REGEX_PRESETS as p (p.label)}
      <button type="button" class="rx-chip" onclick={() => applyPreset(p)}>{p.label}</button>
    {/each}
  </div>

  {#if res.error}
    <div class="rx-error"><Icon name="warning" size={13} /> <span>正则语法错误：{res.error}</span></div>
  {/if}

  <div class="rx-main">
    <!-- 左：测试文本与替换表达式 -->
    <div class="rx-left">
      <div class="rx-pane-head">
        <span>测试字符串</span>
        <span class="mono rx-meta">{s.text.length} 字符</span>
      </div>
      <textarea class="rx-text mono" bind:value={s.text} placeholder="粘贴待匹配的日志或文本…" spellcheck="false"></textarea>

      <div class="rx-pane-head sub-head">
        <span>替换为（支持 $1、$2 分组引用）</span>
        <button type="button" class="btn btn-ghost mini-btn" onclick={() => (s.rightTab = "replace")}>查看替换预览</button>
      </div>
      <input class="input input-sm mono rx-rep" bind:value={s.replacement} placeholder="例如 [$1] 或 replacement-$2" aria-label="替换为" spellcheck="false" />
    </div>

    <!-- 右：高亮预览 / 匹配明细 / 替换预览 -->
    <div class="rx-right">
      <div class="rx-right-tabs">
        <div class="rx-rt-left">
          <button type="button" class={["rx-rt", { active: s.rightTab === "matches" }]} onclick={() => (s.rightTab = "matches")}>
            匹配与高亮
          </button>
          <button type="button" class={["rx-rt", { active: s.rightTab === "replace" }]} onclick={() => (s.rightTab = "replace")}>
            替换预览
          </button>
        </div>
        <div class="rx-rt-right">
          {#if res.ok && s.pattern}
            <span class={["rx-count-badge", { zero: res.count === 0 }]}>共匹配 {res.count} 处{res.truncated ? "（已截断显示）" : ""}</span>
          {/if}
          {#if s.rightTab === "replace"}
            <button type="button" class="btn btn-subtle mini-btn" onclick={() => void copyToolText(res.replacedText, "已复制替换结果")} disabled={!res.ok}>复制结果</button>
          {/if}
        </div>
      </div>

      {#if s.rightTab === "matches"}
        <div class="rx-highlight-box mono">
          {#if !s.pattern}
            <span class="rx-dim">输入正则后将实时高亮所有匹配内容</span>
          {:else if res.ok}
            {#each res.segments as seg, i (i)}
              {#if seg.match}<mark class="rx-mark" title={seg.idx ? "第 " + seg.idx + " 处匹配" : ""}>{seg.text}</mark>{:else}{seg.text}{/if}
            {/each}
          {/if}
        </div>
        <div class="rx-matches-table">
          {#if res.matches.length > 0}
            <div class="rxm-head mono">
              <span>#</span><span>位置</span><span>完整匹配</span><span>捕获分组</span>
            </div>
            {#each res.matches.slice(0, 500) as m, i (i)}
              <div class="rxm-row mono">
                <span class="rxm-idx">{i + 1}</span>
                <span class="rxm-pos">{m.index}–{m.index + m.length}</span>
                <span class="rxm-full" title={m.text}>{m.text || "(空匹配)"}</span>
                <span class="rxm-grps" title={m.groups.join(" | ")}>{m.groups.length ? m.groups.map((g, gi) => `$${gi + 1}=${g}`).join("  ") : "—"}</span>
              </div>
            {/each}
          {:else if s.pattern && res.ok}
            <div class="rx-none">没有匹配到任何内容（可尝试勾选 <code>i</code> 忽略大小写或 <code>m</code> 多行模式）</div>
          {/if}
        </div>
      {:else}
        <div class="rx-replace-box">
          <textarea class="rx-replace-area mono" readonly value={res.ok ? res.replacedText : ""} placeholder="替换后的完整文本将显示在这里…" spellcheck="false"></textarea>
          <div class="rx-rep-tip">当前替换模式：{s.flags.g ? "g 全局替换（替换所有匹配）" : "替换第一处匹配（勾选上方 g 标志可全局替换）"}</div>
        </div>
      {/if}
    </div>
  </div>
</div>

<style>
  .rx-tool { flex: 1; min-height: 0; display: flex; flex-direction: column; background: var(--panel); }
  .rx-bar {
    flex-shrink: 0; display: flex; align-items: center; flex-wrap: wrap; gap: 8px;
    padding: 8px 14px; border-bottom: 1px solid var(--border); background: var(--panel-inset);
  }
  .rx-pattern-wrap {
    flex: 1; min-width: 240px; display: flex; align-items: center;
    border: 1px solid var(--border-strong); border-radius: var(--r-md); background: var(--inset);
    padding: 0 10px; height: 30px;
  }
  .rx-pattern-wrap:focus-within { border-color: var(--accent); box-shadow: var(--ring); }
  .rx-slash { color: var(--text-faint); font-size: 12.5px; }
  .rx-pattern-input { flex: 1; min-width: 0; border: 0; background: transparent; color: var(--text-code); font-size: 13px; outline: none; padding: 0 6px; }
  .rx-flags { display: flex; gap: 4px; }
  .rx-flag {
    width: 26px; height: 26px; border-radius: var(--r-sm); border: 1px solid var(--border);
    background: var(--panel); color: var(--text-faint); font-size: 12px; cursor: pointer;
  }
  .rx-flag.active { background: var(--accent-soft); border-color: var(--accent-border); color: var(--accent-ink); font-weight: 600; }
  .rx-grow { flex: 0 0 0; }

  .rx-presets {
    flex-shrink: 0; display: flex; align-items: center; flex-wrap: wrap; gap: 6px;
    padding: 6px 14px; border-bottom: 1px solid var(--border); background: var(--panel);
  }
  .rxp-lbl { font-size: 11px; color: var(--text-faint); margin-right: 4px; }
  .rx-chip {
    border: 1px solid var(--border); background: var(--panel-inset); color: var(--text-dim);
    font-size: 11px; padding: 2px 8px; border-radius: var(--r-full); cursor: pointer;
  }
  .rx-chip:hover { border-color: var(--accent-border); color: var(--accent-ink); }

  .rx-error {
    flex-shrink: 0; display: flex; align-items: center; gap: 6px; padding: 7px 14px;
    background: rgba(240, 98, 110, 0.1); color: var(--danger); font-size: var(--text-xs);
    border-bottom: 1px solid rgba(240, 98, 110, 0.25);
  }

  .rx-main { flex: 1; min-height: 0; display: grid; grid-template-columns: minmax(0, 5fr) minmax(0, 7fr); }
  .rx-left { display: flex; flex-direction: column; min-height: 0; border-right: 1px solid var(--border); }
  .rx-pane-head {
    flex-shrink: 0; display: flex; align-items: center; justify-content: space-between;
    padding: 0 12px; height: 32px; font-size: var(--text-xs); color: var(--text-dim);
    background: var(--panel); border-bottom: 1px solid var(--border);
  }
  .rx-meta { color: var(--text-faint); font-size: 11px; }
  .sub-head { border-top: 1px solid var(--border); }
  .mini-btn { padding: 1px 6px; font-size: 11px; height: 22px; min-height: 22px; }
  .rx-text {
    flex: 1; min-height: 80px; resize: none; border: 0; padding: 10px 12px;
    background: var(--inset); color: var(--text-code); font-family: var(--mono); font-size: 12.5px; line-height: 1.6; outline: none;
  }
  .rx-rep { margin: 8px 12px 10px; width: calc(100% - 24px); }

  .rx-right { display: flex; flex-direction: column; min-height: 0; }
  .rx-right-tabs {
    flex-shrink: 0; display: flex; align-items: center; justify-content: space-between;
    height: 32px; padding: 0 10px; border-bottom: 1px solid var(--border); background: var(--panel);
  }
  .rx-rt-left { display: flex; align-self: stretch; gap: 4px; }
  .rx-rt {
    position: relative; border: 0; background: transparent; padding: 0 10px;
    font-size: var(--text-xs); color: var(--text-dim); cursor: pointer;
  }
  .rx-rt.active { color: var(--accent-ink); font-weight: var(--weight-medium); }
  .rx-rt.active::after { content: ""; position: absolute; left: 6px; right: 6px; bottom: 0; height: 2px; background: var(--accent); }
  .rx-rt-right { display: flex; align-items: center; gap: 8px; }
  .rx-count-badge { font-size: 11px; padding: 1px 7px; border-radius: var(--r-xs); background: rgba(46, 196, 141, 0.12); color: var(--ok); }
  .rx-count-badge.zero { background: var(--surface-2); color: var(--text-faint); }

  .rx-highlight-box {
    flex-shrink: 0; max-height: 210px; min-height: 76px; overflow-y: auto;
    padding: 10px 12px; background: var(--inset); border-bottom: 1px solid var(--border);
    font-size: 12.5px; line-height: 1.65; white-space: pre-wrap; word-break: break-all; color: var(--text-code);
  }
  .rx-mark {
    background: rgba(var(--accent-rgb), 0.28); color: var(--text-strong);
    border-bottom: 2px solid var(--accent); border-radius: 2px; padding: 0 1px;
  }
  .rx-dim { color: var(--text-faint); }

  .rx-matches-table { flex: 1; min-height: 0; overflow: auto; background: var(--panel-inset); }
  .rxm-head, .rxm-row {
    display: grid; grid-template-columns: 34px 90px minmax(0, 1fr) minmax(0, 1.3fr);
    gap: 8px; padding: 5px 12px; font-size: 11.5px; border-bottom: 1px solid var(--border); align-items: center;
  }
  .rxm-head { position: sticky; top: 0; background: var(--panel); color: var(--text-faint); font-size: 11px; z-index: 1; }
  .rxm-idx { color: var(--text-faint); }
  .rxm-pos { color: var(--text-faint); font-size: 11px; }
  .rxm-full { color: var(--ok); white-space: nowrap; overflow: hidden; text-overflow: ellipsis; }
  .rxm-grps { color: var(--text-dim); white-space: nowrap; overflow: hidden; text-overflow: ellipsis; }
  .rx-none { padding: 20px; text-align: center; font-size: var(--text-xs); color: var(--text-faint); }
  .rx-none code { font-family: var(--mono); color: var(--accent-ink); }

  .rx-replace-box { flex: 1; min-height: 0; display: flex; flex-direction: column; }
  .rx-replace-area {
    flex: 1; min-height: 0; resize: none; border: 0; padding: 12px;
    background: var(--inset); color: var(--text-code); font-family: var(--mono); font-size: 12.5px; line-height: 1.65; outline: none;
  }
  .rx-rep-tip { padding: 5px 12px; font-size: 11px; color: var(--text-faint); border-top: 1px solid var(--border); }
</style>
