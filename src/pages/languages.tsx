import { useState } from "preact/hooks";
import { backend, type Pack } from "../backend";
import { Icon, matches, megabytes, Progress, Search, Sure } from "../parts";
import { attempt, type Choice, choices, chosen, download, snapshot } from "../state";

const listed = new Intl.ListFormat("en");

export function Languages() {
  const [search, setSearch] = useState("");
  const installed = snapshot.value!.packs.filter((p) => p.installed);
  const others = choices.value.filter((c) => !c.pack.installed && matches(c, search));
  others.sort((a, b) => a.language.name.localeCompare(b.language.name));
  return (
    <>
      <header>
        <h1>Languages</h1>
        <p>Download as many as you speak and switch between them at the top of the window or in the menu bar.</p>
      </header>
      {installed.length > 0 && (
        <section>
          <h2>On this Mac</h2>
          <div class="packs" role="radiogroup" aria-label="Language to dictate in">
            {installed.map((pack) => (
              <Installed key={pack.id} pack={pack} />
            ))}
          </div>
        </section>
      )}
      <section>
        <div class="heading">
          <h2>{installed.length > 0 ? "More languages" : "All languages"}</h2>
          <Search value={search} change={setSearch} />
        </div>
        {others.length > 0 ? (
          <ul class="list">
            {others.map((choice) => (
              <Available key={choice.language.code} choice={choice} />
            ))}
          </ul>
        ) : (
          <p class="none">No other language matches “{search}”.</p>
        )}
      </section>
    </>
  );
}

function Installed({ pack }: { pack: Pack }) {
  const names = pack.languages.length;
  const { variants } = snapshot.value!.settings;
  return (
    <div class="pack">
      {pack.languages.map((language) => {
        const on = chosen.value?.language.code === language.code;
        return (
          <div key={language.code} class="with-variant">
            <button
              class="pick"
              role="radio"
              aria-checked={on}
              onClick={() => attempt(() => backend.setLanguage(language.code))}
            >
              <span class="dot">{on && <Icon name="check" />}</span>
              {language.name}
            </button>
            {language.variants.length > 0 && (
              <label class="variant">
                <select
                  aria-label={`Kind of ${language.name}`}
                  value={variants[language.code] ?? language.code}
                  onChange={(e) => {
                    const variant = e.currentTarget.value;
                    attempt(() => backend.setVariant(language.code, variant));
                  }}
                >
                  {language.variants.map(([code, name]) => (
                    <option key={code} value={code}>
                      {name}
                    </option>
                  ))}
                </select>
                <Icon name="down" />
              </label>
            )}
          </div>
        );
      })}
      <Sure
        ask={names > 1 ? `Remove all ${names}?` : "Remove it?"}
        run={() => attempt(() => backend.removePack(pack.id))}
      >
        Remove
      </Sure>
    </div>
  );
}

function Available({ choice }: { choice: Choice }) {
  const { language, pack } = choice;
  const siblings = pack.languages.filter((l) => l !== language).map((l) => l.name);
  return (
    <li class="language">
      <span>
        <strong>{language.name}</strong>
        <span class="native" dir="auto">
          {language.native !== language.name && language.native}
        </span>
        {siblings.length > 0 && <small>Comes with {listed.format(siblings)}</small>}
      </span>
      {pack.received !== null ? (
        <>
          <Progress choice={choice} />
          <button class="quiet" onClick={() => attempt(() => backend.cancelDownload(pack.id))}>
            Cancel
          </button>
        </>
      ) : (
        <>
          <span class="size">{megabytes(pack.bytes)}</span>
          <button class="soft" onClick={() => download(choice)} aria-label={`Download ${language.name}`}>
            Download
          </button>
        </>
      )}
    </li>
  );
}
