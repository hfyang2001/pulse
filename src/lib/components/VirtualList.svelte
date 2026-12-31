<script lang="ts" generics="T">
  import { untrack, type Snippet } from "svelte";

  interface Props {
    items: T[];
    rowHeight: number;
    row: Snippet<[T, number]>;
    overscan?: number;
    class?: string;
    scrollToIndex?: number | null;
    scrollSeq?: number;
  }
  let {
    items,
    rowHeight,
    row,
    overscan = 6,
    class: className = "",
    scrollToIndex = null,
    scrollSeq = 0,
  }: Props = $props();

  let viewportH = $state(0);
  let scrollTop = $state(0);
  let el = $state<HTMLDivElement | undefined>();

  $effect(() => {
    void scrollSeq;
    if (!scrollSeq || !el) return;
    untrack(() => {
      const idx = scrollToIndex;
      if (idx == null) return;
      const maxIdx = Math.max(0, items.length - 1);
      const target = Math.max(0, Math.min(maxIdx, idx));
      const y = target * rowHeight - Math.max(0, viewportH / 2 - rowHeight / 2);
      el!.scrollTop = Math.max(0, y);
      scrollTop = el!.scrollTop;
    });
  });

  const start = $derived(Math.max(0, Math.floor(scrollTop / rowHeight) - overscan));
  const end = $derived(Math.min(items.length, Math.ceil((scrollTop + viewportH) / rowHeight) + overscan));
  const visible = $derived(items.slice(start, end));

  $effect(() => {
    const max = Math.max(0, items.length * rowHeight - viewportH);
    if (scrollTop > max) scrollTop = max;
  });
</script>

<div
  class={["vlist", className]}
  bind:this={el}
  bind:clientHeight={viewportH}
  onscroll={(e) => (scrollTop = e.currentTarget.scrollTop)}
>
  <div class="vspace" style="height: {items.length * rowHeight}px">
    {#each visible as item, i (start + i)}
      <div class="vrow" style="transform: translateY({(start + i) * rowHeight}px); height: {rowHeight}px">
        {@render row(item, start + i)}
      </div>
    {/each}
  </div>
</div>

<style>
  .vlist {
    position: relative;
    height: 100%;
    overflow-y: auto;
    overflow-x: hidden;
    overscroll-behavior: contain;
    scroll-padding-block: 6px;
    contain: layout paint style;
  }
  .vspace {
    position: relative;
    width: 100%;
  }
  .vrow {
    position: absolute;
    top: 0;
    left: 0;
    right: 0;
    will-change: transform;
    contain: layout paint style;
  }
  /* opt-in hairline separators between virtual rows */
  .vlist.divided .vrow::after {
    content: "";
    position: absolute;
    left: 12px;
    right: 12px;
    bottom: 0;
    height: 1px;
    background: var(--divider);
    pointer-events: none;
  }
  .vlist.divided .vrow:last-child::after {
    display: none;
  }
</style>
