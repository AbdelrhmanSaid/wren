import type { ComponentChildren } from "preact";
import { useEffect, useRef, useState } from "preact/hooks";
import { backend } from "./backend";
import { attempt, phase, type Choice, sound } from "./state";
import { Waves } from "./waves";

const drawings = {
  home: "M3.5 8.8 10 3.5l6.5 5.3v7.2a.8.8 0 0 1-.8.8h-3.4v-4.6H7.7v4.6H4.3a.8.8 0 0 1-.8-.8z",
  dictionary: "M4.5 15.2V4.8a1.6 1.6 0 0 1 1.6-1.6h9.4v10.7H6.1a1.3 1.3 0 0 0 0 2.9h9.4M8 6.8h4.6",
  languages: "M10 3.2a6.8 6.8 0 1 0 0 13.6 6.8 6.8 0 0 0 0-13.6zM3.2 10h13.6M10 3.2c2.2 2 2.9 4.3 2.9 6.8s-.7 4.8-2.9 6.8c-2.2-2-2.9-4.3-2.9-6.8s.7-4.8 2.9-6.8z",
  settings: "M3.5 6.3h6.6M14.3 6.3h2.2M3.5 13.7h2.2M9.9 13.7h6.6M12.2 4.2a2.1 2.1 0 1 0 0 4.2 2.1 2.1 0 0 0 0-4.2zM7.8 11.6a2.1 2.1 0 1 0 0 4.2 2.1 2.1 0 0 0 0-4.2z",
  microphone: "M10 3a2.5 2.5 0 0 0-2.5 2.5v4a2.5 2.5 0 0 0 5 0v-4A2.5 2.5 0 0 0 10 3zM4.8 9.3a5.2 5.2 0 0 0 10.4 0M10 14.5V17",
  keyboard: "M3.8 5.5h12.4a1 1 0 0 1 1 1v7a1 1 0 0 1-1 1H3.8a1 1 0 0 1-1-1v-7a1 1 0 0 1 1-1zM7 11.8h6M5.8 8.5h.01M8.6 8.5h.01M11.4 8.5h.01M14.2 8.5h.01",
  add: "M10 4.5v11M4.5 10h11",
  down: "m6.5 8.5 3.5 3.5 3.5-3.5",
  search: "M9 3.8a5.2 5.2 0 1 0 0 10.4A5.2 5.2 0 0 0 9 3.8zM12.8 12.8l3.7 3.7",
  copy: "M7.5 7.5h8v8.5h-8zM12.5 7.5V4h-8v8.5h3",
  check: "m4.5 10.5 3.7 3.7 7.3-8",
  close: "m5.5 5.5 9 9M14.5 5.5l-9 9",
  remove: "M4 5.8h12M8 5.8V3.8h4v2M5.5 5.8l.7 10.4h7.6l.7-10.4",
};

export function Icon({ name }: { name: keyof typeof drawings }) {
  return (
    <svg class="icon" viewBox="0 0 20 20" aria-hidden="true">
      <path d={drawings[name]} />
    </svg>
  );
}

/** A wren's head: a circle with a beak. */
export const Logo = () => (
  <svg class="logo" viewBox="272 272 480 480" aria-hidden="true">
    <path d="M272 272H512A240 240 0 1 1 272 512Z" />
  </svg>
);

export function WaveLine({ bars = 41 }: { bars?: number }) {
  const canvas = useRef<HTMLCanvasElement>(null);
  const waves = useRef<Waves | null>(null);
  const mode = phase.value.phase === "finishing" ? "finishing" : "listening";
  useEffect(() => {
    waves.current = new Waves(canvas.current!, () => sound.level, bars);
    waves.current.start();
    return () => waves.current?.stop();
  }, [bars]);
  useEffect(() => {
    waves.current!.mode = mode;
  }, [mode]);
  return <canvas ref={canvas} class="waves" style={{ width: `${bars * 6}px` }} aria-hidden="true" />;
}

const symbols: Record<string, string> = {
  Alt: "⌥",
  Shift: "⇧",
  Control: "⌃",
  Super: "⌘",
  ArrowUp: "↑",
  ArrowDown: "↓",
  ArrowLeft: "←",
  ArrowRight: "→",
  Enter: "↩",
  Backspace: "⌫",
  Tab: "⇥",
  Minus: "-",
  Equal: "=",
  Comma: ",",
  Period: ".",
  Slash: "/",
  Backslash: "\\",
  Semicolon: ";",
  Quote: "'",
  Backquote: "`",
  BracketLeft: "[",
  BracketRight: "]",
};

export function Keys({ shortcut }: { shortcut: string }) {
  return (
    <span class="keys">
      {shortcut
        .split("+")
        .filter(Boolean)
        .map((key) => (
          <kbd key={key}>{symbols[key] ?? key.replace(/^(Key|Digit)/, "")}</kbd>
        ))}
    </span>
  );
}

