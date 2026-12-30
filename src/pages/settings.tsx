import type { ComponentChildren } from "preact";
import { useEffect } from "preact/hooks";
import { backend } from "../backend";
import { Icon, ShortcutPicker, Sure, Switch } from "../parts";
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
