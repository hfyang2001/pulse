<script lang="ts">
  import { app } from "../store.svelte";
  import Icon from "./Icon.svelte";
  import Modal from "./Modal.svelte";
  import { subtreeInterfaceCount } from "../tree";

  const folder = app.folderDeleteTarget!;
  const count = $derived(subtreeInterfaceCount(app.folders, app.interfaces, folder.id));
  let busy = $state(false);

  async function confirm(deleteInterfaces: boolean) {
    if (busy) return;
    busy = true;
    await app.deleteFolder(folder.id, deleteInterfaces);
    busy = false;
  }

  function close() {
    app.folderDeleteTarget = null;
  }
</script>

<Modal title="删除目录" width={480} onclose={close}>
  <div class="body">
    <div class="notice danger">
      <span class="notice-ico"><Icon name="warning" size={16} /></span>
      <p class="lead">
        确定删除目录 <strong>「{folder.name}」</strong>及其全部子目录吗？此操作不可撤销。
      </p>
    </div>
    {#if count > 0}
      <p class="tip">
        该目录下共有 <strong class="num">{count}</strong> 个接口，请选择处理方式：
      </p>
      <ul class="opts">
        <li>
          <span class="opt-name">移回根目录</span>
          <span class="opt-desc">保留接口，变为项目根级接口</span>
        </li>
        <li>
          <span class="opt-name danger">一并删除</span>
          <span class="opt-desc">接口随目录一起删除</span>
        </li>
      </ul>
    {:else}
      <p class="tip">该目录下没有接口。</p>
    {/if}
  </div>
  {#snippet footer()}
    <button class="btn btn-ghost" onclick={close}>取消</button>
    {#if count > 0}
      <button class="btn btn-ghost" onclick={() => confirm(false)} disabled={busy}>移回根目录并删除</button>
      <button class="btn btn-danger" onclick={() => confirm(true)} disabled={busy}>
        <Icon name="trash" size={13} /> 一并删除接口
      </button>
    {:else}
      <button class="btn btn-danger" onclick={() => confirm(true)} disabled={busy}>
        <Icon name="trash" size={13} /> 删除目录
      </button>
    {/if}
  {/snippet}
</Modal>

<style>
  .body {
    display: flex;
    flex-direction: column;
    gap: var(--sp-5);
  }
  .notice {
    display: flex;
    align-items: flex-start;
    gap: var(--sp-5);
    padding: var(--sp-6);
    border-radius: var(--r-lg);
    border: 1px solid var(--border);
    background: var(--surface-1);
  }
  .notice.danger {
    border-color: rgba(251, 113, 133, 0.26);
    background: rgba(251, 113, 133, 0.07);
  }
  .notice-ico {
    display: inline-flex;
    align-items: center;
    justify-content: center;
    width: 30px;
    height: 30px;
    flex-shrink: 0;
    border-radius: var(--r-md);
    background: rgba(251, 113, 133, 0.16);
    color: var(--danger);
  }
  .lead {
    margin: 0;
    font-size: var(--text-base);
    line-height: var(--lh-base);
    color: var(--text);
  }
  strong {
    color: var(--text-strong);
    font-weight: var(--weight-semibold);
  }
  .num {
    color: var(--warn);
    font-weight: var(--weight-semibold);
  }
  .tip {
    margin: 0;
    font-size: var(--text-sm);
    line-height: var(--lh-base);
    color: var(--text-dim);
  }
  .opts {
    display: flex;
    flex-direction: column;
    gap: var(--sp-4);
    margin: 0;
    padding: 0;
    list-style: none;
  }
  .opts li {
    display: flex;
    align-items: baseline;
    gap: var(--sp-5);
    padding: 8px 12px;
    border-radius: var(--r-md);
    border: 1px solid var(--border);
    background: var(--surface-1);
    font-size: var(--text-sm);
    line-height: var(--lh-base);
  }
  .opt-name {
    flex-shrink: 0;
    min-width: 68px;
    font-weight: var(--weight-semibold);
    color: var(--text);
  }
  .opt-name.danger {
    color: var(--danger);
  }
  .opt-desc {
    color: var(--text-dim);
  }
</style>
