<script lang="ts">
  import Icon from "../Icon.svelte";
  import { genUuidBatch, genPasswordBatch, passwordStrength } from "../../toolkit/cryptoTools";
  import { getToolState, copyToolText } from "./toolState.svelte";

  const s = getToolState("crypto-uuid-pwd", () => ({
    tab: "uuid" as "uuid" | "pwd",
    uuidItems: genUuidBatch(10),
    uuidCount: 10, uuidUpper: false, uuidNoDash: false,
    pwdCount: 8,
    pwdOpts: { length: 20, lower: true, upper: true, digits: true, symbols: true, excludeAmbiguous: true },
    pwdItems: genPasswordBatch(8, { length: 20, lower: true, upper: true, digits: true, symbols: true, excludeAmbiguous: true }),
  }));

  const strength = $derived(passwordStrength(s.pwdOpts));

  function regenUuid() {
    s.uuidItems = genUuidBatch(s.uuidCount, s.uuidUpper, s.uuidNoDash);
  }
  function regenPwd() {
    s.pwdItems = genPasswordBatch(s.pwdCount, s.pwdOpts);
  }
</script>

<div class="up-tool">
  <div class="up-bar">
    <div class="seg">
      <button type="button" class={{ active: s.tab === "uuid" }} onclick={() => (s.tab = "uuid")}>UUID v4 批量生成</button>
      <button type="button" class={{ active: s.tab === "pwd" }} onclick={() => (s.tab = "pwd")}>随机密码 / 密钥生成</button>
    </div>
    <span class="up-grow"></span>
    <span class="up-secure-note"><Icon name="shield" size={11} /> 密码学安全随机数（crypto.getRandomValues）</span>
  </div>

  {#if s.tab === "uuid"}
    <div class="up-config">
      <div class="up-row">
        <label class="up-opt">生成数量
          <select class="input input-sm" bind:value={s.uuidCount} onchange={regenUuid} aria-label="UUID 生成数量">
            {#each [5, 10, 20, 50, 100] as n (n)}<option value={n}>{n} 个</option>{/each}
          </select>
        </label>
        <label class="up-check"><input type="checkbox" bind:checked={s.uuidUpper} onchange={regenUuid} /> 大写字母</label>
        <label class="up-check"><input type="checkbox" bind:checked={s.uuidNoDash} onchange={regenUuid} /> 去除连字符（-）</label>
        <button type="button" class="btn btn-primary btn-sm" onclick={regenUuid}><Icon name="refresh" size={12} /> 重新生成</button>
      </div>
    </div>
    <div class="up-results">
      <div class="up-res-head">
        <span>生成结果（{s.uuidItems.length} 个）· 点击任意一行单独复制</span>
        <button type="button" class="btn btn-subtle btn-sm" onclick={() => void copyToolText(s.uuidItems.join("\n"), `已复制 ${s.uuidItems.length} 个 UUID`)}>
          <Icon name="copy" size={11} /> 复制全部 UUID
        </button>
      </div>
      <div class="up-list mono">
        {#each s.uuidItems as u, i (i)}
          <button type="button" class="up-item" onclick={() => void copyToolText(u, "已复制 UUID：" + u)}>
            <span class="up-idx">{String(i + 1).padStart(2, "0")}</span>
            <span class="up-val">{u}</span>
            <Icon name="copy" size={11} />
          </button>
        {/each}
      </div>
    </div>
  {:else}
    <div class="up-config">
      <div class="pwd-grid">
        <div class="pwd-len-box">
          <div class="pl-head"><span>密码长度</span><strong class="mono">{s.pwdOpts.length} 位</strong></div>
          <input
            type="range" min="8" max="64" bind:value={s.pwdOpts.length}
            onchange={regenPwd} aria-label="密码长度"
          />
          <div class="pl-ticks mono"><span>8</span><span>24</span><span>48</span><span>64</span></div>
        </div>
        <div class="pwd-opts">
          <label class="up-check"><input type="checkbox" bind:checked={s.pwdOpts.lower} onchange={regenPwd} /> 小写字母 (a-z)</label>
          <label class="up-check"><input type="checkbox" bind:checked={s.pwdOpts.upper} onchange={regenPwd} /> 大写字母 (A-Z)</label>
          <label class="up-check"><input type="checkbox" bind:checked={s.pwdOpts.digits} onchange={regenPwd} /> 数字 (0-9)</label>
          <label class="up-check"><input type="checkbox" bind:checked={s.pwdOpts.symbols} onchange={regenPwd} /> 特殊符号 (!@#$...)</label>
          <label class="up-check"><input type="checkbox" bind:checked={s.pwdOpts.excludeAmbiguous} onchange={regenPwd} /> 排除易混淆字符 (0, O, 1, l, I)</label>
          <label class="up-opt">数量
            <select class="input input-sm" bind:value={s.pwdCount} onchange={regenPwd} aria-label="密码生成数量">
              {#each [1, 5, 8, 10, 20] as n (n)}<option value={n}>{n} 个</option>{/each}
            </select>
          </label>
        </div>
      </div>

      <div class="pwd-foot">
        <div class="pwd-strength">
          <span class="ps-lbl">强度评估</span>
          <div class="ps-bar">
            <div class={["ps-fill", strength.tone]} style={`width: ${Math.min(100, Math.round((strength.bits / 128) * 100))}%`}></div>
          </div>
          <span class={["ps-text", strength.tone]}>{strength.label} · 熵约 {strength.bits} bits</span>
        </div>
        <button type="button" class="btn btn-primary btn-sm" onclick={regenPwd} disabled={!strength.bits}><Icon name="refresh" size={12} /> 生成密码</button>
      </div>
    </div>

    <div class="up-results">
      <div class="up-res-head">
        <span>随机结果（点击单行复制）</span>
        <button type="button" class="btn btn-subtle btn-sm" onclick={() => void copyToolText(s.pwdItems.join("\n"), "已复制全部密码")} disabled={!s.pwdItems.length}>
          <Icon name="copy" size={11} /> 复制全部
        </button>
      </div>
      <div class="up-list mono">
        {#each s.pwdItems as p, i (i)}
          <button type="button" class="up-item" onclick={() => void copyToolText(p, "已复制密码到剪贴板")}>
            <span class="up-idx">{String(i + 1).padStart(2, "0")}</span>
            <span class="up-val">{p}</span>
            <Icon name="copy" size={11} />
          </button>
        {:else}
          <div class="up-empty">请至少勾选一种字符类型后点击「生成密码」</div>
        {/each}
      </div>
    </div>
  {/if}
</div>

<style>
  .up-tool { flex: 1; min-height: 0; display: flex; flex-direction: column; background: var(--panel); }
  .up-bar {
    flex-shrink: 0; display: flex; align-items: center; justify-content: space-between; gap: 12px;
    padding: 8px 14px; border-bottom: 1px solid var(--border); background: var(--panel-inset);
  }
  .up-grow { flex: 1; }
  .up-secure-note { display: inline-flex; align-items: center; gap: 5px; font-size: 11px; color: var(--ok); }
  .up-config { flex-shrink: 0; padding: 10px 14px; border-bottom: 1px solid var(--border); }
  .up-row { display: flex; align-items: center; flex-wrap: wrap; gap: 14px; }
  .up-opt { display: inline-flex; align-items: center; gap: 6px; font-size: var(--text-xs); color: var(--text-dim); white-space: nowrap; flex-shrink: 0; }
  .up-check { display: inline-flex; align-items: center; gap: 5px; font-size: var(--text-xs); color: var(--text-dim); cursor: pointer; user-select: none; }
  .up-check input { accent-color: var(--accent); margin: 0; }

  .pwd-grid { display: grid; grid-template-columns: minmax(220px, 1fr) minmax(0, 2fr); gap: 24px; align-items: center; }
  .pl-head { display: flex; justify-content: space-between; font-size: var(--text-xs); color: var(--text-dim); margin-bottom: 6px; }
  .pl-head strong { color: var(--accent-ink); font-size: 14px; }
  .pwd-len-box input[type="range"] { width: 100%; accent-color: var(--accent); cursor: pointer; }
  .pl-ticks { display: flex; justify-content: space-between; font-size: 10px; color: var(--text-faint); }
  .pwd-opts { display: flex; flex-wrap: wrap; gap: 10px 16px; align-items: center; }
  .pwd-foot { display: flex; align-items: center; justify-content: space-between; margin-top: 12px; padding-top: 10px; border-top: 1px dashed var(--border); }
  .pwd-strength { display: flex; align-items: center; gap: 10px; }
  .ps-lbl { font-size: var(--text-xs); color: var(--text-dim); }
  .ps-bar { width: 140px; height: 6px; border-radius: 99px; background: var(--surface-2); overflow: hidden; }
  .ps-fill { height: 100%; border-radius: 99px; transition: width 0.2s; }
  .ps-fill.weak { background: var(--danger); }
  .ps-fill.medium { background: var(--warn); }
  .ps-fill.strong { background: var(--ok); }
  .ps-text { font-size: 11.5px; font-weight: var(--weight-medium); }
  .ps-text.weak { color: var(--danger); }
  .ps-text.medium { color: var(--warn); }
  .ps-text.strong { color: var(--ok); }

  .up-results { flex: 1; min-height: 0; display: flex; flex-direction: column; background: var(--inset); }
  .up-res-head {
    flex-shrink: 0; display: flex; align-items: center; justify-content: space-between;
    padding: 6px 14px; background: var(--panel); border-bottom: 1px solid var(--border);
    font-size: var(--text-xs); color: var(--text-dim);
  }
  .up-list { flex: 1; min-height: 0; overflow-y: auto; padding: 8px; }
  .up-item {
    width: 100%; display: flex; align-items: center; gap: 12px;
    padding: 7px 12px; border: 1px solid transparent; border-radius: var(--r-sm);
    background: transparent; color: var(--text-code); font-family: var(--mono); font-size: 13px;
    cursor: pointer; text-align: left; margin-bottom: 2px;
  }
  .up-item:hover { background: var(--panel); border-color: var(--accent-border); }
  .up-idx { color: var(--text-faint); font-size: 11px; width: 24px; }
  .up-val { flex: 1; }
  .up-item :global(svg) { color: var(--text-faint); opacity: 0; }
  .up-item:hover :global(svg) { opacity: 1; color: var(--accent-ink); }
  .up-empty { padding: 24px; text-align: center; color: var(--text-faint); font-size: var(--text-sm); }

  @media (max-width: 1100px) {
    .pwd-grid { grid-template-columns: 1fr; gap: 10px; }
  }
</style>
