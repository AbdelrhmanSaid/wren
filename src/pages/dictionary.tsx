import { useState } from "preact/hooks";
import { backend, type Entry } from "../backend";
import { Icon } from "../parts";
import { attempt, snapshot } from "../state";

export function Dictionary() {
  const entries = [...snapshot.value!.settings.dictionary].reverse();
  const [editing, setEditing] = useState<number | null>(null);
  return (
    <>
      <header>
        <h1>Dictionary</h1>
        <p>Teach Wren names and terms it gets wrong, or say something short and have it written out.</p>
      </header>
      <Form />
      {entries.length === 0 ? (
        <dl class="examples">
          <div>
            <dt>A name, spelled your way</dt>
            <dd>Write “Siobhán”</dd>
          </div>
          <div>
            <dt>A shorthand</dt>
            <dd>Write “by the way” when you say “btw”</dd>
          </div>
          <div>
            <dt>Something long to dictate</dt>
            <dd>Write “sam@example.com” when you say “my email”</dd>
          </div>
        </dl>
      ) : (
        <ul class="list">
          {entries.map((entry) => (
            <li key={entry.id}>
              {editing === entry.id ? (
                <Form entry={entry} done={() => setEditing(null)} />
              ) : (
                <Row entry={entry} edit={() => setEditing(entry.id)} />
              )}
            </li>
          ))}
        </ul>
      )}
    </>
  );
}

function Row({ entry, edit }: { entry: Entry; edit: () => void }) {
  return (
    <div class="entry">
      <button class="text" onClick={edit} title="Edit">
        <strong dir="auto">{entry.write}</strong>
        {entry.heard && (
          <span>
            when you say <span dir="auto">“{entry.heard}”</span>
          </span>
        )}
      </button>
      <span class="actions">
        <button
          class="small"
          aria-label={`Delete ${entry.write}`}
          title="Delete"
          onClick={() => attempt(() => backend.removeEntry(entry.id))}
        >
          <Icon name="remove" />
        </button>
      </span>
    </div>
  );
}

function Form({ entry, done }: { entry?: Entry; done?: () => void }) {
  const [write, setWrite] = useState(entry?.write ?? "");
  const [heard, setHeard] = useState(entry?.heard ?? "");
  const save = async (e: Event) => {
    e.preventDefault();
    if (!(await attempt(() => backend.saveEntry(write, heard, entry?.id)))) return;
    setWrite("");
    setHeard("");
    done?.();
  };
  return (
    <form class="add" onSubmit={save} onKeyDown={(e) => e.key === "Escape" && done?.()}>
      <label>
        Write
        <input
          value={write}
          onInput={(e) => setWrite(e.currentTarget.value)}
          ref={(field) => {
            if (entry && field && !field.dataset.met) {
              field.dataset.met = "yes";
              field.focus();
            }
          }}
          placeholder="Word or phrase"
          spellcheck={false}
          dir="auto"
        />
      </label>
      <label>
        When I say
        <input
          value={heard}
          onInput={(e) => setHeard(e.currentTarget.value)}
          placeholder="The same (optional)"
          spellcheck={false}
          dir="auto"
        />
      </label>
      {done && (
        <button type="button" class="quiet" onClick={done}>
          Cancel
        </button>
      )}
      <button class="main" disabled={!write.trim()}>
        {entry ? "Save" : "Add"}
      </button>
    </form>
  );
}
