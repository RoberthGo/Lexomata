import { useCallback, useEffect, useMemo, useRef, useState } from 'react';
import { AlertTriangle, CheckCircle2, X } from 'lucide-react';
import { Dock } from './components/Dock';
import { DriveSyncDialog } from './components/DriveSyncDialog';
import { ExportDialog } from './components/ExportDialog';
import { GraphCanvas } from './components/GraphCanvas';
import { Inspector } from './components/Inspector';
import { Modal, PrimaryButton, SecondaryButton } from './components/Modal';
import { NewProjectDialog } from './components/NewProjectDialog';
import { PreferencesDialog } from './components/PreferencesDialog';
import { ShortcutsDialog } from './components/ShortcutsDialog';
import { SimulationBar } from './components/SimulationBar';
import { TopBar } from './components/TopBar';
import { VersionHistoryDialog } from './components/VersionHistoryDialog';
import {
  TransformationDialog,
  type TransformationReport,
} from './components/TransformationDialog';
import {
  convertNfaToDfa,
  exportJflap,
  getExamples,
  importJflap,
  minimizeDfa,
  validateProject,
} from './engine/wasmAdapter';
import {
  isTuring,
  type ExampleEntry,
  type LexoProject,
  type MachineType,
  type State,
  type Transition,
  type ValidationReport,
} from './engine/types';
import {
  addState,
  addTransition,
  createId,
  createProject,
  invertEdgeGroup,
  invertEdgeGroups,
  markInitial,
  moveStatesByDelta,
  normalizeProject,
  pasteSubgraph,
  projectFileName,
  reassignEdgeGroup,
  removeStates,
  removeTransitions,
  setFaStrictMode,
  toggleAccepting,
  touchProject,
  updateEdgeGroupComment,
  updateState,
} from './model/project';
import { useFaSimulation } from './state/useFaSimulation';
import { useProjectStore } from './state/useProjectStore';
import { useTheme } from './state/useTheme';
import { useTuringSimulation } from './state/useTuringSimulation';
import { useUiPrefs } from './state/useUiPrefs';
import { useValidation } from './state/useValidation';
import {
  deleteProjectLocal,
  getLastProjectId,
  listRecentProjects,
  loadProjectLocal,
  saveLastProjectId,
  saveProjectLocal,
  saveProjectSnapshot,
} from './storage/localDb';
import {
  invertedSelection,
  selectedEdges,
  type CanvasHandle,
  type InspectorTab,
  type Selection,
  type Tool,
} from './uiTypes';
import { STRINGS } from './generated/ui';
import { fileService, isTauriRuntime } from './platform/fileService';
import { completeWebOAuthRedirect } from './platform/gdriveSync';
import { snapToGrid } from './utils/geometry';
import { layoutStates, type LayoutStrategy } from './utils/layout';
import { CommandPalette } from './components/CommandPalette';
import type { CommandId } from './generated/ui';

/** En una MT no aplican la conversión AFN → AFD ni la minimización. */
function conflictCount(report: ValidationReport): number {
  return report.errors.filter((error) => error.code === 'NON_DETERMINISTIC_CONFLICT').length;
}

const TURING_DISABLED_COMMANDS: ReadonlySet<CommandId> = new Set<CommandId>(['convert-nfa', 'minimize']);

type Dialog = 'new' | 'export' | 'type' | 'drive' | 'prefs' | 'history' | 'shortcuts' | 'palette' | null;

interface Toast {
  message: string;
  tone: 'info' | 'error';
}

function projectSnapshotSignature(current: LexoProject): string {
  return JSON.stringify({
    id: current.id,
    machineType: current.machineType,
    states: current.states,
    transitions: current.transitions,
    config: current.config,
  });
}

