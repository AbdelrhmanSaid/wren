import { useState } from "preact/hooks";
import { backend, type Pack } from "../backend";
import { Icon, matches, megabytes, Progress, Search, Sure, Switch } from "../parts";
import { add, attempt, type Choice, choices, chosen, installed, snapshot } from "../state";

const listed = new Intl.ListFormat("en");

export function Languages() {
  const [search, setSearch] = useState("");
  const { packs, settings } = snapshot.value!;
  const here = packs.filter((p) => p.installed);
  const others = choices.value.filter((c) => !c.pack.installed && matches(c, search));
  others.sort((a, b) => a.language.name.localeCompare(b.language.name));
  return (
    <>
      <header>
        <h1>Languages</h1>
        <p>Download as many as you speak and switch between them at the top of the window, or let Wren tell them apart.</p>
      </header>
      {here.length > 0 && (
        <section>
          <h2>On this Mac</h2>
          {installed.value.length > 1 && (
            <div class="setting">
              <div>
                <strong>Detect the language</strong>
                <p>
                  {settings.automatic
                    ? "Wren listens for the ones you check. Uncheck those you don't speak."
                    : "Wren uses the one you choose."}
                </p>
              </div>
              <Switch
                on={settings.automatic}
                label="Detect the language"
                change={(on) => attempt(() => backend.setAutomatic(on))}
              />
            </div>
          )}
          <div class="packs" role={settings.automatic ? "group" : "radiogroup"} aria-label="Languages on this Mac">
            {here.map((pack) => (
              <Installed key={pack.id} pack={pack} />
            ))}
          </div>
        </section>
      )}
      <section>
        <div class="heading">
          <h2>{here.length > 0 ? "More languages" : "All languages"}</h2>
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
  const { automatic, spoken, variants } = snapshot.value!.settings;
  const checked = installed.value.filter((c) => spoken.includes(c.language.code)).length;
  return (
    <div class="pack">
      {pack.languages.map((language) => {
        const on = automatic ? spoken.includes(language.code) : chosen.value?.language.code === language.code;
        const use = () => (automatic ? backend.setSpoken(language.code, !on) : backend.setLanguage(language.code));
        return (
          <div key={language.code} class="with-variant">
            <button
              class="pick"
              role={automatic ? "checkbox" : "radio"}
              aria-checked={on}
              disabled={automatic && on && checked === 1}
              onClick={() => attempt(use)}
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
          <button class="soft" onClick={() => add(choice)} aria-label={`Download ${language.name}`}>
            Download
          </button>
        </>
      )}
    </li>
  );
}
