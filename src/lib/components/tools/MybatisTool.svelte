<script lang="ts">
  import Icon from "../Icon.svelte";
  import { parseMyBatisLogs, formatSqlText, type MyBatisSqlEntry } from "../../mybatis";
  import { getToolState, copyToolText, pasteToolText, textStat } from "./toolState.svelte";

  const s = getToolState("legacy-mybatis", () => ({ input: "", prettySql: true }));
  const mbResult = $derived(parseMyBatisLogs(s.input));

  const SAMPLE = `2026-12-29 10:30:15.101 [http-nio-8080-exec-3] DEBUG c.pulse.demo.OrderMapper.selectOrders - ==>  Preparing: SELECT id, order_no, status FROM orders
WHERE tenant_id = ? AND status = ? AND remark LIKE ?
2026-12-29 10:30:15.102 [http-nio-8080-exec-3] DEBUG c.pulse.demo.OrderMapper.selectOrders - ==> Parameters: 88(Long), PAID(String), %新,春(O'Reilly)%(String)
2026-12-29 10:30:15.105 [http-nio-8080-exec-3] DEBUG c.pulse.demo.OrderMapper.selectOrders - <==      Total: 2
2026-12-29 10:30:16.200 [http-nio-8080-exec-4] DEBUG c.pulse.demo.AccountMapper.updateBalance - ==> Preparing: UPDATE account SET balance = balance - ? WHERE user_id = ? AND version = ?
2026-12-29 10:30:16.201 [http-nio-8080-exec-4] DEBUG c.pulse.demo.AccountMapper.updateBalance - ==> Parameters: 19.9(BigDecimal), (null), 3(Integer)
2026-12-29 10:30:16.203 [http-nio-8080-exec-4] DEBUG c.pulse.demo.AccountMapper.updateBalance - <==    Updates: 1`;

  function displaySql(e: MyBatisSqlEntry): string {
    const withSemi = e.executableSql.replace(/;\s*$/, "") + ";";
    return s.prettySql ? formatSqlText(e.executableSql) + ";" : withSemi;
  }
</script>

