<script lang="ts">
  import type { Snippet } from "svelte";
  import Icon from "../Icon.svelte";
  import { copyToolText, pasteToolText, textStat } from "./toolState.svelte";

  interface Props {
    inputValue: string;
    outputValue: string;
    onInput: (v: string) => void;
    inputTitle?: string;
    outputTitle?: string;
    inputPlaceholder?: string;
    outputPlaceholder?: string;
    note?: string;
    error?: string;
    notePills?: string[];
    sample?: string;
    sampleLabel?: string;
    onSample?: () => void;
    showPaste?: boolean;
    showSwap?: boolean;
    swapLabel?: string;
    onSwap?: () => void;
    inputMeta?: string;
    outputMeta?: string;
    options?: Snippet;
    headerExtra?: Snippet;
    inputExtraActions?: Snippet;
    outputExtraActions?: Snippet;
    outputCustom?: Snippet;
    inputCustom?: Snippet;
  }

  let {
    inputValue, outputValue, onInput,
    inputTitle = "输入", outputTitle = "输出",
    inputPlaceholder = "在这里输入或粘贴内容…", outputPlaceholder = "处理结果将实时显示在这里…",
    note = "", error = "", notePills = [],
    sample = "", sampleLabel = "载入示例", onSample,
    showPaste = true, showSwap = true, swapLabel = "送回输入", onSwap,
    inputMeta, outputMeta,
    options, headerExtra, inputExtraActions, outputExtraActions, outputCustom, inputCustom,
  }: Props = $props();

  function defaultSwap() {
    if (!outputValue) return;
    onInput(outputValue);
  }
</script>

