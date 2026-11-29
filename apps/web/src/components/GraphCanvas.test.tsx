import { fireEvent, render } from '@testing-library/react';
import { beforeAll, describe, expect, it, vi } from 'vitest';
import { GraphCanvas } from './GraphCanvas';
import { addState, addTransition, createProject } from '../model/project';
import type { LexoProject } from '../engine/types';
import type { Selection } from '../uiTypes';

// jsdom no trae PointerEvent ni captura de puntero.
beforeAll(() => {
  if (typeof window.PointerEvent === 'undefined') {
    class PointerEventPolyfill extends MouseEvent {
      pointerId: number;
      pointerType: string;
      constructor(type: string, init: PointerEventInit = {}) {
        super(type, init);
        this.pointerId = init.pointerId ?? 1;
        this.pointerType = init.pointerType ?? 'mouse';
      }
    }
    // @ts-expect-error polyfill de prueba
    window.PointerEvent = PointerEventPolyfill;
  }
  Element.prototype.setPointerCapture = () => {};
  Element.prototype.releasePointerCapture = () => {};
});

function twoStates(): { project: LexoProject; from: string; to: string } {
  let project = createProject('DFA');
  const from = project.states[0]!.id;
  project = { ...project, states: project.states.map((s) => ({ ...s, x: 0, y: 0 })) };
  const added = addState(project, 200, 0);
  project = added.project;
  project = addTransition(project, from, added.stateId).project;
  return { project, from, to: added.stateId };
}

function setup(selection: Selection = { kind: 'none' }) {
  const { project, from, to } = twoStates();
  const handlers = {
    onSelect: vi.fn(),
    onCreateState: vi.fn(),
    onCreateTransition: vi.fn(),
    onMoveState: vi.fn(),
    onDeleteState: vi.fn(),
    onEditEdge: vi.fn(),
    onUpdateEdgeCurve: vi.fn(),
  };
  const view = render(
    <GraphCanvas
      project={project}
      tool="select"
      selection={selection}
      activeStateIds={[]}
      firedTransitionIds={[]}
      {...handlers}
    />,
  );
  const svg = view.container.querySelector('svg[aria-label="Lienzo del autómata"]') as SVGSVGElement;
  const camera = () => svg.querySelector('g')?.getAttribute('transform');
  const edgeHit = view.container.querySelector('path[stroke="transparent"]') as SVGPathElement;
  return { ...handlers, view, svg, camera, edgeHit, from, to };
}

const mouse = (extra: PointerEventInit) => ({ pointerId: 1, pointerType: 'mouse', ...extra });

describe('GraphCanvas: precedencia de gestos', () => {
  it('arrastrar sobre una arista mueve el lienzo y no la curva ni la selecciona', () => {
    const t = setup();
    const before = t.camera();
    fireEvent.pointerDown(t.edgeHit, mouse({ button: 0, buttons: 1, clientX: 100, clientY: 100 }));
    fireEvent.pointerMove(t.svg, mouse({ buttons: 1, clientX: 160, clientY: 100 }));
    fireEvent.pointerUp(t.svg, mouse({ button: 0, buttons: 0, clientX: 160, clientY: 100 }));
    expect(t.camera()).not.toBe(before);
    expect(t.onUpdateEdgeCurve).not.toHaveBeenCalled();
    expect(t.onSelect).not.toHaveBeenCalled();
  });

  it('un clic sin arrastre sobre la arista la selecciona', () => {
    const t = setup();
    fireEvent.pointerDown(t.edgeHit, mouse({ button: 0, buttons: 1, clientX: 100, clientY: 100 }));
    fireEvent.pointerUp(t.svg, mouse({ button: 0, buttons: 0, clientX: 100, clientY: 100 }));
    expect(t.onSelect).toHaveBeenCalledWith({ kind: 'edge', from: t.from, to: t.to });
  });

  it('un pointerup perdido no deja el control de curvatura agarrado', () => {
    const { project, from, to } = twoStates();
    const t = setup({ kind: 'edge', from, to });
    expect(project.transitions).toHaveLength(1);
    const handle = t.view.container.querySelector('[data-curve-handle]') as SVGCircleElement;
    fireEvent.pointerDown(handle, mouse({ button: 0, buttons: 1, clientX: 100, clientY: 0 }));
    // Se suelta fuera de la ventana: llega un movimiento sin botones.
    fireEvent.pointerMove(t.svg, mouse({ buttons: 0, clientX: 100, clientY: 60 }));
    t.onUpdateEdgeCurve.mockClear();
    // Pan posterior desde el fondo: debe mover la cámara, no curvar.
    const before = t.camera();
    const background = t.svg.querySelector('rect') as SVGRectElement;
    fireEvent.pointerDown(background, mouse({ button: 0, buttons: 1, clientX: 300, clientY: 300 }));
    fireEvent.pointerMove(t.svg, mouse({ buttons: 1, clientX: 340, clientY: 300 }));
    fireEvent.pointerUp(t.svg, mouse({ button: 0, buttons: 0, clientX: 340, clientY: 300 }));
    expect(t.onUpdateEdgeCurve).not.toHaveBeenCalled();
    expect(t.camera()).not.toBe(before);
  });

  it('el botón central sobre el control o un estado mueve el lienzo', () => {
    const { from, to } = twoStates();
    const t = setup({ kind: 'edge', from, to });
    const handle = t.view.container.querySelector('[data-curve-handle]') as SVGCircleElement;
    const before = t.camera();
    fireEvent.pointerDown(handle, mouse({ button: 1, buttons: 4, clientX: 100, clientY: 0 }));
    fireEvent.pointerMove(t.svg, mouse({ buttons: 4, clientX: 140, clientY: 0 }));
    fireEvent.pointerUp(t.svg, mouse({ button: 1, buttons: 0, clientX: 140, clientY: 0 }));
    expect(t.onUpdateEdgeCurve).not.toHaveBeenCalled();
    expect(t.onMoveState).not.toHaveBeenCalled();
    expect(t.camera()).not.toBe(before);
  });

  it('arrastrar el control de curvatura curva la arista', () => {
    const { from, to } = twoStates();
    const t = setup({ kind: 'edge', from, to });
    const handle = t.view.container.querySelector('[data-curve-handle]') as SVGCircleElement;
    fireEvent.pointerDown(handle, mouse({ button: 0, buttons: 1, clientX: 100, clientY: 0 }));
    fireEvent.pointerMove(t.svg, mouse({ buttons: 1, clientX: 100, clientY: 60 }));
    fireEvent.pointerUp(t.svg, mouse({ button: 0, buttons: 0, clientX: 100, clientY: 60 }));
    expect(t.onUpdateEdgeCurve).toHaveBeenCalledWith(from, to, expect.any(Number), false);
    expect(t.onUpdateEdgeCurve).toHaveBeenLastCalledWith(from, to, expect.any(Number), true);
  });
});