<div class="m-tool">
  <div class="m-bar">
    <span class="m-tip">自动识别 <code>==&gt; Preparing</code> / <code>Parameters</code> / <code>Total·Updates</code>，把 <code>?</code> 回填为可执行 SQL</span>
    <span class="m-grow"></span>
    <button type="button" class="btn btn-ghost btn-sm" onclick={() => void pasteToolText((t) => (s.input = t))}>粘贴剪贴板</button>
    <button type="button" class="btn btn-ghost btn-sm" onclick={() => (s.input = SAMPLE)}>载入示例</button>
    <button type="button" class="btn btn-ghost btn-sm" onclick={() => (s.input = "")}>清空</button>
  </div>

  <div class="m-split">
    <section class="m-pane">
      <div class="m-pane-bar"><span class="m-title">MyBatis 控制台日志</span><span class="m-meta mono">{textStat(s.input)}</span></div>
      <textarea class="m-area mono" bind:value={s.input} placeholder={"粘贴 MyBatis 日志，例如：\n==>  Preparing: SELECT * FROM user WHERE id = ? AND status = ?\n==> Parameters: 1001(Long), ACTIVE(String)\n<==      Total: 1"} spellcheck="false"></textarea>
    </section>

    <section class="m-pane mb">
      <div class="m-pane-bar">
        <span class="m-title">解析结果（{mbResult.sqlCount} 条 SQL · 带参数 {mbResult.withParamsCount} 条）</span>
        <div class="m-acts">
          <button type="button" class="btn btn-ghost btn-sm" onclick={() => (s.prettySql = !s.prettySql)}>{s.prettySql ? "切换单行 SQL" : "切换多行美化"}</button>
          <button type="button" class="btn btn-primary btn-sm" onclick={() => void copyToolText(mbResult.entries.map((e) => displaySql(e)).join("\n\n"), `已复制全部 ${mbResult.entries.length} 条可执行 SQL`)} disabled={mbResult.sqlCount === 0}>
            <Icon name="copy" size={12} /> 复制全部 SQL
          </button>
        </div>
      </div>
      <div class="m-results">
        {#if mbResult.entries.length === 0}
          <div class="m-empty">
            <Icon name="database" size={26} />
            <p>粘贴 MyBatis 日志后自动解析</p>
            <span>支持多行 SQL、SpringBoot 时间戳前缀、参数含逗号/括号、空参数与 null、多条 SQL 连续块</span>
          </div>
        {:else}
          {#each mbResult.entries as e, i (e.id)}
            <div class="sql-card">
              <div class="sql-card-head">
                <span class="sql-idx mono">#{i + 1}</span>
                <span class="sql-stmt mono" title={e.statement}>{e.statement || "（未识别 Mapper 语句名）"}</span>
                {#if e.result}<span class="sql-res">{e.result.replace("<==", "").trim()}</span>{/if}
                <button type="button" class="btn btn-subtle btn-sm" onclick={() => void copyToolText(displaySql(e), "已复制第 " + (i + 1) + " 条 SQL")}>
                  <Icon name="copy" size={11} /> 复制 SQL
                </button>
              </div>
              <pre class="sql-pre mono">{displaySql(e)}</pre>
              {#if e.params.length > 0}
                <div class="param-list">
                  {#each e.params as p, pi (pi)}
                    <span class="param-chip mono" title={"原始：" + p.raw}>${pi + 1} = {p.value === "" ? "''" : p.value.length > 28 ? p.value.slice(0, 28) + "…" : p.value}<em>{p.type}</em></span>
                  {/each}
                </div>
              {/if}
            </div>
          {/each}
        {/if}
      </div>
    </section>
  </div>
</div>

<style>
  .m-tool { flex: 1; min-width: 0; min-height: 0; display: flex; flex-direction: column; }
  .m-bar { flex-shrink: 0; display: flex; align-items: center; flex-wrap: wrap; gap: 6px; padding: 8px 12px; border-bottom: 1px solid var(--border); background: var(--panel-inset); }
  .m-tip { font-size: var(--text-xs); color: var(--text-dim); }
  .m-tip code { font-family: var(--mono); color: var(--accent-ink); }
  .m-grow { flex: 1; }
  .m-split { flex: 1; min-height: 0; display: grid; grid-template-columns: minmax(0, 1fr) minmax(0, 1fr); }
  .m-pane { min-width: 0; min-height: 0; display: flex; flex-direction: column; border-right: 1px solid var(--border); }
  .m-pane:last-child { border-right: 0; }
  .m-pane-bar { flex-shrink: 0; display: flex; align-items: center; justify-content: space-between; gap: 8px; min-height: 38px; padding: 0 12px; border-bottom: 1px solid var(--border); background: var(--panel); }
  .m-title { font-size: var(--text-xs); font-weight: var(--weight-medium); color: var(--text-dim); }
  .m-meta { font-size: 10.5px; color: var(--text-faint); margin-left: auto; }
  .m-acts { display: flex; align-items: center; gap: 4px; margin-left: auto; }
  .m-area { flex: 1; min-height: 0; width: 100%; resize: none; border: 0; padding: 12px 14px; background: var(--inset); color: var(--text-code); font-family: var(--mono); font-size: 12.5px; line-height: 1.6; outline: none; }
  .m-results { flex: 1; min-height: 0; overflow-y: auto; padding: 10px 12px; background: var(--inset); display: flex; flex-direction: column; gap: 10px; }
  .m-empty { display: flex; flex-direction: column; align-items: center; justify-content: center; gap: 8px; height: 100%; min-height: 240px; color: var(--text-faint); text-align: center; }
  .m-empty p { margin: 4px 0 0; font-size: var(--text-base); color: var(--text-dim); }
  .m-empty span { max-width: 420px; font-size: var(--text-xs); line-height: 1.6; }
  .sql-card { border: 1px solid var(--border); border-radius: var(--r-md); background: var(--panel); overflow: hidden; }
  .sql-card-head { display: flex; align-items: center; gap: 8px; padding: 6px 10px; border-bottom: 1px solid var(--border); background: var(--panel-inset); }
  .sql-idx { font-size: 11.5px; font-weight: 600; color: var(--accent-ink); }
  .sql-stmt { flex: 1; min-width: 0; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; font-size: 11.5px; color: var(--text-dim); }
  .sql-res { flex-shrink: 0; font-size: 11px; padding: 1px 6px; border-radius: 3px; background: rgba(46, 196, 141, 0.12); color: var(--ok); }
  .sql-pre { margin: 0; padding: 10px 12px; font-size: 12px; line-height: 1.6; color: var(--text-code); font-family: var(--mono); white-space: pre-wrap; word-break: break-word; user-select: text; }
  .param-list { display: flex; flex-wrap: wrap; gap: 5px; padding: 7px 10px; border-top: 1px solid var(--border); }
  .param-chip { font-size: 11px; padding: 2px 7px; border-radius: 3px; background: var(--surface-1); border: 1px solid var(--border); color: var(--text); }
  .param-chip em { font-style: normal; color: var(--text-faint); margin-left: 4px; font-size: 10.5px; }
</style>