<div class="dual-tool">
  {#if options}
    <div class="dt-options">
      {@render options()}
    </div>
  {/if}

  {#if headerExtra}
    <div class="dt-header-extra">
      {@render headerExtra()}
    </div>
  {/if}

  <div class="dt-grid">
    <section class="dt-pane">
      <div class="dt-pane-bar">
        <span class="dt-pane-title">{inputTitle}</span>
        <span class="dt-pane-meta mono">{inputMeta ?? textStat(inputValue)}</span>
        <div class="dt-pane-acts">
          {#if inputExtraActions}{@render inputExtraActions()}{/if}
          {#if showPaste}
            <button type="button" class="btn btn-ghost btn-xs-sm" onclick={() => void pasteToolText(onInput)} title="从剪贴板读取文本填入">
              <Icon name="clipboardCheck" size={11} /> 粘贴
            </button>
          {/if}
          {#if sample || onSample}
            <button type="button" class="btn btn-ghost btn-xs-sm" onclick={() => (onSample ? onSample() : onInput(sample))}>
              <Icon name="wand" size={11} /> {sampleLabel}
            </button>
          {/if}
          <button type="button" class="btn btn-ghost btn-xs-sm" onclick={() => onInput("")} disabled={!inputValue}>
            <Icon name="close" size={11} /> 清空
          </button>
        </div>
      </div>
      <div class="dt-area-wrap">
        {#if inputCustom}
          {@render inputCustom()}
        {:else}
          <textarea
            class="dt-area mono"
            value={inputValue}
            oninput={(e) => onInput(e.currentTarget.value)}
            placeholder={inputPlaceholder}
            spellcheck="false"
          ></textarea>
        {/if}
      </div>
    </section>

    <section class="dt-pane right">
      <div class="dt-pane-bar">
        <span class="dt-pane-title">{outputTitle}</span>
        <div class="dt-pane-acts">
          {#if showSwap}
            <button
              type="button"
              class="btn btn-ghost btn-xs-sm"
              onclick={() => (onSwap ? onSwap() : defaultSwap())}
              disabled={!outputValue}
              title="将输出结果放回左侧输入框继续处理"
            >
              <Icon name="repeat" size={11} /> {swapLabel}
            </button>
          {/if}
          {#if outputExtraActions}{@render outputExtraActions()}{/if}
          <button type="button" class="btn btn-subtle btn-xs-sm" onclick={() => void copyToolText(outputValue)} disabled={!outputValue}>
            <Icon name="copy" size={11} /> 复制结果
          </button>
        </div>
      </div>
      <div class="dt-area-wrap">
        {#if outputCustom}
          {@render outputCustom()}
        {:else}
          <textarea class="dt-area mono out" readonly value={outputValue} placeholder={outputPlaceholder} spellcheck="false"></textarea>
        {/if}
      </div>
    </section>
  </div>

  <div class="dt-status">
    <div class="dt-status-left">
      {#if error}
        <span class="dt-err"><Icon name="warning" size={12} /> <span>{error}</span></span>
      {:else}
        {#if note || notePills.length}
          {#if note}
            <span class="dt-ok"><Icon name="checkCircle" size={11} /> <span class="dt-note-txt" title={note}>{note}</span></span>
          {/if}
          {#each notePills as p (p)}
            <span class="dt-pill">{p}</span>
          {/each}
        {:else}
          <span class="dt-idle">本地实时计算 · 输入或粘贴后自动生成结果</span>
        {/if}
      {/if}
    </div>
    {#if outputMeta}
      <span class="dt-status-right mono">{outputMeta}</span>
    {/if}
  </div>
</div>

<style>
  .dual-tool {
    flex: 1;
    min-width: 0;
    min-height: 0;
    display: flex;
    flex-direction: column;
  }
  .dt-options {
    flex-shrink: 0;
    display: flex;
    align-items: center;
    flex-wrap: wrap;
    gap: 8px;
    padding: 8px 14px;
    border-bottom: 1px solid var(--border);
    background: var(--panel-inset);
  }
  .dt-header-extra {
    flex-shrink: 0;
    padding: 8px 14px;
    border-bottom: 1px solid var(--border);
    background: var(--panel);
  }
  .dt-grid {
    flex: 1;
    min-height: 0;
    display: grid;
    grid-template-columns: minmax(0, 1fr) minmax(0, 1fr);
  }
  .dt-pane {
    min-width: 0;
    min-height: 0;
    display: flex;
    flex-direction: column;
    border-right: 1px solid var(--border);
  }
  .dt-pane:last-child {
    border-right: 0;
  }
  .dt-pane-bar {
    flex-shrink: 0;
    display: flex;
    align-items: center;
    gap: 10px;
    min-height: 36px;
    padding: 0 10px 0 14px;
    border-bottom: 1px solid var(--border);
    background: var(--panel);
  }
  .dt-pane-title {
    font-size: var(--text-xs);
    font-weight: var(--weight-semibold);
    color: var(--text-dim);
    white-space: nowrap;
  }
  .dt-pane-meta {
    font-size: 10.5px;
    color: var(--text-faint);
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
    flex: 1;
    min-width: 0;
  }
  .dt-pane-acts {
    display: flex;
    align-items: center;
    gap: 2px;
    flex-shrink: 0;
    margin-left: auto;
  }
  .dt-pane-meta:empty {
    flex: 1;
  }
  :global(.btn-xs-sm) {
    padding: 2px 7px;
    font-size: 11px;
    height: 24px;
    min-height: 24px;
  }
  .dt-area-wrap {
    flex: 1;
    min-height: 0;
    display: flex;
    flex-direction: column;
  }
  .dt-area {
    flex: 1;
    min-height: 0;
    width: 100%;
    resize: none;
    border: 0;
    padding: 12px 14px;
    background: var(--inset);
    color: var(--text-code);
    font-family: var(--mono);
    font-size: 12.5px;
    line-height: 1.65;
    outline: none;
    tab-size: 2;
  }
  .dt-area.out {
    background: var(--panel-inset);
  }
  .dt-area::placeholder {
    color: var(--text-faint);
  }
  .dt-area:focus {
    box-shadow: inset 0 0 0 1px var(--accent-border);
  }
  .dt-status {
    flex-shrink: 0;
    min-height: 30px;
    max-height: 72px;
    overflow-y: auto;
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 12px;
    padding: 4px 14px;
    border-top: 1px solid var(--border);
    background: var(--panel);
  }
  .dt-status-left {
    display: flex;
    align-items: center;
    flex-wrap: wrap;
    gap: 6px;
    min-width: 0;
  }
  .dt-ok {
    display: inline-flex;
    align-items: center;
    gap: 5px;
    font-size: var(--text-xs);
    color: var(--ok);
    font-weight: var(--weight-medium);
  }
  .dt-note-txt {
    color: var(--text-dim);
    font-weight: var(--weight-regular);
  }
  .dt-err {
    display: inline-flex;
    align-items: center;
    gap: 5px;
    font-size: var(--text-xs);
    color: var(--danger);
  }
  .dt-pill {
    font-size: 10.5px;
    padding: 1px 6px;
    border-radius: var(--r-xs);
    background: var(--surface-2);
    color: var(--text-dim);
  }
  .dt-idle {
    font-size: 11px;
    color: var(--text-faint);
  }
  .dt-status-right {
    font-size: 11px;
    color: var(--text-faint);
    flex-shrink: 0;
  }
</style>
