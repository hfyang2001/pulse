import type { ApiSpec, Folder, TestCase } from "./types";

export type TreeRow =
  | { key: string; kind: "folder"; folder: Folder; depth: number; hasChildren: boolean; collapsed: boolean; childCount: number }
  | { key: string; kind: "iface"; iface: ApiSpec; depth: number }
  | { key: string; kind: "case"; testCase: TestCase; iface: ApiSpec; depth: number }
  | { key: string; kind: "newCase"; iface: ApiSpec; depth: number };

const byOrder = (a: Folder, b: Folder) =>
  a.sortOrder - b.sortOrder || a.createdAt - b.createdAt || a.name.localeCompare(b.name);

/** Direct child folders of `parentId` in display order; optionally leaving one folder out. */
export function childrenFolders(folders: Folder[], parentId: string | null, excludeId?: string): Folder[] {
  return folders
    .filter((f) => (f.parentId ?? null) === parentId && f.id !== excludeId)
    .sort(byOrder);
}

/** Direct child interfaces of `folderId` keeping the project's stored order. */
export function childrenInterfaces(interfaces: ApiSpec[], folderId: string | null): ApiSpec[] {
  return interfaces.filter((i) => (i.folderId ?? null) === folderId);
}

/** True when `parentId` is `ancestorId` itself or lies inside its subtree. */
export function isDescendantOrSelf(folders: Folder[], ancestorId: string, parentId: string | null): boolean {
  const map = new Map(folders.map((f) => [f.id, f]));
  let cur: string | null = parentId;
  let guard = 0;
  while (cur && guard++ < 200) {
    if (cur === ancestorId) return true;
    cur = map.get(cur)?.parentId ?? null;
  }
  return false;
}

/** Number of interfaces inside the folder's subtree (folder included). */
export function subtreeInterfaceCount(folders: Folder[], interfaces: ApiSpec[], folderId: string): number {
  const under = new Set<string>([folderId]);
  let changed = true;
  let guard = 0;
  while (changed && guard++ < 200) {
    changed = false;
    for (const f of folders) {
      if (f.parentId && under.has(f.parentId) && !under.has(f.id)) {
        under.add(f.id);
        changed = true;
      }
    }
  }
  let n = 0;
  for (const i of interfaces) if (i.folderId && under.has(i.folderId)) n++;
  return n;
}

/** Flattened folder list for "move to" menus; excludes `excludeId` and the whole subtree under it. */
export function moveTargets(folders: Folder[], excludeId?: string): Array<{ id: string; label: string }> {
  const out: Array<{ id: string; label: string }> = [];
  const walk = (parentId: string | null, depth: number, guard: number) => {
    if (guard > 100) return;
    for (const f of childrenFolders(folders, parentId)) {
      if (excludeId && f.id === excludeId) continue;
      out.push({ id: f.id, label: (depth > 0 ? "　".repeat(depth) : "") + f.name });
      walk(f.id, depth + 1, guard + 1);
    }
  };
  walk(null, 0, 0);
  return out;
}

/**
 * Rows for the virtualized sidebar tree. With a non-empty query the tree switches to a flat
 * filter view: matching folders, matching interfaces (name / URL / method) and interfaces whose
 * ancestor folder name matches are shown inside their ancestor chains, all expanded.
 */
export function buildRows(
  folders: Folder[],
  interfaces: ApiSpec[],
  collapsed: Record<string, true>,
  rawQuery: string,
  cases: TestCase[] = [],
  expandedIfaces: Record<string, boolean> = {},
): TreeRow[] {
  const casesByIface = new Map<string, TestCase[]>();
  for (const c of cases) {
    const arr = casesByIface.get(c.interfaceId) ?? [];
    arr.push(c);
    casesByIface.set(c.interfaceId, arr);
  }
  const q = rawQuery.trim().toLowerCase();
  if (q) return buildFilteredRows(folders, interfaces, q, casesByIface);

  const rows: TreeRow[] = [];
  const parentOf = new Map(folders.map((f) => [f.id, f.parentId ?? null]));
  const counts = new Map<string, number>();
  for (const s of interfaces) {
    let cur: string | null = s.folderId ?? null;
    let guard = 0;
    while (cur && guard++ < 200) {
      counts.set(cur, (counts.get(cur) ?? 0) + 1);
      cur = parentOf.get(cur) ?? null;
    }
  }

  const walk = (parentId: string | null, depth: number, guard: number) => {
    if (guard > 100) return;
    for (const f of childrenFolders(folders, parentId)) {
      const kids = childrenFolders(folders, f.id).length + childrenInterfaces(interfaces, f.id).length;
      const isCollapsed = !!collapsed[f.id];
      rows.push({
        key: "f:" + f.id,
        kind: "folder",
        folder: f,
        depth,
        hasChildren: kids > 0,
        collapsed: isCollapsed,
        childCount: counts.get(f.id) ?? 0,
      });
      if (!isCollapsed) walk(f.id, depth + 1, guard + 1);
    }
    for (const s of childrenInterfaces(interfaces, parentId)) {
      rows.push({ key: "i:" + s.id, kind: "iface", iface: s, depth });
      if (expandedIfaces[s.id]) {
        const list = casesByIface.get(s.id) ?? [];
        for (const c of list) rows.push({ key: "c:" + c.id, kind: "case", testCase: c, iface: s, depth: depth + 1 });
        rows.push({ key: "nc:" + s.id, kind: "newCase", iface: s, depth: depth + 1 });
      }
    }
  };
  walk(null, 0, 0);
  return rows;
}

