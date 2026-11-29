import type { EdgeRef } from './model/project';

export type Tool = 'select' | 'state' | 'transition' | 'erase';

export type Selection =
  | { kind: 'none' }
  | { kind: 'state'; id: string }
  | { kind: 'multi'; stateIds: string[] }
  | { kind: 'edge'; from: string; to: string }
  /** Varias aristas elegidas con Ctrl+clic en el lienzo (siempre 2 o más). */
  | { kind: 'edges'; edges: EdgeRef[] };

/** Aristas que abarca la selección actual (vacío si no hay aristas). */
export function selectedEdges(selection: Selection): EdgeRef[] {
  if (selection.kind === 'edge') {
    return [{ from: selection.from, to: selection.to }];
  }
  return selection.kind === 'edges' ? selection.edges : [];
}

/** Ctrl+clic sobre una arista: la añade o la quita de la selección. */
export function toggleEdgeInSelection(selection: Selection, edge: EdgeRef): Selection {
  const current = selectedEdges(selection);
  const exists = current.some((item) => item.from === edge.from && item.to === edge.to);
  const next = exists
    ? current.filter((item) => item.from !== edge.from || item.to !== edge.to)
    : [...current, edge];
  if (next.length === 0) {
    return { kind: 'none' };
  }
  if (next.length === 1 && next[0]) {
    return { kind: 'edge', from: next[0].from, to: next[0].to };
  }
  return { kind: 'edges', edges: next };
}

/** Selección tras invertir: cada arista pasa a apuntar al revés (los lazos quedan igual). */
export function invertedSelection(selection: Selection): Selection {
  if (selection.kind === 'edge') {
    return { kind: 'edge', from: selection.to, to: selection.from };
  }
  if (selection.kind === 'edges') {
    return { kind: 'edges', edges: selection.edges.map(({ from, to }) => ({ from: to, to: from })) };
  }
  return selection;
}

export type InspectorTab = 'properties' | 'delta' | 'formal' | 'batch';

export interface CanvasHandle {
  zoomIn: () => void;
  zoomOut: () => void;
  fit: () => void;
  centerOnState: (stateId: string) => void;
}
