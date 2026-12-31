<script lang="ts">
  import { app } from "../store.svelte";
  import { untrack } from "svelte";
  import Modal from "./Modal.svelte";
  import TagInput from "./TagInput.svelte";
  import Icon from "./Icon.svelte";

  const dlg = $derived(app.saveCaseDialog!);

  const init = untrack(() => ({ ...app.saveCaseDialog!, tags: [...(app.saveCaseDialog?.tags ?? [])] }));
  let name = $state(init.defaultName);
  let category = $state(init.category || "正向");
  let tags = $state<string[]>(init.tags);
  let note = $state(init.note ?? "");
  let saveResponse = $state(init.saveResponse);
  let busy = $state(false);
  let inputEl = $state<HTMLInputElement | undefined>();

  const iface = $derived(app.interfaces.find((i) => i.id === dlg.interfaceId) ?? null);
  const baseName = $derived((iface?.name || "接口").trim());

  const SUFFIX_SUGGESTIONS = ["成功", "失败", "参数有误", "缺少必填参数", "记录不存在", "数据为空", "没有权限"];

  const categoryOptions = $derived.by(() => {
    const set = new Set<string>(["正向", "负向", "边界值", "安全性", "其他"]);
    for (const c of app.projectCases) {
      const v = (c.category ?? "").trim();
      if (v) set.add(v);
    }
    return Array.from(set);
  });

  const tagSuggestions = $derived.by(() => {
    const set = new Set<string>();
    for (const c of app.projectCases) {
      for (const t of c.tags ?? []) if (t.trim()) set.add(t.trim());
    }
    return Array.from(set).sort();
  });

  $effect(() => {
    setTimeout(() => {
      inputEl?.focus();
      inputEl?.select();
    }, 30);
  });

  function applySuffix(sfx: string) {
    const cur = name.trim();
    // 以接口名为主体拼接建议后缀（或替换已附着的常见后缀）
    const root = cur.startsWith(baseName) && cur.length > baseName.length ? baseName : cur || baseName;
    name = root + sfx;
  }

  async function submit(asNew = false) {
    if (busy || !name.trim()) {
      if (!name.trim()) app.toast("请填写用例名称", "err");
      return;
    }
    busy = true;
    try {
      await app.confirmSaveCaseDialog(
        { name: name.trim(), category: category.trim() || "正向", tags, note, saveResponse },
        asNew,
      );
    } finally {
      busy = false;
    }
  }
</script>

<Modal
  title={dlg.isInterfaceSource ? "保存为用例" : dlg.isNew ? "保存为用例（命名）" : "用例命名 / 另存为"}
  width={560}
  onclose={() => app.closeSaveCaseDialog()}
