import type { ComponentChildren } from "preact";
import { useEffect, useState } from "preact/hooks";
import { backend, type Microphone } from "../backend";
import { Bar, Icon, ShortcutPicker, Sure, Switch } from "../parts";
import { attempt, history, refresh, snapshot } from "../state";

export function Settings() {
  const { settings, autostart, microphone, mayType, shortcutWorks } = snapshot.value!;
  useWatch();
  return (
    <>
      <header>
        <h1>Settings</h1>
      </header>
      <section class="settings">
        <Setting
          name="Shortcut"
          about={shortcutWorks ? "Hold it to talk, or tap it to start and stop." : "Not working. Another app may use it."}
        >
          <ShortcutPicker shortcut={settings.shortcut} />
        </Setting>
        <MicrophoneSetting />
        <Setting name="Open at login" about="Wren waits in the menu bar.">
          <Switch on={autostart} label="Open at login" change={(on) => attempt(() => backend.setAutostart(on))} />
        </Setting>
        <Setting name="Keep history" about="What you dictate is saved on this Mac only.">
          {history.value.notes.length > 0 && (
            <Sure ask="Delete everything?" run={() => attempt(() => backend.clearHistory())}>
              Clear
            </Sure>
          )}
          <Switch
            on={settings.keepHistory}
            label="Keep history"
            change={(on) => attempt(() => backend.setKeepHistory(on))}
          />
        </Setting>
        <Version />
      </section>
      <section class="settings">
        <h2>Permissions</h2>
        <Setting name="Microphone" about="To hear you, only while you dictate.">
          <Allowed yes={microphone === "granted"} allow={backend.allowMicrophone} />
        </Setting>
        <Setting name="Accessibility" about="To type into other apps. Without it, Wren copies the text.">
          <Allowed yes={mayType} allow={backend.allowTyping} />
        </Setting>
      </section>
    </>
  );
}

function MicrophoneSetting() {
  const chosen = snapshot.value!.settings.microphone;
  const [connected, setConnected] = useState<Microphone[] | null>(null);
  useEffect(() => {
    const look = () => attempt(async () => setConnected(await backend.microphones()));
    look();
    // One may be plugged in while Wren is in the background.
    window.addEventListener("focus", look);
    return () => window.removeEventListener("focus", look);
  }, []);
  const away = chosen !== null && connected !== null && !connected.some((m) => m.id === chosen.id);
  const listed = [...(connected ?? []), ...(chosen && (away || !connected) ? [chosen] : [])];
  return (
    <Setting
      name="Microphone"
      about={away ? "Not connected. Until it is, Wren uses the one chosen in macOS." : "The one Wren listens to."}
    >
      <label class="variant">
        <select
          aria-label="Microphone"
          value={chosen?.id ?? ""}
          onChange={(e) => {
            const microphone = listed.find((m) => m.id === e.currentTarget.value) ?? null;
            attempt(() => backend.setMicrophone(microphone));
          }}
        >
          <option value="">Same as macOS</option>
          {listed.map(({ id, name }) => (
            <option key={id} value={id}>
              {name}
            </option>
          ))}
        </select>
        <Icon name="down" />
      </label>
    </Setting>
  );
}

/** The version in use, and the way to a newer one. */
function Version() {
  const { version, newVersion } = snapshot.value!;
  const [looking, setLooking] = useState(false);
  const [looked, setLooked] = useState(false);
  const look = async () => {
    setLooking(true);
    setLooked(await attempt(backend.lookForUpdate));
    setLooking(false);
  };
  if (!newVersion) {
    return (
      <Setting name="Version" about={looked ? `Wren ${version} is the latest.` : `Wren ${version}`}>
        <button class="soft" disabled={looking} onClick={look}>
          {looking ? "Checking…" : "Check for updates"}
        </button>
      </Setting>
    );
  }
  const { version: next, part } = newVersion;
  const about =
    part === null
      ? `Wren ${next} is available. You have ${version}.`
      : part < 1
        ? `Downloading Wren ${next}.`
        : `Installing Wren ${next}. It restarts by itself.`;
  return (
    <Setting name="Version" about={about}>
      {part === null ? (
        <button class="main" onClick={() => attempt(backend.installUpdate)}>
          Update and restart
        </button>
      ) : (
        <Bar label={`Downloading Wren ${next}`} part={part} />
      )}
    </Setting>
  );
}

function Setting({ name, about, children }: { name: string; about: string; children: ComponentChildren }) {
  return (
    <div class="setting">
      <div>
        <strong>{name}</strong>
        <p>{about}</p>
      </div>
      {children}
    </div>
  );
}

export function Allowed({ yes, allow }: { yes: boolean; allow: () => Promise<void> }) {
  return yes ? (
    <span class="allowed">
      <Icon name="check" />
      Allowed
    </span>
  ) : (
    <button class="soft" onClick={() => attempt(allow)}>
      Allow
    </button>
  );
}

/** macOS does not say when a permission changes, so look every second while it matters. */
export function useWatch() {
  useEffect(() => {
    const timer = setInterval(refresh, 1000);
    return () => clearInterval(timer);
  }, []);
}
