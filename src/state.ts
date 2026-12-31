import { computed, signal } from "@preact/signals";
import { listen } from "@tauri-apps/api/event";
import { backend, type History, type Language, type Pack, type Phase, type Snapshot, type Update } from "./backend";

export type Page = "home" | "dictionary" | "languages" | "settings";

export const page = signal<Page>("home");
export const snapshot = signal<Snapshot | null>(null);
export const history = signal<History>({ notes: [], words: 0, seconds: 0 });
export const phase = signal<Phase>({ phase: "idle" });
export const spoken = signal({ settled: "", live: "" });
/** The language detected in the dictation under way. */
export const detected = signal<string | null>(null);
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

/** The language in use or, while languages are detected, the last one. */
export const chosen = computed<Choice | null>(
  () => choices.value.find((c) => c.language.code === snapshot.value?.settings.language) ?? null,
);

/** The languages that can be dictated in right now. */
export const installed = computed(() => choices.value.filter((c) => c.pack.installed));

/** Whether there is something to dictate in. */
export const ready = computed(() => {
  const settings = snapshot.value?.settings;
  if (!settings?.automatic) return chosen.value?.pack.installed ?? false;
  return installed.value.some((c) => settings.spoken.includes(c.language.code));
});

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

/** Downloads what is still missing for these languages, side by side. */
export function fetchModels(wanted: Choice[]) {
  const packs = new Set(wanted.filter((c) => !c.pack.installed).map((c) => c.pack.id));
  return attempt(() => Promise.all([...packs].map(backend.download)));
}

/** Adds a language, and starts using it if there is nothing else to use. */
export async function add(wanted: Choice) {
  const { code } = wanted.language;
  if (await attempt(() => (ready.value ? backend.setSpoken(code, true) : backend.setLanguage(code)))) {
    await fetchModels([wanted]);
  }
}

/** Makes these the user's languages. With several, the one being spoken is detected. */
export function speak(wanted: Choice[]) {
  return attempt(async () => {
    const codes = wanted.map((c) => c.language.code);
    const dropped = snapshot.value!.settings.spoken.filter((code) => !codes.includes(code));
    for (const code of dropped) await backend.setSpoken(code, false);
    for (const code of codes) await backend.setSpoken(code, true);
    await backend.setLanguage(codes[0]);
    if (codes.length > 1) await backend.setAutomatic(true);
  });
}

export async function connect() {
  await Promise.all([
    listen("changed", refresh),
    listen("needs-language", () => (page.value = "languages")),
    listen("see-update", () => (page.value = "settings")),
    listen<number>("updating", ({ payload }) => {
      const now = snapshot.value;
      if (now?.newVersion) snapshot.value = { ...now, newVersion: { ...now.newVersion, part: payload } };
    }),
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
        detected.value = null;
        problem.value = null;
      }
      if (payload.phase === "message" && payload.origin === "window") problem.value = payload.text;
      sound.level = 0;
      phase.value = payload;
    }),
    listen<Update>("recording", ({ payload }) => {
      if (payload.type === "level") sound.level = payload.value;
      if (payload.type === "text") spoken.value = payload;
      if (payload.type === "language") detected.value = payload.code;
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

async function insert(text: string) {
  const field = document.activeElement;
  if (!(field instanceof HTMLTextAreaElement || field instanceof HTMLInputElement)) {
    // Nowhere to put it. The history lists it; without one, it would be gone.
    if (!snapshot.value?.settings.keepHistory && (await attempt(backend.copyLast))) {
      problem.value = "What you said was copied. Press ⌘V to paste it.";
    }
    return;
  }
  field.setRangeText(text, field.selectionStart ?? 0, field.selectionEnd ?? 0, "end");
  field.dispatchEvent(new Event("input", { bubbles: true }));
}
