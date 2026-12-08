// The chosen area: from a drag in the picker (CSS pixels) to screen pixels the recorder can use.

export type Point = { x: number; y: number };
export type Box = { x: number; y: number; width: number; height: number };

/** Smallest area worth recording, in CSS pixels. */
export const MIN_SIDE = 16;
/** Longest recording, like the editor's own limit for clips. */
export const MAX_SECONDS = 20;

/** The box between two drag points, kept inside the screen. */
export function boxBetween(a: Point, b: Point, screen: { width: number; height: number }): Box {
  const clampX = (v: number) => Math.min(Math.max(v, 0), screen.width);
  const clampY = (v: number) => Math.min(Math.max(v, 0), screen.height);
  const x1 = clampX(Math.min(a.x, b.x));
  const y1 = clampY(Math.min(a.y, b.y));
  const x2 = clampX(Math.max(a.x, b.x));
  const y2 = clampY(Math.max(a.y, b.y));
  return { x: x1, y: y1, width: x2 - x1, height: y2 - y1 };
}

export function bigEnough(box: Box): boolean {
  return box.width >= MIN_SIDE && box.height >= MIN_SIDE;
}

/** Screen pixels for the recorder. Video needs even sides, so odd ones lose a pixel. */
export function toScreenPixels(box: Box, scale: number): Box {
  const x = Math.round(box.x * scale);
  const y = Math.round(box.y * scale);
  const even = (v: number) => Math.max(2, Math.floor(v / 2) * 2);
  return {
    x,
    y,
    width: even(Math.round(box.width * scale)),
    height: even(Math.round(box.height * scale)),
  };
}

/** "0:07" */
export function clock(seconds: number): string {
  const s = Math.max(0, Math.floor(seconds));
  return `${Math.floor(s / 60)}:${String(s % 60).padStart(2, "0")}`;
}
