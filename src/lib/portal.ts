/** Svelte 5 attachment：将浮层节点挂到 body 下，避免被滚动容器 overflow 裁切。 */
export function portal(node: HTMLElement) {
  document.body.appendChild(node);
  return () => node.remove();
}
