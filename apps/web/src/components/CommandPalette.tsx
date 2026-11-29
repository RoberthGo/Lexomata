import { useEffect, useMemo, useRef, useState } from 'react';
import {
  ArrowLeftRight,
  Download,
  FilePlus2,
  FlaskConical,
  FolderOpen,
  Keyboard,
  Maximize2,
  PanelRight,
  Redo2,
  Save,
  Search,
  Sigma,
  SlidersHorizontal,
  Table2,
  Undo2,
  Zap,
  type LucideIcon,
} from 'lucide-react';
import { COMMANDS, type CommandId } from '../generated/ui';

// Iconos Lucide por nombre (los mismos que usa design/ui.toml [[commands]]).
const ICONS: Record<string, LucideIcon> = {
  'file-plus-2': FilePlus2,
  'folder-open': FolderOpen,
  save: Save,
  download: Download,
  'undo-2': Undo2,
  'redo-2': Redo2,
  'maximize-2': Maximize2,
  zap: Zap,
  'panel-right': PanelRight,
  'sliders-horizontal': SlidersHorizontal,
  'table-2': Table2,
  sigma: Sigma,
  'flask-conical': FlaskConical,
  keyboard: Keyboard,
  'arrow-left-right': ArrowLeftRight,
};

/** Quita acentos y pasa a minúsculas para buscar "automata" y encontrar "autómata". */
function fold(text: string): string {
  return text.normalize('NFD').replace(/[̀-ͯ]/g, '').toLowerCase();
}

interface CommandPaletteProps {
  onRun: (id: CommandId) => void;
  onClose: () => void;
  /** Comandos que no aplican ahora (p. ej. minimizar en una MT). */
  disabled?: ReadonlySet<CommandId>;
}

export function CommandPalette({ onRun, onClose, disabled }: CommandPaletteProps) {
  const [query, setQuery] = useState('');
  const [index, setIndex] = useState(0);
  const inputRef = useRef<HTMLInputElement>(null);
  const listRef = useRef<HTMLUListElement>(null);

  const items = useMemo(() => {
    const words = fold(query).split(/\s+/).filter(Boolean);
    return COMMANDS.filter((command) => !disabled?.has(command.id)).filter((command) => {
      const haystack = fold(`${command.label} ${command.id}`);
      return words.every((word) => haystack.includes(word));
    });
  }, [query, disabled]);

  useEffect(() => {
    inputRef.current?.focus();
  }, []);

  useEffect(() => {
    setIndex(0);
  }, [query]);

  useEffect(() => {
    listRef.current
      ?.querySelector<HTMLElement>(`[data-index="${index}"]`)
      ?.scrollIntoView({ block: 'nearest' });
  }, [index]);

  const run = (id: CommandId) => {
    onClose();
    onRun(id);
  };

  return (
    <div
      className="fixed inset-0 z-50 flex items-start justify-center bg-black/45 px-4 pt-[12vh]"
      onPointerDown={(event) => {
        if (event.target === event.currentTarget) {
          onClose();
        }
      }}
    >
      <div
        role="dialog"
        aria-modal="true"
        aria-label="Paleta de comandos"
        className="w-full max-w-md overflow-hidden rounded-[var(--radius-lg)] border border-[var(--border-subtle)] bg-[var(--bg-surface)] shadow-[var(--shadow-panel)]"
      >
        <div className="flex items-center gap-2 border-b border-[var(--border-subtle)] px-3">
          <Search aria-hidden="true" className="h-4 w-4 shrink-0 text-[var(--text-muted)]" />
          <input
            ref={inputRef}
            value={query}
            onChange={(event) => setQuery(event.target.value)}
            onKeyDown={(event) => {
              if (event.key === 'ArrowDown') {
                event.preventDefault();
                setIndex((current) => Math.min(items.length - 1, current + 1));
              } else if (event.key === 'ArrowUp') {
                event.preventDefault();
                setIndex((current) => Math.max(0, current - 1));
              } else if (event.key === 'Enter') {
                event.preventDefault();
                const item = items[index];
                if (item) {
                  run(item.id);
                }
              } else if (event.key === 'Escape') {
                event.preventDefault();
                onClose();
              }
            }}
            placeholder="Escribe una acción…"
            aria-label="Buscar acción"
            aria-controls="command-palette-list"
            aria-activedescendant={items[index] ? `command-${items[index].id}` : undefined}
            className="h-11 w-full bg-transparent text-body text-[var(--text-primary)] outline-none placeholder:text-[var(--text-muted)]"
          />
        </div>
        <ul
          ref={listRef}
          id="command-palette-list"
          role="listbox"
          className="max-h-[50vh] overflow-y-auto p-1"
        >
          {items.length === 0 ? (
            <li className="px-3 py-6 text-center text-ui text-[var(--text-secondary)]">
              Ninguna acción coincide con «{query}».
            </li>
          ) : null}
          {items.map((item, i) => {
            const Icon = ICONS[item.icon];
            const selected = i === index;
            return (
              <li
                key={item.id}
                id={`command-${item.id}`}
                role="option"
                aria-selected={selected}
                data-index={i}
                onPointerMove={() => setIndex(i)}
                onClick={() => run(item.id)}
                className={`flex cursor-pointer items-center gap-2.5 rounded-[var(--radius-sm)] px-2.5 py-2 text-ui ${
                  selected
                    ? 'bg-[var(--accent-selection-soft)] text-[var(--text-primary)]'
                    : 'text-[var(--text-secondary)]'
                }`}
              >
                <span className="flex h-4 w-4 shrink-0 items-center justify-center">
                  {Icon ? <Icon aria-hidden="true" className="h-4 w-4" /> : null}
                </span>
                <span className="min-w-0 flex-1 truncate">{item.label}</span>
                {item.shortcut ? (
                  <kbd className="mono shrink-0 rounded border border-[var(--border-subtle)] px-1.5 text-meta text-[var(--text-muted)]">
                    {item.shortcut}
                  </kbd>
                ) : null}
              </li>
            );
          })}
        </ul>
      </div>
    </div>
  );
}
