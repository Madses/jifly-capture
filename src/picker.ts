// Area picker: a see-through window over the whole screen. Drag a box, then Record.
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { bigEnough, boxBetween, type Box, type Point, toScreenPixels } from "./area";

const el = <T extends HTMLElement>(id: string) => document.getElementById(id) as T;
const boxEl = el<HTMLDivElement>("box");
const hint = el<HTMLDivElement>("hint");
const actions = el<HTMLDivElement>("actions");
const size = el<HTMLSpanElement>("size");

let start: Point | null = null;
let box: Box | null = null;

function screen() {
  return { width: window.innerWidth, height: window.innerHeight };
}

function draw(b: Box | null) {
  document.body.classList.toggle("has-box", !!b);
  boxEl.hidden = !b;
  if (!b) return;
  Object.assign(boxEl.style, {
    left: `${b.x}px`,
    top: `${b.y}px`,
    width: `${b.width}px`,
    height: `${b.height}px`,
  });
  const px = toScreenPixels(b, window.devicePixelRatio);
  size.textContent = `${px.width} × ${px.height}`;
}

function placeActions(b: Box) {
  actions.hidden = false;
  const { width, height } = actions.getBoundingClientRect();
  const below = b.y + b.height + 10;
  const top = below + height < window.innerHeight ? below : Math.max(b.y - height - 10, 10);
  const left = Math.min(Math.max(b.x + b.width - width, 10), window.innerWidth - width - 10);
  Object.assign(actions.style, { left: `${left}px`, top: `${top}px` });
}

function reset() {
  start = null;
  box = null;
  draw(null);
  actions.hidden = true;
  hint.hidden = false;
}

window.addEventListener("pointerdown", (e) => {
  if (document.body.classList.contains("recording")) return;
  if (e.button !== 0 || actions.contains(e.target as Node)) return;
  start = { x: e.clientX, y: e.clientY };
  box = null;
  actions.hidden = true;
  hint.hidden = true;
});

window.addEventListener("pointermove", (e) => {
  if (!start) return;
  box = boxBetween(start, { x: e.clientX, y: e.clientY }, screen());
  draw(box);
});

window.addEventListener("pointerup", () => {
  if (!start) return;
  start = null;
  if (box && bigEnough(box)) placeActions(box);
  else reset();
});

async function record() {
  if (!box) return;
  const area = toScreenPixels(box, window.devicePixelRatio);
  // While recording, only the area and the greyed-out rest stay on screen.
  document.body.classList.add("recording");
  try {
    await invoke("start_recording", { area });
  } catch (e) {
    document.body.classList.remove("recording");
    reset();
    hint.textContent = String(e);
  }
}

window.addEventListener("keydown", (e) => {
  if (document.body.classList.contains("recording")) return;
  if (e.key === "Escape") {
    reset();
    void invoke("cancel_pick");
  } else if (e.key === "Enter") void record();
});

el<HTMLButtonElement>("record").addEventListener("click", () => void record());
el<HTMLButtonElement>("redo").addEventListener("click", reset);

// Every time the picker opens, start fresh.
void listen("pick", () => {
  document.body.classList.remove("recording");
  hint.textContent = "Drag to choose an area · Esc to cancel";
  reset();
});