export function App() {
  const store = useProjectStore();
  const { project } = store;
  const validation = useValidation(project);
  const { theme, setTheme, toggleTheme } = useTheme();
  const { prefs, updatePrefs, resetPrefs } = useUiPrefs();
  const fa = useFaSimulation(project);
  const tm = useTuringSimulation(project);

  const [tool, setTool] = useState<Tool>('select');
  const [selection, setSelection] = useState<Selection>({ kind: 'none' });
  const [inspectorOpen, setInspectorOpen] = useState(true);
  const [inspectorTab, setInspectorTab] = useState<InspectorTab>('properties');
  const [dialog, setDialog] = useState<Dialog>(null);
  const [transformationReport, setTransformationReport] = useState<TransformationReport | null>(null);
  const [pendingFamily, setPendingFamily] = useState<'FA' | 'TM' | null>(null);
  const [examples, setExamples] = useState<ExampleEntry[]>([]);
  const [recentProjects, setRecentProjects] = useState<LexoProject[]>([]);
  const [toast, setToast] = useState<Toast | null>(null);
  const [opening, setOpening] = useState(false);
  const [dragFileOver, setDragFileOver] = useState(false);

  const canvasRef = useRef<CanvasHandle>(null);
  const draggingRef = useRef(false);
  const clipboardRef = useRef<{ states: State[]; transitions: Transition[] } | null>(null);
  const toastTimer = useRef<number | null>(null);
  const restoredRef = useRef(false);
  const userEditedRef = useRef(false);
  const projectRef = useRef(project);
  projectRef.current = project;
  const lastSnapshotSignatureRef = useRef('');

  const commitProject = useCallback(
    (updater: (current: LexoProject) => LexoProject) => {
      userEditedRef.current = true;
      store.commit(updater);
    },
    [store],
  );

  const notify = useCallback((message: string, tone: 'info' | 'error' = 'info') => {
    setToast({ message, tone });
    if (toastTimer.current !== null) {
      window.clearTimeout(toastTimer.current);
    }
    toastTimer.current = window.setTimeout(() => setToast(null), 3600);
  }, []);

  useEffect(() => {
    return () => {
      if (toastTimer.current !== null) {
        window.clearTimeout(toastTimer.current);
      }
    };
  }, []);

  useEffect(() => {
    let cancelled = false;
    getExamples()
      .then((entries) => {
        if (!cancelled) {
          setExamples(entries);
        }
      })
      .catch(() => {
        // Los ejemplos son opcionales; la app sigue siendo usable sin ellos.
      });
    return () => {
      cancelled = true;
    };
  }, []);

  useEffect(() => {
    let cancelled = false;
    (async () => {
      try {
        const lastId = await getLastProjectId();
        if (lastId && !cancelled) {
          const saved = await loadProjectLocal(lastId);
          if (saved && !cancelled && !restoredRef.current && !userEditedRef.current) {
            restoredRef.current = true;
            const normalized = normalizeProject(saved);
            lastSnapshotSignatureRef.current = projectSnapshotSignature(normalized);
            store.resetProject(normalized);
          }
        }
        const recent = await listRecentProjects(8);
        if (!cancelled) {
          setRecentProjects(recent);
        }
      } catch {
        // IndexedDB es opcional; si falla se mantiene el proyecto inicial.
      }
      void completeWebOAuthRedirect()
        .then((completed) => {
          if (completed && !cancelled) {
            setDialog('drive');
            notify('Sesión de Google Drive conectada.');
          }
        })
        .catch(() => {
          // OAuth opcional.
        });
    })();
    return () => {
      cancelled = true;
    };
    // Solo al montar la aplicación.
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, []);

  useEffect(() => {
    const persistLocalNow = () => {
      const latest = projectRef.current;
      void saveProjectLocal(latest)
        .then(() => saveLastProjectId(latest.id))
        .catch(() => {
          // Best-effort al ocultar o cerrar.
        });
    };

    const timer = window.setTimeout(() => {
      void saveProjectLocal(project)
        .then(() => saveLastProjectId(project.id))
        .then(() => listRecentProjects(8))
        .then(setRecentProjects)
        .catch(() => {
          // Silencioso en entornos sin IndexedDB persistente.
        });
    }, 500);

    const handleVisibility = () => {
      if (document.visibilityState === 'hidden') {
        persistLocalNow();
      }
    };
    window.addEventListener('beforeunload', persistLocalNow);
    document.addEventListener('visibilitychange', handleVisibility);

    return () => {
      window.clearTimeout(timer);
      window.removeEventListener('beforeunload', persistLocalNow);
      document.removeEventListener('visibilitychange', handleVisibility);
    };
  }, [project]);

  useEffect(() => {
    const interval = window.setInterval(() => {
      const current = projectRef.current;
      if (current.states.length <= 1 && current.transitions.length === 0) {
        return;
      }
      const signature = projectSnapshotSignature(current);
      if (signature === lastSnapshotSignatureRef.current) {
        return;
      }
      lastSnapshotSignatureRef.current = signature;
      void saveProjectSnapshot(current, 'Respaldo automático', 'auto').catch(() => {
        // Silencioso si IndexedDB no está disponible.
      });
    }, 120_000);

    return () => window.clearInterval(interval);
  }, []);

  const loadProject = useCallback(
    (next: LexoProject) => {
      userEditedRef.current = true;
      lastSnapshotSignatureRef.current = projectSnapshotSignature(next);
      store.resetProject(next);
      setSelection({ kind: 'none' });
      setTool('select');
      setInspectorTab('properties');
    },
    [store],
  );

  const switchToFamily = useCallback(
    (family: 'FA' | 'TM') => {
      const targetType: MachineType = family === 'TM' ? 'TM_SINGLE' : 'DFA';
      fileService.clearActiveHandle();
      loadProject(createProject(targetType, project.name));
      setDialog(null);
      setPendingFamily(null);
      notify(
        family === 'TM'
          ? 'Nuevo proyecto de Máquina de Turing listo.'
          : 'Nuevo proyecto de Autómata Finito listo.',
      );
      window.setTimeout(() => canvasRef.current?.fit(), 0);
    },
    [project.name, loadProject, notify],
  );

  const handleRequestMachineFamily = useCallback(
    (family: 'FA' | 'TM') => {
      const currentFamily: 'FA' | 'TM' = isTuring(project.machineType) ? 'TM' : 'FA';
      if (family === currentFamily) {
        return;
      }
      if (project.transitions.length === 0 && project.states.length <= 1) {
        switchToFamily(family);
      } else {
        setPendingFamily(family);
        setDialog('type');
      }
    },
    [project.machineType, project.transitions.length, project.states.length, switchToFamily],
  );

  const handleToggleFaStrict = useCallback(() => {
    const nextStrict = project.machineType !== 'DFA';
    commitProject((current) => setFaStrictMode(current, nextStrict));
    notify(
      nextStrict
        ? 'Modo estricto AFD activado.'
        : 'Modo flexible AFN activado (permite ε y múltiples aristas).',
    );
  }, [project.machineType, commitProject, notify]);

  const handleCreateState = useCallback(
    (x: number, y: number) => {
      let createdId = '';
      commitProject((current) => {
        const result = addState(current, x, y);
        createdId = result.stateId;
        return result.project;
      });
      if (createdId) {
        setSelection({ kind: 'state', id: createdId });
      }
    },
    [commitProject],
  );

  const handleCreateTransition = useCallback(
    (from: string, to: string) => {
      commitProject((current) => addTransition(current, from, to).project);
      setSelection({ kind: 'edge', from, to });
      setInspectorTab('properties');
    },
    [commitProject],
  );

  const handleMoveState = useCallback(
    (id: string, x: number, y: number, final: boolean) => {
      userEditedRef.current = true;
      if (final) {
        if (draggingRef.current) {
          store.endTransaction();
          draggingRef.current = false;
        }
        return;
      }

      if (!draggingRef.current) {
        store.beginTransaction();
        draggingRef.current = true;
      }
      store.update((current) => updateState(current, id, { x, y }));
    },
    [store],
  );

  const handleMoveStates = useCallback(
    (ids: string[], dx: number, dy: number, final: boolean) => {
      userEditedRef.current = true;
      if (final) {
        if (draggingRef.current) {
          store.endTransaction();
          draggingRef.current = false;
        }
        return;
      }

      if (!draggingRef.current) {
        store.beginTransaction();
        draggingRef.current = true;
      }
      store.update((current) =>
        moveStatesByDelta(
          current,
          ids,
          dx,
          dy,
          prefs.snapToGrid ? snapToGrid : undefined,
        ),
      );
    },
    [store, prefs.snapToGrid],
  );

  const handleUpdateEdgeCurve = useCallback(
    (from: string, to: string, curveOffset: number, final: boolean) => {
      userEditedRef.current = true;
      if (final) {
        if (draggingRef.current) {
          store.endTransaction();
          draggingRef.current = false;
        } else {
          store.commit((current) => ({
            ...touchProject(current),
            transitions: current.transitions.map((transition) =>
              transition.from === from && transition.to === to
                ? { ...transition, curveOffset }
                : transition,
            ),
          }));
        }
        return;
      }

      if (!draggingRef.current) {
        store.beginTransaction();
        draggingRef.current = true;
      }
      store.update((current) => ({
        ...touchProject(current),
        transitions: current.transitions.map((transition) =>
          transition.from === from && transition.to === to
            ? { ...transition, curveOffset }
            : transition,
        ),
      }));
    },
    [store],
  );

  const deleteSelection = useCallback(() => {
    if (selection.kind === 'state') {
      commitProject((current) => removeStates(current, [selection.id]));
    } else if (selection.kind === 'multi') {
      commitProject((current) => removeStates(current, selection.stateIds));
    } else if (selection.kind === 'edge' || selection.kind === 'edges') {
      const keys = new Set(selectedEdges(selection).map((edge) => `${edge.from}->${edge.to}`));
      commitProject((current) =>
        removeTransitions(
          current,
          current.transitions
            .filter((transition) => keys.has(`${transition.from}->${transition.to}`))
            .map((transition) => transition.id),
        ),
      );
    } else {
      return;
    }
    setSelection({ kind: 'none' });
  }, [selection, commitProject]);

  /**
   * Toda inversión pasa por aquí: aplica el cambio (con deshacer) y, si deja
   * transiciones en conflicto que antes no estaban, lo avisa con un toast.
   */
  const commitInversion = useCallback(
    (updater: (current: LexoProject) => LexoProject, nextSelection?: Selection) => {
      const before = projectRef.current;
      const after = updater(before);
      if (after === before) {
        notify(STRINGS.invertLoopsOnly);
        return;
      }
      commitProject(updater);
      if (nextSelection) {
        setSelection(nextSelection);
      }
      void Promise.all([validateProject(before), validateProject(after)])
        .then(([previous, next]) => {
          if (conflictCount(next) > conflictCount(previous)) {
            notify(STRINGS.invertNondeterministic, 'error');
          }
        })
        .catch(() => undefined);
    },
    [commitProject, notify],
  );

  const invertSelection = useCallback(() => {
    const edges = selectedEdges(selection);
    if (edges.length === 0) {
      return;
    }
    commitInversion((current) => invertEdgeGroups(current, edges), invertedSelection(selection));
  }, [selection, commitInversion]);

  const handleDeleteState = useCallback(
    (id: string) => {
      commitProject((current) => removeStates(current, [id]));
      setSelection({ kind: 'none' });
    },
    [commitProject],
  );

  const handleRename = useCallback(
    (name: string) => {
      commitProject((current) => touchProject({ ...current, name }));
    },
    [commitProject],
  );

  const handleOpenDiagnostics = useCallback(() => {
    setInspectorOpen(true);
    setInspectorTab('properties');
    setSelection({ kind: 'none' });
  }, []);

  const saveLexo = useCallback(async () => {
    try {
      const saved = await fileService.saveCurrentFile(
        projectFileName(project, 'lexo'),
        JSON.stringify(project, null, 2),
        'application/json',
      );
      if (saved) {
        notify('Proyecto guardado como .lexo.');
      }
    } catch (error) {
      notify(error instanceof Error ? error.message : 'No se pudo guardar el archivo.', 'error');
    }
  }, [project, notify]);

  const saveLexoAs = useCallback(async () => {
    try {
      const saved = await fileService.saveFile(
        projectFileName(project, 'lexo'),
        JSON.stringify(project, null, 2),
        'application/json',
      );
      if (saved) {
        notify('Proyecto guardado como .lexo.');
      }
    } catch (error) {
      notify(error instanceof Error ? error.message : 'No se pudo guardar el archivo.', 'error');
    }
  }, [project, notify]);

  const saveJflap = useCallback(async () => {
    try {
      const xml = await exportJflap(project);
      const saved = await fileService.saveFile(
        projectFileName(project, 'jff'),
        xml,
        'application/xml',
      );
      if (saved) {
        notify('Archivo .jff exportado.');
      }
    } catch (error) {
      notify(error instanceof Error ? error.message : 'No se pudo exportar a JFLAP.', 'error');
    }
  }, [project, notify]);

  const openLexo = useCallback(async () => {
    setOpening(true);
    try {
      const opened = await fileService.openFile('.lexo');
      if (!opened) {
        return;
      }
      const parsed: unknown = JSON.parse(opened.content);
      const next = normalizeProject(parsed);
      loadProject(next);
      notify(`Abierto: ${opened.name}`);
    } catch (error) {
      notify(
        error instanceof Error ? `No se pudo abrir el archivo: ${error.message}` : 'Archivo inválido.',
        'error',
      );
    } finally {
      setOpening(false);
    }
  }, [loadProject, notify]);

  const openJff = useCallback(async () => {
    setOpening(true);
    try {
      const opened = await fileService.openFile('.jff');
      if (!opened) {
        return;
      }
      const imported = await importJflap(opened.content);
      fileService.clearActiveHandle();
      loadProject({ ...imported, id: createId('project') });
      notify(`Importado desde JFLAP: ${opened.name}`);
    } catch (error) {
      notify(
        error instanceof Error ? `No se pudo importar: ${error.message}` : 'Archivo JFLAP inválido.',
        'error',
      );
    } finally {
      setOpening(false);
    }
  }, [loadProject, notify]);

  const openFileByContent = useCallback(
    async (name: string, content: string) => {
      setOpening(true);
      try {
        if (name.toLowerCase().endsWith('.jff')) {
          const imported = await importJflap(content);
          fileService.clearActiveHandle();
          loadProject({ ...imported, id: createId('project') });
          notify(`Importado desde JFLAP: ${name}`);
        } else {
          const parsed: unknown = JSON.parse(content);
          const next = normalizeProject(parsed);
          fileService.clearActiveHandle();
          loadProject(next);
          notify(`Abierto: ${name}`);
        }
      } catch (error) {
        notify(
          error instanceof Error ? `No se pudo abrir ${name}: ${error.message}` : 'Archivo inválido.',
          'error',
        );
      } finally {
        setOpening(false);
      }
    },
    [loadProject, notify],
  );

  useEffect(() => {
    if (!isTauriRuntime()) {
      return;
    }
    let cancelled = false;
    void (async () => {
      try {
        const { invoke } = await import('@tauri-apps/api/core');
        const launchFile = await invoke<{ name: string; content: string } | null>(
          'take_launch_file',
        );
        if (launchFile && !cancelled) {
          await openFileByContent(launchFile.name, launchFile.content);
        }
      } catch {
        // Apertura por argumento CLI opcional.
      }
    })();
    return () => {
      cancelled = true;
    };
  }, [openFileByContent]);

  const convertNfa = useCallback(
    async (complete = false) => {
      try {
        const sourceLabels = Object.fromEntries(
          project.states.map((state) => [state.id, state.label]),
        );
        const result = await convertNfaToDfa(project, complete);
        store.commit(() => result.dfa);
        setSelection({ kind: 'none' });
        setInspectorTab('properties');
        setTransformationReport({ kind: 'nfaToDfa', result, sourceLabels });
        notify(
          complete
            ? `AFD completo generado con ${result.dfa.states.length} estados.`
            : `AFD generado con ${result.dfa.states.length} estados.`,
        );
        window.setTimeout(() => canvasRef.current?.fit(), 0);
      } catch (error) {
        notify(error instanceof Error ? error.message : 'No se pudo convertir el AFN.', 'error');
      }
    },
    [project, store, notify],
  );

  const minimize = useCallback(async () => {
    try {
      const sourceLabels = Object.fromEntries(
        project.states.map((state) => [state.id, state.label]),
      );
      const result = await minimizeDfa(project);
      store.commit(() => result.minimized);
      setSelection({ kind: 'none' });
      setTransformationReport({ kind: 'minimize', result, sourceLabels });
      notify(
        `AFD minimizado: ${result.minimized.states.length} estados, ${result.removedUnreachable.length} inalcanzables eliminados.`,
      );
      window.setTimeout(() => canvasRef.current?.fit(), 0);
    } catch (error) {
      notify(error instanceof Error ? error.message : 'No se pudo minimizar el AFD.', 'error');
    }
  }, [project, store, notify]);

  const applyLayout = useCallback(
    (strategy: LayoutStrategy) => {
      store.commit((current) => layoutStates(current, strategy));
      notify(strategy === 'circular' ? 'Auto-layout circular aplicado.' : 'Auto-layout jerárquico aplicado.');
      window.setTimeout(() => canvasRef.current?.fit(), 0);
    },
    [store, notify],
  );

  // Avisos de validación ligados a estados concretos, para marcarlos en el lienzo.
  const stateIssues = useMemo(() => {
    const map = new Map<string, { message: string; error: boolean }>();
    const report = validation.report;
    if (!report) {
      return map;
    }
    const stateIds = new Set(project.states.map((state) => state.id));
    for (const issue of report.errors) {
      for (const id of issue.relatedIds ?? []) {
        if (stateIds.has(id)) map.set(id, { message: issue.message, error: true });
      }
    }
    for (const issue of report.warnings) {
      for (const id of issue.relatedIds ?? []) {
        if (stateIds.has(id) && !map.has(id)) map.set(id, { message: issue.message, error: false });
      }
    }
    return map;
  }, [validation.report, project.states]);

  const hasEdgeSelection = selectedEdges(selection).length > 0;
  const paletteDisabled = useMemo<ReadonlySet<CommandId>>(() => {
    const disabled = new Set<CommandId>(
      isTuring(project.machineType) ? TURING_DISABLED_COMMANDS : [],
    );
    if (!hasEdgeSelection) {
      disabled.add('invert-selection');
    }
    return disabled;
  }, [project.machineType, hasEdgeSelection]);

  const runCommand = (id: CommandId) => {
    const activeSim = isTuring(projectRef.current.machineType) ? tm : fa;
    switch (id) {
      case 'new-project':
        setDialog('new');
        break;
      case 'open':
        void openLexo();
        break;
      case 'save':
        void saveLexo();
        break;
      case 'save-as':
        void saveLexoAs();
        break;
      case 'export':
        setDialog('export');
        break;
      case 'undo':
        store.undo();
        setSelection({ kind: 'none' });
        break;
      case 'redo':
        store.redo();
        setSelection({ kind: 'none' });
        break;
      case 'fit':
        canvasRef.current?.fit();
        break;
      case 'run':
        void activeSim.fastRun();
        break;
      case 'layout-layered':
        applyLayout('layered');
        break;
      case 'layout-circular':
        applyLayout('circular');
        break;
      case 'convert-nfa':
        void convertNfa(false);
        break;
      case 'minimize':
        void minimize();
        break;
      case 'invert-selection':
        invertSelection();
        break;
      case 'toggle-inspector':
        setInspectorOpen((current) => !current);
        break;
      case 'tab-properties':
      case 'tab-delta':
      case 'tab-formal':
      case 'tab-batch':
        setInspectorOpen(true);
        setInspectorTab(id.slice(4) as InspectorTab);
        break;
      case 'toggle-theme':
        toggleTheme();
        break;
      case 'shortcuts':
        setDialog('shortcuts');
        break;
    }
  };

  useEffect(() => {
    const handleKeyDown = (event: KeyboardEvent) => {
      if ((event.ctrlKey || event.metaKey) && event.key.toLowerCase() === 'k') {
        // Paleta de comandos: funciona también con el foco en un campo de texto.
        event.preventDefault();
        if (transformationReport === null) {
          setDialog((current) => (current === 'palette' ? null : current === null ? 'palette' : current));
        }
        return;
      }

      if (dialog !== null || transformationReport !== null) {
        return;
      }

      const target = event.target as HTMLElement | null;
      if (
        target?.closest('input, textarea, select, [contenteditable="true"]') ||
        target?.isContentEditable
      ) {
        return;
      }

      const modifier = event.ctrlKey || event.metaKey;
      const key = event.key.toLowerCase();
      const activeSim = isTuring(projectRef.current.machineType) ? tm : fa;

      if (modifier && key === 'z') {
        event.preventDefault();
        if (event.shiftKey) {
          store.redo();
        } else {
          store.undo();
        }
        setSelection({ kind: 'none' });
        return;
      }

      if (modifier && key === 'y') {
        event.preventDefault();
        store.redo();
        setSelection({ kind: 'none' });
        return;
      }

      if (modifier && key === 's') {
        event.preventDefault();
        if (event.shiftKey) {
          void saveLexoAs();
        } else {
          void saveLexo();
        }
        return;
      }

      if (modifier && key === 'o') {
        event.preventDefault();
        void openLexo();
        return;
      }

      if (modifier && key === 'e') {
        event.preventDefault();
        setDialog('export');
        return;
      }

      if (modifier && key === 'b') {
        event.preventDefault();
        setInspectorOpen((current) => !current);
        return;
      }

      if (modifier && key === 'n') {
        event.preventDefault();
        setDialog('new');
        return;
      }

      if (modifier && event.key === '0') {
        event.preventDefault();
        canvasRef.current?.fit();
        return;
      }

      if (modifier && event.key === 'Enter') {
        event.preventDefault();
        void activeSim.fastRun();
        return;
      }

      if (modifier && key === 'c') {
        const selectedIds =
          selection.kind === 'state'
            ? [selection.id]
            : selection.kind === 'multi'
              ? selection.stateIds
              : [];
        if (selectedIds.length > 0) {
          event.preventDefault();
          const idSet = new Set(selectedIds);
          const current = projectRef.current;
          clipboardRef.current = {
            states: current.states.filter((s) => idSet.has(s.id)),
            transitions: current.transitions.filter(
              (t) => idSet.has(t.from) && idSet.has(t.to),
            ),
          };
          notify(
            selectedIds.length === 1
              ? 'Estado copiado (Ctrl+V para pegar).'
              : `${selectedIds.length} estados copiados (Ctrl+V para pegar).`,
          );
        }
        return;
      }

      if (modifier && key === 'v') {
        const clip = clipboardRef.current;
        if (clip && clip.states.length > 0) {
          event.preventDefault();
          let pastedIds: string[] = [];
          commitProject((current) => {
            const pasted = pasteSubgraph(current, clip.states, clip.transitions, 40, 40);
            pastedIds = pasted.stateIds;
            return pasted.project;
          });
          if (pastedIds.length > 1) {
            setSelection({ kind: 'multi', stateIds: pastedIds });
          } else if (pastedIds.length === 1 && pastedIds[0]) {
            setSelection({ kind: 'state', id: pastedIds[0] });
          }
        }
        return;
      }

      if (modifier && key === 'd') {
        const selectedIds =
          selection.kind === 'state'
            ? [selection.id]
            : selection.kind === 'multi'
              ? selection.stateIds
              : [];
        if (selectedIds.length > 0) {
          event.preventDefault();
          const idSet = new Set(selectedIds);
          let pastedIds: string[] = [];
          commitProject((current) => {
            const pasted = pasteSubgraph(
              current,
              current.states.filter((s) => idSet.has(s.id)),
              current.transitions.filter((t) => idSet.has(t.from) && idSet.has(t.to)),
              40,
              40,
            );
            pastedIds = pasted.stateIds;
            return pasted.project;
          });
          if (pastedIds.length > 1) {
            setSelection({ kind: 'multi', stateIds: pastedIds });
          } else if (pastedIds.length === 1 && pastedIds[0]) {
            setSelection({ kind: 'state', id: pastedIds[0] });
          }
        }
        return;
      }

      if (modifier) {
        return;
      }

      if (event.altKey) {
        if (event.key === '1') {
          event.preventDefault();
          setInspectorOpen(true);
          setInspectorTab('properties');
        } else if (event.key === '2') {
          event.preventDefault();
          setInspectorOpen(true);
          setInspectorTab('delta');
        } else if (event.key === '3') {
          event.preventDefault();
          setInspectorOpen(true);
          setInspectorTab('formal');
        } else if (event.key === '4') {
          event.preventDefault();
          setInspectorOpen(true);
          setInspectorTab('batch');
        }
        return;
      }

      if (event.shiftKey && event.code === 'Space') {
        event.preventDefault();
        activeSim.togglePlay();
        return;
      }

      if (event.key === 'ArrowRight') {
        event.preventDefault();
        void activeSim.stepForward();
      } else if (event.key === 'ArrowLeft') {
        event.preventDefault();
        void activeSim.stepBack();
      } else if (key === 'r') {
        event.preventDefault();
        void activeSim.reset();
      } else if (event.key === '+' || event.key === '=') {
        event.preventDefault();
        canvasRef.current?.zoomIn();
      } else if (event.key === '-') {
        event.preventDefault();
        canvasRef.current?.zoomOut();
      } else if (event.key === '1') {
        event.preventDefault();
        canvasRef.current?.fit();
      } else if (key === 'a' && selection.kind === 'state') {
        event.preventDefault();
        commitProject((current) => toggleAccepting(current, selection.id));
      } else if (key === 'i' && selection.kind === 'state') {
        event.preventDefault();
        commitProject((current) => markInitial(current, selection.id));
      } else if (key === 'v') {
        setTool('select');
      } else if (key === 's') {
        setTool('state');
      } else if (key === 't') {
        setTool('transition');
      } else if (key === 'x') {
        setTool('erase');
      } else if (event.key === 'Delete' || event.key === 'Backspace') {
        event.preventDefault();
        deleteSelection();
      } else if (event.key === '?') {
        event.preventDefault();
        setDialog((current) => (current === 'shortcuts' ? null : 'shortcuts'));
      } else if (event.key === 'Escape') {
        setTool('select');
        setSelection({ kind: 'none' });
      }
    };

    window.addEventListener('keydown', handleKeyDown);
    return () => window.removeEventListener('keydown', handleKeyDown);
  }, [
    dialog,
    transformationReport,
    store,
    commitProject,
    saveLexo,
    saveLexoAs,
    openLexo,
    deleteSelection,
    selection,
    fa,
    tm,
  ]);

  return (
    <div
      className="relative flex h-full flex-col overflow-hidden bg-[var(--bg-canvas)] text-[var(--text-primary)]"
      onDragOver={(event) => {
        if (event.dataTransfer.types.includes('Files')) {
          event.preventDefault();
          setDragFileOver(true);
        }
      }}
      onDragLeave={(event) => {
        if (event.currentTarget === event.target) {
          setDragFileOver(false);
        }
      }}
      onDrop={(event) => {
        event.preventDefault();
        setDragFileOver(false);
        const file = event.dataTransfer.files?.[0];
        if (!file) {
          return;
        }
        if (!/\.(lexo|jff|json|xml)$/i.test(file.name)) {
          notify('Formato no soportado. Suelta un archivo .lexo o .jff.', 'error');
          return;
        }
        void file.text().then((content) => openFileByContent(file.name, content));
      }}
    >
      {dragFileOver ? (
        <div className="pointer-events-none fixed inset-0 z-50 flex items-center justify-center bg-black/45">
          <div className="rounded-[var(--radius-lg)] border-2 border-dashed border-[var(--accent-selection)] bg-[var(--bg-surface)] px-6 py-4 text-ui font-medium text-[var(--text-primary)] shadow-[var(--shadow-panel)]">
            Suelta tu archivo <span className="mono">.lexo</span> o{' '}
            <span className="mono">.jff</span> para abrirlo
          </div>
        </div>
      ) : null}
      <TopBar
        project={project}
        canUndo={store.canUndo}
        canRedo={store.canRedo}
        theme={theme}
        validation={validation.report}
        validationError={validation.error}
        inspectorOpen={inspectorOpen}
        examples={examples}
        onRename={handleRename}
        onUndo={() => {
          store.undo();
          setSelection({ kind: 'none' });
        }}
        onRedo={() => {
          store.redo();
          setSelection({ kind: 'none' });
        }}
        onToggleTheme={toggleTheme}
        onToggleInspector={() => {
          setInspectorOpen((current) => !current);
          setInspectorTab('properties');
        }}
        onOpenDrive={() => setDialog('drive')}
        onOpenPrefs={() => setDialog('prefs')}
        onOpenHistory={() => setDialog('history')}
        onOpenShortcuts={() => setDialog('shortcuts')}
        onOpenDiagnostics={handleOpenDiagnostics}
        onNew={() => setDialog('new')}
        onOpenLexo={() => void openLexo()}
        onOpenJff={() => void openJff()}
        onSaveLexo={saveLexo}
        onSaveLexoAs={() => void saveLexoAs()}
        onExportJff={() => void saveJflap()}
        onOpenExport={() => setDialog('export')}
        onLoadExample={(entry) => {
          fileService.clearActiveHandle();
          loadProject({ ...entry.project, id: createId('project') });
          notify(`Ejemplo cargado: ${entry.project.name}`);
        }}
        onRequestMachineFamily={handleRequestMachineFamily}
        onToggleFaStrict={handleToggleFaStrict}
        onConvertNfa={() => void convertNfa(false)}
        onConvertNfaComplete={() => void convertNfa(true)}
        onMinimizeDfa={() => void minimize()}
        onLayout={applyLayout}
      />

      <div className="relative flex min-h-0 flex-1">
        <div className="flex min-w-0 flex-1 flex-col">
          {prefs.simPosition === 'top' ? (
            <SimulationBar
              project={project}
              fa={fa}
              tm={tm}
              position="top"
              collapsed={prefs.simCollapsed}
              onToggleCollapse={() => updatePrefs({ simCollapsed: !prefs.simCollapsed })}
            />
          ) : null}

          <div className="relative min-h-0 flex-1">
            <GraphCanvas
              ref={canvasRef}
              project={project}
              tool={tool}
              selection={selection}
              stateIssues={stateIssues}
              activeStateIds={fa.activeStateIds.concat(
                tm.snapshot ? [tm.snapshot.currentStateId] : [],
              )}
              firedTransitionIds={fa.firedTransitionIds.concat(
                tm.firedTransitionId ? [tm.firedTransitionId] : [],
              )}
              showGrid={prefs.showGrid}
              snapEnabled={prefs.snapToGrid}
              showNotes={prefs.showNotes}
              onSelect={setSelection}
              onCreateState={handleCreateState}
              onCreateTransition={handleCreateTransition}
              onMoveState={handleMoveState}
              onMoveStates={handleMoveStates}
              onDeleteState={handleDeleteState}
              onRenameState={(id, label) => {
                commitProject((current) => updateState(current, id, { label }));
              }}
              onMarkInitialState={(id) => {
                commitProject((current) => markInitial(current, id));
              }}
              onToggleAcceptingState={(id) => {
                commitProject((current) => toggleAccepting(current, id));
              }}
              onEditEdge={(from, to) => {
                setSelection({ kind: 'edge', from, to });
                setInspectorTab('properties');
                setInspectorOpen(true);
              }}
              onInvertEdge={(from, to) => {
                commitInversion(
                  (current) => invertEdgeGroup(current, from, to),
                  { kind: 'edge', from: to, to: from },
                );
              }}
              onUpdateEdgeCurve={handleUpdateEdgeCurve}
              onReassignEdge={(from, to, nextFrom, nextTo) => {
                commitProject((current) => reassignEdgeGroup(current, from, to, nextFrom, nextTo));
                setSelection({ kind: 'edge', from: nextFrom, to: nextTo });
              }}
              onUpdateEdgeComment={(from, to, comment) => {
                commitProject((current) => updateEdgeGroupComment(current, from, to, comment));
              }}
              onDeleteEdge={(from, to) => {
                commitProject((current) =>
                  removeTransitions(
                    current,
                    current.transitions
                      .filter((transition) => transition.from === from && transition.to === to)
                      .map((transition) => transition.id),
                  ),
                );
                setSelection({ kind: 'none' });
              }}
            />

            <Dock
              tool={tool}
              position={prefs.dockPosition}
              onToolChange={setTool}
              onZoomIn={() => canvasRef.current?.zoomIn()}
              onZoomOut={() => canvasRef.current?.zoomOut()}
              onFit={() => canvasRef.current?.fit()}
            />
          </div>

          {prefs.simPosition === 'bottom' ? (
            <SimulationBar
              project={project}
              fa={fa}
              tm={tm}
              position="bottom"
              collapsed={prefs.simCollapsed}
              onToggleCollapse={() => updatePrefs({ simCollapsed: !prefs.simCollapsed })}
            />
          ) : null}
        </div>

        {inspectorOpen ? (
          <>
            <div
              className="absolute inset-0 z-10 bg-black/25 lg:hidden"
              onClick={() => setInspectorOpen(false)}
              role="presentation"
            />
            <div className="fixed inset-x-0 bottom-0 z-20 flex max-h-[58vh] overflow-hidden rounded-t-[var(--radius-lg)] border-t border-[var(--border-subtle)] bg-[var(--bg-surface)] shadow-[var(--shadow-panel)] lg:static lg:z-auto lg:max-h-none lg:rounded-none lg:border-t-0 lg:shadow-none">
              <Inspector
                project={project}
                selection={selection}
                report={validation.report}
                validationError={validation.error}
                tab={inspectorTab}
                width={prefs.inspectorWidth}
                onResizeWidth={(inspectorWidth) => updatePrefs({ inspectorWidth })}
                onTabChange={setInspectorTab}
                onCommit={commitProject}
                onInvert={commitInversion}
                onCommitCoalesced={(key, updater) => {
                  userEditedRef.current = true;
                  store.commitCoalesced(key, updater);
                }}
                onSelect={setSelection}
                onFocusState={(stateId) => canvasRef.current?.centerOnState(stateId)}
                onClose={() => setInspectorOpen(false)}
              />
            </div>
          </>
        ) : null}
      </div>

      {dialog === 'new' ? (
        <NewProjectDialog
          recentProjects={recentProjects}
          onOpenRecent={(recent) => {
            fileService.clearActiveHandle();
            loadProject(normalizeProject(recent));
            setDialog(null);
            notify(`Proyecto restaurado: ${recent.name}`);
          }}
          onDeleteRecent={(id) => {
            void deleteProjectLocal(id)
              .then(() => listRecentProjects(8))
              .then(setRecentProjects);
          }}
          onClose={() => setDialog(null)}
          onCreate={(machineType, name) => {
            fileService.clearActiveHandle();
            loadProject(createProject(machineType, name));
            setDialog(null);
            notify('Proyecto creado.');
          }}
        />
      ) : null}

      {dialog === 'export' ? (
        <ExportDialog
          project={project}
          selection={selection}
          onClose={() => setDialog(null)}
          onNotify={notify}
        />
      ) : null}

      {dialog === 'drive' ? (
        <DriveSyncDialog
          project={project}
          onLoadProject={(next) => {
            fileService.clearActiveHandle();
            loadProject(next);
          }}
          onClose={() => setDialog(null)}
          onNotify={notify}
        />
      ) : null}

      {dialog === 'prefs' ? (
        <PreferencesDialog
          theme={theme}
          onSetTheme={setTheme}
          prefs={prefs}
          onUpdatePrefs={updatePrefs}
          onResetPrefs={resetPrefs}
          onClose={() => setDialog(null)}
        />
      ) : null}

      {dialog === 'history' ? (
        <VersionHistoryDialog
          project={project}
          onRestore={(snapshotProject, label) => {
            store.commit(() => normalizeProject(snapshotProject));
            setSelection({ kind: 'none' });
            notify(`Versión restaurada: ${label}`);
            window.setTimeout(() => canvasRef.current?.fit(), 0);
          }}
          onClose={() => setDialog(null)}
          onNotify={notify}
        />
      ) : null}

      {dialog === 'palette' ? (
        <CommandPalette
          onClose={() => setDialog(null)}
          onRun={runCommand}
          disabled={paletteDisabled}
        />
      ) : null}

      {dialog === 'shortcuts' ? (
        <ShortcutsDialog onClose={() => setDialog(null)} />
      ) : null}

      {transformationReport ? (
        <TransformationDialog
          report={transformationReport}
          onUndo={() => {
            store.undo();
            window.setTimeout(() => canvasRef.current?.fit(), 0);
          }}
          onClose={() => setTransformationReport(null)}
        />
      ) : null}

      {dialog === 'type' && pendingFamily ? (
        <Modal
          title={
            pendingFamily === 'TM'
              ? 'Cambiar a Máquina de Turing (MT)'
              : 'Cambiar a Autómata Finito (AF)'
          }
          subtitle="Autómata Finito y Máquina de Turing son modelos distintos y no comparten reglas."
          onClose={() => {
            setDialog(null);
            setPendingFamily(null);
          }}
          footer={
            <>
              <SecondaryButton
                onClick={() => {
                  setDialog(null);
                  setPendingFamily(null);
                }}
              >
                Cancelar
              </SecondaryButton>
              <PrimaryButton onClick={() => switchToFamily(pendingFamily)}>
                Crear proyecto nuevo
              </PrimaryButton>
            </>
          }
        >
          <p className="text-meta leading-relaxed text-[var(--text-secondary)]">
            Se abrirá un proyecto limpio de{' '}
            <span className="font-semibold text-[var(--text-primary)]">
              {pendingFamily === 'TM' ? 'Máquina de Turing' : 'Autómata Finito'}
            </span>{' '}
            con estado inicial <span className="mono text-[var(--text-primary)]">q0</span>. Tu proyecto
            actual queda guardado automáticamente en <span className="font-medium">Recientes</span>.
          </p>
        </Modal>
      ) : null}

      {toast ? (
        <div
          className={`fixed top-14 right-4 z-50 flex max-w-sm items-start gap-2 rounded-[var(--radius-md)] border px-3 py-2 text-meta shadow-[var(--shadow-float)] ${
            toast.tone === 'error'
              ? 'border-[var(--accent-reject)]/40 bg-[var(--bg-surface)] text-[var(--accent-reject)]'
              : 'border-[var(--border-subtle)] bg-[var(--bg-surface)] text-[var(--text-primary)]'
          }`}
          role={toast.tone === 'error' ? 'alert' : 'status'}
        >
          {toast.tone === 'error' ? (
            <AlertTriangle aria-hidden="true" className="mt-0.5 h-3.5 w-3.5 shrink-0" />
          ) : (
            <CheckCircle2 aria-hidden="true" className="mt-0.5 h-3.5 w-3.5 shrink-0 text-[var(--accent-accept)]" />
          )}
          <span className="flex-1">{toast.message}</span>
          <button
            type="button"
            onClick={() => setToast(null)}
            aria-label="Cerrar aviso"
            className="rounded p-0.5 text-[var(--text-muted)] hover:text-[var(--text-primary)]"
          >
            <X aria-hidden="true" className="h-3 w-3" />
          </button>
        </div>
      ) : null}

      {opening ? (
        <div className="pointer-events-none fixed inset-0 z-40 flex items-center justify-center bg-black/20">
          <span className="rounded-[var(--radius-md)] border border-[var(--border-subtle)] bg-[var(--bg-surface)] px-3 py-2 text-meta text-[var(--text-secondary)]">
            Procesando archivo…
          </span>
        </div>
      ) : null}
    </div>
  );
}
