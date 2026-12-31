import { ref } from 'vue';

export interface SplitterOptions {
  axis: 'x' | 'y';
  min: number;
  max: number;
  initial?: number;
  reverse?: boolean;
  onResize: (value: number) => void;
}

/**
 * Smooth pointer-capture splitter helper with cursor locking.
 */
export function useSplitter(opts: SplitterOptions) {
  const isDragging = ref(false);

  function startDrag(event: PointerEvent, currentSize: number) {
    event.preventDefault();
    const startPos = opts.axis === 'x' ? event.clientX : event.clientY;
    isDragging.value = true;

    const prevCursor = document.body.style.cursor;
    const prevSelect = document.body.style.userSelect;
    document.body.style.cursor = opts.axis === 'x' ? 'col-resize' : 'row-resize';
    document.body.style.userSelect = 'none';

    const onMove = (e: PointerEvent) => {
      const pos = opts.axis === 'x' ? e.clientX : e.clientY;
      const delta = opts.reverse ? startPos - pos : pos - startPos;
      const clamped = Math.min(opts.max, Math.max(opts.min, Math.round(currentSize + delta)));
      opts.onResize(clamped);
    };

    const onUp = () => {
      isDragging.value = false;
      document.body.style.cursor = prevCursor;
      document.body.style.userSelect = prevSelect;
      window.removeEventListener('pointermove', onMove);
      window.removeEventListener('pointerup', onUp);
      window.removeEventListener('pointercancel', onUp);
    };

    window.addEventListener('pointermove', onMove);
    window.addEventListener('pointerup', onUp);
    window.addEventListener('pointercancel', onUp);
  }

  return {
    isDragging,
    startDrag,
  };
}
