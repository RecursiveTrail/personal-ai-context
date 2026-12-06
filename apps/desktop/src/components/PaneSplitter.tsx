import { useEffect, useRef, type PointerEvent as ReactPointerEvent } from "react";

type PaneSplitterProps = {
  orientation?: "vertical";
  onDrag: (deltaPx: number) => void;
  "aria-label": string;
};

/** Thin drag handle between horizontal workspace panes. */
export function PaneSplitter({
  orientation = "vertical",
  onDrag,
  "aria-label": ariaLabel,
}: PaneSplitterProps) {
  const onDragRef = useRef(onDrag);
  onDragRef.current = onDrag;
  const lastX = useRef(0);
  const dragging = useRef(false);

  useEffect(() => {
    const onMove = (event: PointerEvent) => {
      if (!dragging.current) return;
      const dx = event.clientX - lastX.current;
      lastX.current = event.clientX;
      if (dx !== 0) onDragRef.current(dx);
    };
    const onUp = () => {
      if (!dragging.current) return;
      dragging.current = false;
      window.dispatchEvent(new Event("resize"));
    };
    window.addEventListener("pointermove", onMove);
    window.addEventListener("pointerup", onUp);
    return () => {
      window.removeEventListener("pointermove", onMove);
      window.removeEventListener("pointerup", onUp);
    };
  }, []);

  const onPointerDown = (event: ReactPointerEvent<HTMLDivElement>) => {
    dragging.current = true;
    lastX.current = event.clientX;
    event.currentTarget.setPointerCapture?.(event.pointerId);
  };

  return (
    <div
      className="paneSplitter"
      role="separator"
      aria-orientation={orientation}
      aria-label={ariaLabel}
      tabIndex={0}
      onPointerDown={onPointerDown}
    />
  );
}