const modifiers = (e: KeyboardEvent) =>
  [e.ctrlKey && "Control", e.altKey && "Alt", e.shiftKey && "Shift", e.metaKey && "Super"].filter(Boolean) as string[];

/** Shows the shortcut, and takes a new one from the keyboard. */
export function ShortcutPicker({ shortcut }: { shortcut: string }) {
  const [held, setHeld] = useState<string[] | null>(null);
  const [hint, setHint] = useState("");
  const choosing = held !== null;

  useEffect(() => {
    if (!choosing) return;
    backend.pauseShortcut(true);
    const press = async (e: KeyboardEvent) => {
      e.preventDefault();
      e.stopPropagation();
      if (e.repeat) return;
      const mods = modifiers(e);
      if (e.code === "Escape") return setHeld(null);
      if (/^(Alt|Shift|Control|Meta)/.test(e.code)) return setHeld(mods);
      const works = mods.some((m) => m !== "Shift") || /^F\d+$/.test(e.code);
      if (!works) return setHint("Add ⌃, ⌥ or ⌘, so that normal typing does not start it.");
      const chosen = [...mods, e.code].join("+");
      setHeld(null);
      await attempt(() => backend.setShortcut(chosen));
    };
    const release = (e: KeyboardEvent) => setHeld(modifiers(e));
    const leave = () => setHeld(null);
    window.addEventListener("keydown", press, true);
    window.addEventListener("keyup", release, true);
    window.addEventListener("blur", leave);
    return () => {
      window.removeEventListener("keydown", press, true);
      window.removeEventListener("keyup", release, true);
      window.removeEventListener("blur", leave);
      setHint("");
      backend.pauseShortcut(false);
    };
  }, [choosing]);

  return (
    <div class="picker">
      {choosing ? (
        <>
          <span class="picking" role="status">
            {held.length > 0 ? <Keys shortcut={held.join("+")} /> : "Press the new keys"}
          </span>
          <button class="quiet" onClick={() => setHeld(null)}>
            Cancel
          </button>
          {hint && <p class="hint">{hint}</p>}
        </>
      ) : (
        <>
          <Keys shortcut={shortcut} />
          <button class="quiet" onClick={() => setHeld([])}>
            Change
          </button>
        </>
      )}
    </div>
  );
}

export function Switch({ on, label, change }: { on: boolean; label: string; change: (on: boolean) => void }) {
  return <button class="switch" role="switch" aria-checked={on} aria-label={label} onClick={() => change(!on)} />;
}

/** A button that asks once more before it does something that cannot be undone. */
export function Sure({ children, ask, run }: { children: ComponentChildren; ask: string; run: () => void }) {
  const [asked, setAsked] = useState(false);
  const button = useRef<HTMLButtonElement>(null);
  useEffect(() => {
    if (!asked) return;
    // Pressing anything else means no. Losing focus does not: in Safari's engine, a click on a button takes it away.
    const press = (e: PointerEvent) => !button.current!.contains(e.target as Node) && setAsked(false);
    const key = (e: KeyboardEvent) => e.key === "Escape" && setAsked(false);
    const timer = setTimeout(() => setAsked(false), 5000);
    document.addEventListener("pointerdown", press);
    document.addEventListener("keydown", key);
    return () => {
      clearTimeout(timer);
      document.removeEventListener("pointerdown", press);
      document.removeEventListener("keydown", key);
    };
  }, [asked]);
  return (
    <button
      ref={button}
      class={asked ? "quiet danger" : "quiet"}
      onClick={() => {
        setAsked(!asked);
        if (asked) run();
      }}
    >
      {asked ? ask : children}
    </button>
  );
}

export const megabytes = (bytes: number) => `${Math.round(bytes / 1e6)} MB`;

export function Progress({ choice }: { choice: Choice }) {
  const { bytes, received } = choice.pack;
  return <Bar label={`Downloading ${choice.language.name}`} part={Math.min(1, (received ?? 0) / bytes)} />;
}

export function Bar({ label, part }: { label: string; part: number }) {
  return (
    <span
      class="progress"
      role="progressbar"
      aria-label={label}
      aria-valuenow={Math.round(part * 100)}
      aria-valuemin={0}
      aria-valuemax={100}
    >
      <span style={{ transform: `scaleX(${part})` }} />
    </span>
  );
}

export function matches({ language }: Choice, search: string) {
  const plain = (s: string) =>
    s
      .normalize("NFD")
      .replace(/\p{M}/gu, "")
      .toLowerCase();
  const wanted = plain(search.trim());
  return plain(language.name).includes(wanted) || plain(language.native).includes(wanted);
}

export function Search({ value, change }: { value: string; change: (value: string) => void }) {
  return (
    <label class="search">
      <Icon name="search" />
      <input
        type="search"
        placeholder="Search languages"
        aria-label="Search languages"
        spellcheck={false}
        value={value}
        onInput={(e) => change(e.currentTarget.value)}
      />
    </label>
  );
}