function buildFilteredRows(
  folders: Folder[],
  interfaces: ApiSpec[],
  q: string,
  casesByIface: Map<string, TestCase[]>,
): TreeRow[] {
  const folderById = new Map(folders.map((f) => [f.id, f]));
  const nameHit = new Set<string>();
  for (const f of folders) if (f.name.toLowerCase().includes(q)) nameHit.add(f.id);

  const ancestorNameHit = (folderId: string | null): boolean => {
    let cur: string | null = folderId;
    let guard = 0;
    while (cur && guard++ < 200) {
      const f = folderById.get(cur);
      if (!f) break;
      if (nameHit.has(f.id)) return true;
      cur = f.parentId ?? null;
    }
    return false;
  };

  const visibleFolders = new Set<string>();
  const addChain = (folderId: string | null) => {
    let cur: string | null = folderId;
    let guard = 0;
    while (cur && guard++ < 200) {
      visibleFolders.add(cur);
      cur = folderById.get(cur)?.parentId ?? null;
    }
  };

  for (const f of folders) {
    if (nameHit.has(f.id) || ancestorNameHit(f.id)) addChain(f.id);
  }

  const matchedIfaces = new Set<string>();
  const matchedCasesByIface = new Map<string, TestCase[]>();

  for (const s of interfaces) {
    const list = casesByIface.get(s.id) ?? [];
    const ifaceHit =
      s.name.toLowerCase().includes(q) ||
      s.url.toLowerCase().includes(q) ||
      s.method.toLowerCase().includes(q) ||
      ancestorNameHit(s.folderId ?? null);
    const caseHits = list.filter(
      (c) =>
        c.name.toLowerCase().includes(q) ||
        (c.channel ?? "").toLowerCase().includes(q) ||
        (c.category ?? "").toLowerCase().includes(q) ||
        (c.tags ?? []).some((tg) => tg.toLowerCase().includes(q)) ||
        (c.groupName ?? "").toLowerCase().includes(q),
    );
    if (ifaceHit || caseHits.length > 0) {
      matchedIfaces.add(s.id);
      matchedCasesByIface.set(s.id, ifaceHit ? [] : caseHits);
      addChain(s.folderId ?? null);
    }
  }

  const rows: TreeRow[] = [];
  const walk = (parentId: string | null, depth: number, guard: number) => {
    if (guard > 100) return;
    for (const f of childrenFolders(folders, parentId)) {
      if (!visibleFolders.has(f.id)) continue;
      const kids =
        childrenFolders(folders, f.id).filter((c) => visibleFolders.has(c.id)).length +
        childrenInterfaces(interfaces, f.id).filter((s) => matchedIfaces.has(s.id)).length;
      rows.push({
        key: "f:" + f.id,
        kind: "folder",
        folder: f,
        depth,
        hasChildren: kids > 0,
        collapsed: false,
        childCount: subtreeInterfaceCount(folders, interfaces, f.id),
      });
      walk(f.id, depth + 1, guard + 1);
    }
    for (const s of childrenInterfaces(interfaces, parentId)) {
      if (!matchedIfaces.has(s.id)) continue;
      rows.push({ key: "i:" + s.id, kind: "iface", iface: s, depth });
      const hitCases = matchedCasesByIface.get(s.id) ?? [];
      for (const c of hitCases) {
        rows.push({ key: "c:" + c.id, kind: "case", testCase: c, iface: s, depth: depth + 1 });
      }
    }
  };
  walk(null, 0, 0);
  return rows;
}
