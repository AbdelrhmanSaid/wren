import { computed, signal } from "@preact/signals";
import { listen } from "@tauri-apps/api/event";
import { backend, type History, type Language, type Pack, type Phase, type Snapshot, type Update } from "./backend";

export type Page = "home" | "dictionary" | "languages" | "settings";

export const page = signal<Page>("home");
export const snapshot = signal<Snapshot | null>(null);
export const history = signal<History>({ notes: [], words: 0, seconds: 0 });
export const phase = signal<Phase>({ phase: "idle" });
export const spoken = signal({ settled: "", live: "" });
/** Loudness of the last moment. Read by the waves on every frame, so it is not a signal. */
export const sound = { level: 0 };
/** Something that went wrong, shown until it is closed. */
export const problem = signal<string | null>(null);

export interface Choice {
  language: Language;
  pack: Pack;
}

export const choices = computed<Choice[]>(() =>
  (snapshot.value?.packs ?? []).flatMap((pack) => pack.languages.map((language) => ({ language, pack }))),
);

export const chosen = computed<Choice | null>(
  () => choices.value.find((c) => c.language.code === snapshot.value?.settings.language) ?? null,
);

/** The languages that can be dictated in right now. */
export const installed = computed(() => choices.value.filter((c) => c.pack.installed));

/** Runs something the user asked for, and says so if it did not work. */
export async function attempt(work: () => Promise<unknown>): Promise<boolean> {
  problem.value = null;
  try {
    await work();
    return true;
  } catch (e) {
    problem.value = String(e);
    return false;
  }
}

export async function refresh() {
  try {
    const [now, notes] = await Promise.all([backend.snapshot(), backend.history()]);
    snapshot.value = now;
    history.value = notes;
  } catch (e) {
    problem.value = String(e);
  }
}

/** Downloads languages side by side, and starts using the first if there is nothing else to use. */
export function download(...wanted: Choice[]) {
  return attempt(async () => {
    if (!chosen.value?.pack.installed) await backend.setLanguage(wanted[0].language.code);
    const packs = new Set(wanted.filter((c) => !c.pack.installed).map((c) => c.pack.id));
    await Promise.all([...packs].map(backend.download));
  });
}

export async function connect() {
  await Promise.all([
    listen("changed", refresh),
    listen("needs-language", () => (page.value = "languages")),
    listen<{ id: string; received: number }>("progress", ({ payload }) => {
      const now = snapshot.value;
      if (!now) return;
      const packs = now.packs.map((p) =>
        p.id === payload.id && p.received !== null ? { ...p, received: payload.received } : p,
      );
      snapshot.value = { ...now, packs };
    }),
    listen<Phase>("dictation", ({ payload }) => {
      if (payload.phase === "listening") {
        spoken.value = { settled: "", live: "" };
        problem.value = null;
      }
      if (payload.phase === "message" && payload.origin === "window") problem.value = payload.text;
      sound.level = 0;
      phase.value = payload;
    }),
    listen<Update>("recording", ({ payload }) => {
      if (payload.type === "level") sound.level = payload.value;
      if (payload.type === "text") spoken.value = payload;
      if (payload.type === "silent") {
        problem.value = "No sound is reaching Wren. Check that the right microphone is chosen and not muted.";
      }
    }),
    listen<string>("insert", ({ payload }) => insert(payload)),
  ]);
  // Permissions are changed elsewhere, so look again whenever the user comes back.
  window.addEventListener("focus", refresh);
  await refresh();
}

function insert(text: string) {
  const field = document.activeElement;
  if (!(field instanceof HTMLTextAreaElement || field instanceof HTMLInputElement)) return;
  field.setRangeText(text, field.selectionStart ?? 0, field.selectionEnd ?? 0, "end");
  field.dispatchEvent(new Event("input", { bubbles: true }));
}
