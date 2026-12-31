import { invoke } from "@tauri-apps/api/core";

export type Access = "unasked" | "denied" | "granted";
export type Origin = "shortcut" | "window";

export interface Entry {
  id: number;
  heard: string | null;
  write: string;
}

export interface Microphone {
  id: string;
  name: string;
}

export interface Language {
  code: string;
  name: string;
  native: string;
  /** Dialects or scripts to choose from: code and name. Empty when there is one. */
  variants: [string, string][];
}

export interface Pack {
  id: string;
  bytes: number;
  languages: Language[];
  installed: boolean;
  /** Bytes so far, while it is downloading. */
  received: number | null;
}

export interface Snapshot {
  version: string;
  /** A version to update to. `part` is how much of it has arrived, from 0 to 1, while it is being installed. */
  newVersion: { version: string; part: number | null } | null;
  settings: {
    onboarded: boolean;
    language: string | null;
    automatic: boolean;
    spoken: string[];
    variants: Record<string, string>;
    shortcut: string;
    /** The microphone to use while it is connected. Null for the one chosen in macOS. */
    microphone: Microphone | null;
    keepHistory: boolean;
    dictionary: Entry[];
  };
  shortcutWorks: boolean;
  autostart: boolean;
  microphone: Access;
  mayType: boolean;
  packs: Pack[];
}

export interface Note {
  id: number;
  text: string;
}

export interface History {
  notes: Note[];
  words: number;
  seconds: number;
}

export type Phase =
  | { phase: "idle" }
  | { phase: "listening"; origin: Origin }
  | { phase: "finishing"; origin: Origin }
  | { phase: "message"; origin: Origin; text: string };

export type Update =
  | { type: "text"; settled: string; live: string }
  | { type: "level"; value: number }
  | { type: "language"; code: string }
  | { type: "silent" };

export const backend = {
  snapshot: () => invoke<Snapshot>("snapshot"),
  history: () => invoke<History>("history"),
  setLanguage: (code: string) => invoke<void>("set_language", { code }),
  setAutomatic: (on: boolean) => invoke<void>("set_automatic", { on }),
  setSpoken: (language: string, spoken: boolean) => invoke<void>("set_spoken", { language, spoken }),
  setVariant: (language: string, variant: string) => invoke<void>("set_variant", { language, variant }),
  download: (id: string) => invoke<void>("download", { id }),
  cancelDownload: (id: string) => invoke<void>("cancel_download", { id }),
  removePack: (id: string) => invoke<void>("remove_pack", { id }),
  saveEntry: (write: string, heard: string, id?: number) => invoke<void>("save_entry", { id, heard, write }),
  removeEntry: (id: number) => invoke<void>("remove_entry", { id }),
  setShortcut: (shortcut: string) => invoke<void>("set_shortcut", { shortcut }),
  pauseShortcut: (paused: boolean) => invoke<void>("pause_shortcut", { paused }),
  microphones: () => invoke<Microphone[]>("microphones"),
  setMicrophone: (microphone: Microphone | null) => invoke<void>("set_microphone", { microphone }),
  setKeepHistory: (keep: boolean) => invoke<void>("set_keep_history", { keep }),
  removeNote: (id: number) => invoke<void>("remove_note", { id }),
  clearHistory: () => invoke<void>("clear_history"),
  setAutostart: (on: boolean) => invoke<void>("set_autostart", { on }),
  allowMicrophone: () => invoke<void>("allow_microphone"),
  allowTyping: () => invoke<void>("allow_typing"),
  finishOnboarding: () => invoke<void>("finish_onboarding"),
  lookForUpdate: () => invoke<void>("look_for_update"),
  /** Restarts Wren when it is done. */
  installUpdate: () => invoke<void>("install_update"),
  toggleDictation: () => invoke<void>("toggle_dictation"),
  cancelDictation: () => invoke<void>("cancel_dictation"),
  copyLast: () => invoke<void>("copy_last"),
};
