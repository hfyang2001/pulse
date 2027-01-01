<script lang="ts">
  import Icon from "../Icon.svelte";
  import { calcIpv4Subnet } from "../../toolkit/textTools";
  import { getToolState, copyToolText } from "./toolState.svelte";

  const s = getToolState("net-subnet", () => ({
    ip: "192.168.10.45",
    mask: "26",
    checkIp: "192.168.10.60",
  }));

  const res = $derived(calcIpv4Subnet(s.ip, s.mask, s.checkIp));

  const ipBinaryBits = $derived.by(() => {
    if (!res.ok || !res.binaryIp) return "";
    return res.binaryIp;
  });
</script>

<div class="sub-tool">
  <div class="sb-card">
    <div class="sb-inputs">
      <div class="sb-field sb-f-ip">
        <label for="subnet-ip">IPv4 地址（也可直接写 192.168.1.10/24）</label>
        <input id="subnet-ip" class="input mono sb-in" bind:value={s.ip} placeholder="192.168.1.130" spellcheck="false" />
      </div>
      <div class="sb-field sb-f-mask">
        <label for="subnet-mask">子网掩码 / 前缀长度</label>
        <input id="subnet-mask" class="input mono sb-in" bind:value={s.mask} placeholder="24 或 255.255.255.0" spellcheck="false" />
      </div>
      <div class="sb-quick">
        <span class="sb-q-lbl">常用前缀</span>
        <div class="sb-q-chips">
          {#each [8, 16, 20, 22, 24, 25, 26, 27, 28, 30] as p (p)}
            <button type="button" class={["sb-q-chip mono", { active: s.mask === String(p) }]} onclick={() => (s.mask = String(p))}>/{p}</button>
          {/each}
        </div>
      </div>
    </div>

    <div class="sb-check-row">
      <label for="subnet-check" class="sb-c-lbl">检测 IP 是否在该网段（可选）</label>
      <input id="subnet-check" class="input input-sm mono sb-c-in" bind:value={s.checkIp} placeholder="输入另一个 IP 测试归属…" spellcheck="false" />
      <button type="button" class="btn btn-ghost btn-sm" onclick={() => { s.ip = "192.168.10.45"; s.mask = "26"; s.checkIp = "192.168.10.60"; }}>恢复示例</button>
      {#if res.containsText}
        <span class={["sb-contains", res.containsTone]}>{res.containsText}</span>
      {/if}
    </div>
  </div>

  {#if res.error}
    <div class="sb-error"><Icon name="warning" size={14} /> <span>{res.error}</span></div>
  {:else if res.ok}
    <div class="sb-result-grid">
      <div class="sb-panel">
        <div class="sbp-head">网段计算结果</div>
        <div class="sb-table">
          {#each res.rows as row (row.label)}
            <div class="sb-tr">
              <span class="sb-th">{row.label}</span>
              <div class="sb-td-val">
                <span class="mono sb-val">{row.value}</span>
                {#if row.hint && !row.hint.startsWith("网络设备") && !row.hint.startsWith("网络")}
                  <span class="sb-hint" title={row.hint}>{row.hint}</span>
                {/if}
              </div>
              <button type="button" class="sb-copy" onclick={() => void copyToolText(row.value, `已复制 ${row.label}`)} title="复制该结果">
                <Icon name="copy" size={11} />
              </button>
            </div>
          {/each}
        </div>
      </div>

      <div class="sb-panel">
        <div class="sbp-head">IP 与子网掩码二进制位对照（每 8 位一组）</div>
        <div class="sb-bin-box">
          <div class="sb-bin-row">
            <span class="sbb-lbl">IP 地址</span>
            <pre class="mono sbb-val">{ipBinaryBits}</pre>
          </div>
          <div class="sb-bin-row mask-row">
            <span class="sbb-lbl">子网掩码</span>
            <pre class="mono sbb-val">{res.binaryMask}</pre>
          </div>
        </div>
        <div class="sb-net-note">
          <p><strong>子网划分要点</strong></p>
          <p>· 网络地址用于标识网段本身（主机位全 0），不能直接分配给主机。</p>
          <p>· 广播地址用于网段内广播（主机位全 1）；/31 点对点链路按 RFC 3021 例外处理。</p>
          <p>· 反掩码（通配符掩码）常用于 ACL 与 OSPF 宣告网段。</p>
        </div>
      </div>
    </div>
  {/if}
</div>

<style>
  .sub-tool { flex: 1; min-height: 0; overflow-y: auto; padding: 14px 16px 20px; background: var(--panel-inset); }
  .sb-card { border: 1px solid var(--border); border-radius: var(--r-md); background: var(--panel); padding: 12px 14px; margin-bottom: 12px; }
  .sb-inputs { display: grid; grid-template-columns: minmax(180px, 1.1fr) minmax(180px, 1fr) minmax(0, 1.4fr); gap: 14px; align-items: end; }
  .sb-field label { display: block; font-size: var(--text-xs); color: var(--text-dim); margin-bottom: 6px; }
  .sb-in { width: 100%; height: 34px; font-size: 14px; }
  .sb-q-lbl { display: block; font-size: 11px; color: var(--text-faint); margin-bottom: 6px; }
  .sb-q-chips { display: flex; flex-wrap: wrap; gap: 4px; }
  .sb-q-chip {
    border: 1px solid var(--border); background: var(--panel-inset); color: var(--text-dim);
    font-size: 11px; padding: 3px 7px; border-radius: var(--r-xs); cursor: pointer;
  }
  .sb-q-chip.active { background: var(--accent-soft); color: var(--accent-ink); border-color: var(--accent-border); }

  .sb-check-row { display: flex; align-items: center; flex-wrap: wrap; gap: 8px; margin-top: 12px; padding-top: 10px; border-top: 1px solid var(--border); }
  .sb-c-lbl { font-size: var(--text-xs); color: var(--text-dim); }
  .sb-c-in { width: 190px; }
  .sb-contains { font-size: var(--text-xs); padding: 4px 10px; border-radius: var(--r-xs); margin-left: auto; }
  .sb-contains.ok { background: rgba(46, 196, 141, 0.12); color: var(--ok); font-weight: var(--weight-medium); }
  .sb-contains.err { background: rgba(240, 98, 110, 0.12); color: var(--danger); font-weight: var(--weight-medium); }

  .sb-result-grid { display: grid; grid-template-columns: minmax(0, 3fr) minmax(0, 2fr); gap: 12px; }
  .sb-panel { border: 1px solid var(--border); border-radius: var(--r-md); background: var(--panel); overflow: hidden; align-self: start; }
  .sbp-head { padding: 8px 12px; font-size: var(--text-xs); font-weight: var(--weight-semibold); color: var(--text-dim); background: var(--panel-inset); border-bottom: 1px solid var(--border); }
  .sb-tr { display: grid; grid-template-columns: 135px minmax(0, 1fr) 26px; align-items: center; gap: 8px; padding: 8px 12px; border-bottom: 1px solid var(--border); }
  .sb-tr:last-child { border-bottom: 0; }
  .sb-th { font-size: var(--text-xs); color: var(--text-dim); }
  .sb-td-val { display: flex; flex-direction: column; gap: 2px; min-width: 0; }
  .sb-val { font-size: 12.5px; color: var(--text-strong); font-weight: var(--weight-medium); word-break: break-all; user-select: text; }
  .sb-hint { font-size: 10.5px; color: var(--text-faint); }
  .sb-copy { border: 0; background: transparent; color: var(--text-faint); cursor: pointer; width: 24px; height: 24px; display: inline-flex; align-items: center; justify-content: center; border-radius: var(--r-xs); }
  .sb-copy:hover { color: var(--accent-ink); background: var(--surface-2); }

  .sb-bin-box { padding: 12px; }
  .sb-bin-row { display: flex; flex-direction: column; gap: 4px; margin-bottom: 10px; }
  .sbb-lbl { font-size: 11px; color: var(--text-faint); }
  .sbb-val {
    margin: 0; font-family: var(--mono); font-size: 12px; letter-spacing: 1px; color: var(--text-code);
    background: var(--inset); padding: 8px 10px; border-radius: var(--r-sm); border: 1px solid var(--border);
  }
  .mask-row .sbb-val { color: var(--accent-ink); }
  .sb-net-note { padding: 0 12px 12px; font-size: 11.5px; color: var(--text-faint); line-height: 1.7; }
  .sb-net-note p { margin: 0 0 4px; }
  .sb-net-note strong { color: var(--text-dim); }

  .sb-error { display: flex; align-items: center; gap: 8px; padding: 12px 14px; border-radius: var(--r-md); background: rgba(240, 98, 110, 0.1); color: var(--danger); font-size: var(--text-sm); }

  @media (max-width: 1180px) {
    .sb-result-grid { grid-template-columns: 1fr; }
  }
</style>
