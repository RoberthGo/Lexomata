import { SHORTCUT_GROUPS } from '../generated/ui';
import { Modal, PrimaryButton } from './Modal';

interface ShortcutsDialogProps {
  onClose: () => void;
}

// Fuente única: design/ui.toml (la app nativa muestra la misma guía).
const GROUPS = SHORTCUT_GROUPS;

export function ShortcutsDialog({ onClose }: ShortcutsDialogProps) {
  return (
    <Modal
      title="Atajos de teclado"
      subtitle="Referencia rápida para diseñar y simular más rápido."
      onClose={onClose}
      width="max-w-lg"
      footer={<PrimaryButton onClick={onClose}>Entendido</PrimaryButton>}
    >
      <div className="space-y-4">
        {GROUPS.map((group) => (
          <div key={group.title} className="space-y-1.5">
            <h3 className="text-meta font-semibold text-[var(--text-secondary)]">
              {group.title}
            </h3>
            <div className="divide-y divide-[var(--border-subtle)] rounded-[var(--radius-sm)] border border-[var(--border-subtle)] bg-[var(--bg-surface-elevated)]">
              {group.items.map((item) => (
                <div
                  key={item.keys}
                  className="flex items-center justify-between gap-3 px-2.5 py-1.5 text-meta"
                >
                  <span className="text-[var(--text-secondary)]">{item.label}</span>
                  <kbd className="mono shrink-0 rounded-[4px] border border-[var(--border-strong)] bg-[var(--bg-surface)] px-1.5 py-0.5 text-meta text-[var(--text-primary)]">
                    {item.keys}
                  </kbd>
                </div>
              ))}
            </div>
          </div>
        ))}
      </div>
    </Modal>
  );
}
