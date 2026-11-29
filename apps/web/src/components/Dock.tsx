import {
  ArrowRight,
  CirclePlus,
  Eraser,
  Maximize2,
  MousePointer2,
  ZoomIn,
  ZoomOut,
} from 'lucide-react';
import type { DockPosition } from '../state/useUiPrefs';
import type { Tool } from '../uiTypes';
import { TOOLS as SHARED_TOOLS, VIEW_ACTIONS } from '../generated/ui';

interface DockProps {
  tool: Tool;
  position?: DockPosition;
  onToolChange: (tool: Tool) => void;
  onZoomIn: () => void;
  onZoomOut: () => void;
  onFit: () => void;
}

const ICONS = {
  'mouse-pointer-2': MousePointer2,
  'circle-plus': CirclePlus,
  'arrow-right': ArrowRight,
  eraser: Eraser,
  'zoom-in': ZoomIn,
  'zoom-out': ZoomOut,
  'maximize-2': Maximize2,
} as const;

// Etiquetas, atajos e iconos vienen de design/ui.toml (compartido con la app nativa).
const TOOLS = SHARED_TOOLS.map((item) => ({ ...item, id: item.id as Tool, icon: ICONS[item.icon] }));
const [ZOOM_IN, ZOOM_OUT, FIT] = VIEW_ACTIONS;

export function Dock({
  tool,
  position = 'left',
  onToolChange,
  onZoomIn,
  onZoomOut,
  onFit,
}: DockProps) {
  const isBottom = position === 'bottom';
  const positionClass =
    position === 'right'
      ? 'right-3 top-3 flex-col'
      : position === 'bottom'
        ? 'bottom-3 left-1/2 -translate-x-1/2 flex-row'
        : 'left-3 top-3 flex-col';

  return (
    <div
      className={`pointer-events-auto absolute flex items-center gap-0.5 rounded-[var(--radius-lg)] border border-[var(--border-subtle)] bg-[var(--bg-surface)] p-1 shadow-[var(--shadow-float)] ${positionClass}`}
    >
      {TOOLS.map(({ id, label, shortcut, icon: Icon }) => (
        <button
          key={id}
          type="button"
          title={`${label} (${shortcut})`}
          aria-label={label}
          aria-pressed={tool === id}
          onClick={() => onToolChange(id)}
          className={`group relative flex h-11 w-11 items-center justify-center rounded-[var(--radius-sm)] transition-colors lg:h-8 lg:w-8 ${
            tool === id
              ? 'bg-[var(--accent-selection-soft)] text-[var(--accent-selection)]'
              : 'text-[var(--text-secondary)] hover:bg-[var(--bg-surface-elevated)] hover:text-[var(--text-primary)]'
          }`}
        >
          <Icon aria-hidden="true" className="h-4 w-4" />
          <span
            className={`mono pointer-events-none absolute z-40 hidden rounded border border-[var(--border-subtle)] bg-[var(--bg-surface)] px-1 text-meta text-[var(--text-muted)] group-hover:block ${
              isBottom ? '-top-6 left-1/2 -translate-x-1/2' : position === 'right' ? 'right-10' : 'left-10'
            }`}
          >
            {shortcut}
          </span>
        </button>
      ))}

      <div
        className={
          isBottom
            ? 'mx-0.5 h-5 w-px bg-[var(--border-subtle)]'
            : 'my-0.5 h-px w-5 bg-[var(--border-subtle)]'
        }
      />

      <button
        type="button"
        title={`${ZOOM_IN.label} (${ZOOM_IN.shortcut})`}
        aria-label={ZOOM_IN.label}
        onClick={onZoomIn}
        className="flex h-11 w-11 items-center justify-center rounded-[var(--radius-sm)] text-[var(--text-secondary)] hover:bg-[var(--bg-surface-elevated)] hover:text-[var(--text-primary)] lg:h-7 lg:w-8"
      >
        <ZoomIn aria-hidden="true" className="h-3.5 w-3.5" />
      </button>
      <button
        type="button"
        title={`${ZOOM_OUT.label} (${ZOOM_OUT.shortcut})`}
        aria-label={ZOOM_OUT.label}
        onClick={onZoomOut}
        className="flex h-11 w-11 items-center justify-center rounded-[var(--radius-sm)] text-[var(--text-secondary)] hover:bg-[var(--bg-surface-elevated)] hover:text-[var(--text-primary)] lg:h-7 lg:w-8"
      >
        <ZoomOut aria-hidden="true" className="h-3.5 w-3.5" />
      </button>
      <button
        type="button"
        title={`${FIT.label} (${FIT.shortcut})`}
        aria-label={FIT.label}
        onClick={onFit}
        className="flex h-11 w-11 items-center justify-center rounded-[var(--radius-sm)] text-[var(--text-secondary)] hover:bg-[var(--bg-surface-elevated)] hover:text-[var(--text-primary)] lg:h-7 lg:w-8"
      >
        <Maximize2 aria-hidden="true" className="h-3.5 w-3.5" />
      </button>
    </div>
  );
}
