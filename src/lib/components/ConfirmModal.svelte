<script lang="ts">
  import { app } from "../store.svelte";
  import Modal from "./Modal.svelte";
  import Icon from "./Icon.svelte";

  const keys = $derived(app.confirmClose?.keys ?? []);
  const dirtyQuick = $derived.by(() => {
    const set = new Set(keys);
    return app.tabs.filter((t) => set.has(t.key) && t.kind === "quick").length;
  });

  function close() {
    app.cancelCloseTabs();
  }
</script>

<Modal title="关闭标签" width={440} onclose={close}>
  {#if dirtyQuick > 0}
    <div class="notice warn">
      <span class="notice-ico"><Icon name="warning" size={16} /></span>
      <div class="notice-body">
        <p class="msg">即将关闭的标签中包含 <b class="num">{dirtyQuick}</b> 个未保存的快捷请求，关闭后内容将无法恢复。</p>
        <p class="sub">可先取消并为快捷请求点击「保存为接口」。</p>
      </div>
    </div>
  {:else}
    <div class="notice">
      <span class="notice-ico"><Icon name="info" size={16} /></span>
      <p class="msg">确定关闭这些标签吗？</p>
    </div>
  {/if}
  {#snippet footer()}
    <button class="btn btn-ghost" onclick={close}>取消</button>
    <button class="btn btn-danger" onclick={() => app.confirmCloseTabs()}>
      {dirtyQuick > 0 ? "关闭并丢弃" : "关闭标签"}
    </button>
  {/snippet}
</Modal>

<style>
  .notice {
    display: flex;
    align-items: flex-start;
    gap: var(--sp-5);
    padding: var(--sp-6);
    border-radius: var(--r-lg);
    border: 1px solid var(--border);
    background: var(--surface-1);
  }
  .notice.warn {
    border-color: rgba(251, 191, 36, 0.28);
    background: rgba(251, 191, 36, 0.07);
  }
  .notice-ico {
    display: inline-flex;
    align-items: center;
    justify-content: center;
    width: 30px;
    height: 30px;
    flex-shrink: 0;
    border-radius: var(--r-md);
    background: var(--surface-2);
    color: var(--text-dim);
  }
  .notice.warn .notice-ico {
    background: rgba(251, 191, 36, 0.16);
    color: var(--warn);
  }
  .notice-body {
    display: flex;
    flex-direction: column;
    gap: 4px;
    min-width: 0;
  }
  .msg {
    margin: 0;
    font-size: var(--text-base);
    line-height: var(--lh-base);
    color: var(--text);
  }
  .msg b {
    font-family: var(--mono);
    font-weight: var(--weight-bold);
    color: var(--warn);
  }
  .sub {
    margin: 0;
    font-size: var(--text-xs);
    line-height: var(--lh-base);
    color: var(--text-faint);
  }
</style>
