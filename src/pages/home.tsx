import { useState } from "preact/hooks";
import { backend, type Note } from "../backend";
import { Icon, Keys, WaveLine } from "../parts";
import { attempt, chosen, history, page, phase, ready, snapshot, spoken } from "../state";

export function Home() {
  const now = phase.value;
  const here = (now.phase === "listening" || now.phase === "finishing") && now.origin === "window";
  return (
    <>
      <section class="stage" aria-label="Dictate">
        {here ? <Live /> : <Invitation />}
      </section>
      <Notes />
    </>
  );
}

function Invitation() {
  const { settings, shortcutWorks, mayType } = snapshot.value!;
  if (!ready.value) {
    const receiving = chosen.value?.pack.received != null;
    return (
      <>
        <h1>{receiving ? `${chosen.value!.language.name} is on its way` : "Which language do you speak?"}</h1>
        <p>{receiving ? "You can start talking once it is downloaded." : "Wren needs one before it can listen."}</p>
        <footer>
          <button class="bright" onClick={() => (page.value = "languages")}>
            {receiving ? "Show the download" : "Choose a language"}
          </button>
        </footer>
      </>
    );
  }
  return (
    <>
      {shortcutWorks ? (
        <>
          <h1>
            Hold <Keys shortcut={settings.shortcut} /> and talk
          </h1>
          <p>
            Your words land wherever the cursor is. To keep your hands free, tap the keys once to start and once to
            finish. Esc throws it away.
          </p>
        </>
      ) : (
        <>
          <h1>Your shortcut is taken</h1>
          <p>Another app seems to use the same keys, so Wren cannot hear them.</p>
        </>
      )}
      <footer>
        {!shortcutWorks && (
          <button class="bright" onClick={() => (page.value = "settings")}>
            Choose other keys
          </button>
        )}
        <button
          class={shortcutWorks ? "bright" : "clear"}
          onClick={() => backend.toggleDictation()}
          disabled={phase.value.phase !== "idle"}
        >
          <Icon name="microphone" />
          Take a note here
        </button>
        {!mayType && (
          <span class="aside">
            Wren may not type into other apps yet, so it copies the text.
            <button onClick={() => attempt(() => backend.allowTyping())}>Allow typing</button>
          </span>
        )}
      </footer>
    </>
  );
}

function Live() {
  const { settled, live } = spoken.value;
  const finishing = phase.value.phase === "finishing";
  return (
    <>
      <p class="speech" dir="auto">
        {settled}
        {settled && live && " "}
        <span class="wet">{live || (!settled && "Listening")}</span>
      </p>
      <footer>
        <button class="bright" onClick={() => backend.toggleDictation()} disabled={finishing}>
          Done
        </button>
        <button class="clear" onClick={() => backend.cancelDictation()} disabled={finishing}>
          Cancel
        </button>
        <WaveLine />
      </footer>
    </>
  );
}

const day = new Intl.DateTimeFormat(undefined, { weekday: "long", month: "long", day: "numeric" });
const time = new Intl.DateTimeFormat(undefined, { hour: "numeric", minute: "2-digit" });

function dayOf(id: number) {
  const date = new Date(id);
  const today = new Date();
  const yesterday = new Date(today.getFullYear(), today.getMonth(), today.getDate() - 1);
  if (date.toDateString() === today.toDateString()) return "Today";
  if (date.toDateString() === yesterday.toDateString()) return "Yesterday";
  return day.format(date);
}

function Notes() {
  const { notes } = history.value;
  if (notes.length === 0) {
    return (
      <p class="empty">
        {snapshot.value!.settings.keepHistory
          ? "What you say is listed here, so nothing gets lost."
          : "History is off. Only the last thing you said can be copied, from the menu bar, until you quit Wren."}
      </p>
    );
  }
  const days = new Map<string, Note[]>();
  for (const note of notes) {
    const name = dayOf(note.id);
    days.set(name, [...(days.get(name) ?? []), note]);
  }
  return (
    <>
      {[...days].map(([name, notes], i) => (
        <section key={name}>
          <div class="heading">
            <h2>{name}</h2>
            {i === 0 && <Totals />}
          </div>
          <ul class="list">
            {notes.map((note) => (
              <Line key={note.id} note={note} />
            ))}
          </ul>
        </section>
      ))}
    </>
  );
}

function Totals() {
  const { words, seconds } = history.value;
  if (words < 20) return null;
  return (
    <p class="totals">
      {words.toLocaleString()} words so far, at {Math.round((words / seconds) * 60).toLocaleString()} a minute
    </p>
  );
}

function Line({ note }: { note: Note }) {
  const [copied, setCopied] = useState(false);
  const copy = () =>
    attempt(async () => {
      await navigator.clipboard.writeText(note.text);
      setCopied(true);
      setTimeout(() => setCopied(false), 1400);
    });
  return (
    <li class="note">
      <time>{time.format(note.id)}</time>
      <p dir="auto">{note.text}</p>
      <span class="actions">
        <button class="small" aria-label={copied ? "Copied" : "Copy"} title="Copy" onClick={copy}>
          <Icon name={copied ? "check" : "copy"} />
        </button>
        <button
          class="small"
          aria-label="Delete"
          title="Delete"
          onClick={() => attempt(() => backend.removeNote(note.id))}
        >
          <Icon name="remove" />
        </button>
      </span>
    </li>
  );
}
