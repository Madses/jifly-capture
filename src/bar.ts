// Record bar: time, Stop, then "Opening in Jifly…". Stops by itself at the limit.
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { getCurrentWindow } from "@tauri-apps/api/window";
import { clock, MAX_SECONDS } from "./area";

const el = <T extends HTMLElement>(id: string) => document.getElementById(id) as T;
const status = el<HTMLSpanElement>("status");
const stopButton = el<HTMLButtonElement>("stop");
const closeButton = el<HTMLButtonElement>("close");

let started = 0;
let timer = 0;
let stopping = false;

function tick() {
  const seconds = (performance.now() - started) / 1000;
  status.textContent = `${clock(seconds)} / ${clock(MAX_SECONDS)}`;
  if (seconds >= MAX_SECONDS) void stop();
}

async function stop() {
  if (stopping) return;
  stopping = true;
  window.clearInterval(timer);
  stopButton.hidden = true;
  document.body.classList.add("done");
  status.textContent = "Opening in Jifly…";
  try {
    await invoke("stop_recording");
  } catch (e) {
    status.textContent = String(e);
    closeButton.hidden = false;
  }
}

stopButton.addEventListener("click", () => void stop());
closeButton.addEventListener("click", () => void getCurrentWindow().hide());

void listen("recording-started", () => {
  stopping = false;
  started = performance.now();
  document.body.classList.remove("done");
  stopButton.hidden = false;
  closeButton.hidden = true;
  window.clearInterval(timer);
  timer = window.setInterval(tick, 250);
  tick();
});
