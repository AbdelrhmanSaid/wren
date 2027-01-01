import { listen } from "@tauri-apps/api/event";
import type { Phase, Update } from "./backend";
import "./pill.css";
import { Waves } from "./waves";

const pill = document.getElementById("pill")!;
const message = document.getElementById("message")!;
let level = 0;
/** Said while listening goes on, until there is sound. */
let silent = false;
const waves = new Waves(document.getElementById("waves") as HTMLCanvasElement, () => level);

function show(state: "hidden" | "waves" | "message") {
  pill.dataset.show = state;
  if (state !== "waves") waves.stop();
}

show("hidden");

listen<Phase>("dictation", ({ payload }) => {
  silent = false;
  if (payload.phase === "idle" || payload.origin === "window") return show("hidden");
  switch (payload.phase) {
    case "listening":
      level = 0;
      waves.mode = "listening";
      waves.start();
      return show("waves");
    case "finishing":
      waves.mode = "finishing";
      if (pill.dataset.show === "waves") return;
      waves.start();
      return show("waves");
    case "message":
      message.textContent = payload.text;
      return show("message");
  }
});

listen<Update>("recording", ({ payload }) => {
  if (payload.type === "level") {
    level = payload.value;
    if (silent && level > 0) {
      silent = false;
      waves.start();
      show("waves");
    }
  }
  // Without the waves, the dictation is in Wren's own window, which has its own warning.
  if (payload.type === "silent" && pill.dataset.show === "waves") {
    silent = true;
    message.textContent = "No sound yet. Is the right microphone on?";
    show("message");
  }
});