>
  <form class="sc-form" onsubmit={(e) => { e.preventDefault(); void submit(false); }}>
    <div class="sc-iface-row">
      <span class="sc-lbl">所属接口</span>
      <div class="sc-iface">
        {#if iface}
          <span class="mono m-tag">{iface.method}</span>
          <span class="if-name" title={iface.url}>{iface.name || iface.url}</span>
        {:else}
          <span class="if-name">接口 {dlg.interfaceId}</span>
        {/if}
      </div>
    </div>

    <div class="field">
      <label class="lbl" for="sc-name">用例名称 <i class="req">*</i></label>
      <input
        id="sc-name"
        bind:this={inputEl}
        class="input"
        bind:value={name}
        placeholder="给这条用例起个名字，如：比亚迪成功 / 参数校验失败"
        maxlength="120"
        spellcheck="false"
        autocomplete="off"
      />
      <div class="suffix-row">
        <span class="sfx-lbl">建议后缀</span>
        {#each SUFFIX_SUGGESTIONS as sfx (sfx)}
          <button type="button" class="sfx-chip" onclick={() => applySuffix(sfx)} title="点击生成「{baseName}{sfx}」">{sfx}</button>
        {/each}
      </div>
    </div>

    <div class="grid2">
      <div class="field">
        <label class="lbl" for="sc-cat">分组</label>
        <input
          id="sc-cat"
          class="input"
          list="sc-cat-list"
          bind:value={category}
          placeholder="正向（默认）/ 负向 / 自定义分组"
          spellcheck="false"
        />
        <datalist id="sc-cat-list">
          {#each categoryOptions as c (c)}
            <option value={c}></option>
          {/each}
        </datalist>
      </div>
      <label class="chk-line save-resp-lbl">
        <input type="checkbox" bind:checked={saveResponse} />
        <span>同时保存响应<span class="sub">存为参考响应</span></span>
      </label>
    </div>

    <div class="field">
      <span class="lbl">标签（可多选，用于渠道/场景筛选，如：比亚迪、吉利、车渠道）</span>
      <TagInput tags={tags} suggestions={tagSuggestions} placeholder="输入标签后回车，或点击下方常用标签" ariaLabel="保存用例标签" />
    </div>

    <div class="field">
      <label class="lbl" for="sc-note">备注（可选）</label>
      <textarea id="sc-note" class="input note-in" rows="2" bind:value={note} placeholder="这组用例测什么场景？" spellcheck="false"></textarea>
    </div>
  </form>
  {#snippet footer()}
    <div class="sc-foot-left">
      <span class="foot-hint">保存后挂载到左树对应接口下方</span>
    </div>
    <button type="button" class="btn btn-ghost" onclick={() => app.closeSaveCaseDialog()} disabled={busy}>取消</button>
    {#if !dlg.isInterfaceSource && !dlg.isNew}
      <button type="button" class="btn btn-subtle" onclick={() => void submit(true)} disabled={busy || !name.trim()} title="保留原用例不变，以当前参数与名称另存一条新用例">
        <Icon name="copy" size={12} /> 另存为新用例
      </button>
    {:else}
      <button type="button" class="btn btn-subtle" onclick={() => void submit(true)} disabled={busy || !name.trim()} title="以当前名称新建一条独立用例">
        <Icon name="copy" size={12} /> 另存为新用例
      </button>
    {/if}
    <button type="button" class="btn btn-primary" onclick={() => void submit(false)} disabled={busy || !name.trim()} title="Ctrl + Enter 确认">
      <Icon name="save" size={13} /> {busy ? "保存中…" : "保 存"}
    </button>
  {/snippet}
</Modal>

<style>
  .sc-form {
    display: flex;
    flex-direction: column;
    gap: 12px;
  }
  .sc-iface-row {
    display: flex;
    align-items: center;
    gap: 10px;
  }
  .sc-lbl {
    font-size: var(--text-xs);
    color: var(--text-dim);
    flex-shrink: 0;
  }
  .sc-iface {
    display: inline-flex;
    align-items: center;
    gap: 8px;
    padding: 4px 10px;
    border-radius: var(--r-sm, 6px);
    background: var(--surface-2);
    min-width: 0;
    flex: 1;
  }
  .m-tag {
    font-size: 10.5px;
    font-weight: 700;
    color: var(--accent-ink);
  }
  .if-name {
    font-size: var(--text-xs);
    color: var(--text);
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .field {
    display: flex;
    flex-direction: column;
    gap: 5px;
    min-width: 0;
  }
  .lbl {
    font-size: var(--text-xs);
    font-weight: var(--weight-medium);
    color: var(--text-dim);
  }
  .req {
    color: var(--danger);
    font-style: normal;
  }
  .suffix-row {
    display: flex;
    align-items: center;
    flex-wrap: wrap;
    gap: 5px;
    margin-top: 2px;
  }
  .sfx-lbl {
    font-size: 11px;
    color: var(--text-faint);
    margin-right: 3px;
  }
  .sfx-chip {
    height: 22px;
    padding: 0 8px;
    border: 1px solid var(--border);
    border-radius: 11px;
    background: var(--surface-1);
    color: var(--text-dim);
    font-size: 11px;
    cursor: pointer;
  }
  .sfx-chip:hover {
    color: var(--accent-ink);
    border-color: rgba(var(--accent-rgb), 0.45);
    background: rgba(var(--accent-rgb), 0.08);
  }
  .grid2 {
    display: grid;
    grid-template-columns: minmax(0, 1fr) auto;
    gap: 14px;
    align-items: end;
  }
  .save-resp-lbl {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    height: 32px;
    font-size: var(--text-xs);
    color: var(--text);
    cursor: pointer;
  }
  .save-resp-lbl .sub {
    font-size: 11px;
    color: var(--text-faint);
    margin-left: 4px;
  }
  .note-in {
    resize: vertical;
  }
  .sc-foot-left {
    margin-right: auto;
  }
  .foot-hint {
    font-size: 11px;
    color: var(--text-faint);
  }</style>
