import { useEffect, useRef, useState } from "preact/hooks";
import { backend } from "./backend";
import { Icon } from "./parts";
import { attempt, choices, chosen, detected, installed, page, phase, snapshot } from "./state";

function label() {
  if (!snapshot.value!.settings.automatic) return chosen.value?.pack.installed ? chosen.value.language.name : "Choose a language";
  const busy = phase.value.phase === "listening" || phase.value.phase === "finishing";
  const heard = busy && choices.value.find((c) => c.language.code === detected.value);
  return heard ? heard.language.name : "Automatic";
}

/** The language in use, and a menu of the others that are ready. */
export function Switcher() {
  const [open, setOpen] = useState(false);
  const box = useRef<HTMLDivElement>(null);

  useEffect(() => {
    if (!open) return;
    const items = () => [...box.current!.querySelectorAll<HTMLButtonElement>("[role^=menuitem]")];
    (items().find((i) => i.ariaChecked === "true") ?? items()[0]).focus();
    const away = (e: PointerEvent) => !box.current!.contains(e.target as Node) && setOpen(false);
    const key = (e: KeyboardEvent) => {
      const all = items();
      const at = all.indexOf(document.activeElement as HTMLButtonElement);
      if (e.key === "Escape" || e.key === "Tab") {
        setOpen(false);
        box.current!.querySelector("button")!.focus();
      } else if (e.key === "ArrowDown") all[(at + 1) % all.length].focus();
      else if (e.key === "ArrowUp") all[(at - 1 + all.length) % all.length].focus();
      else return;
      e.preventDefault();
    };
    const leave = () => setOpen(false);
    document.addEventListener("pointerdown", away);
    document.addEventListener("keydown", key);
    window.addEventListener("blur", leave);
    return () => {
      document.removeEventListener("pointerdown", away);
      document.removeEventListener("keydown", key);
      window.removeEventListener("blur", leave);
    };
  }, [open]);

  if (installed.value.length === 0) return null;
  const { automatic } = snapshot.value!.settings;
  return (
    <div class="switcher" ref={box}>
      <button aria-haspopup="menu" aria-expanded={open} onClick={() => setOpen(!open)}>
        <Icon name="languages" />
        {label()}
        <Icon name="down" />
      </button>
      {open && (
        <div class="menu" role="menu" aria-label="Language to dictate in">
          <div class="scroll">
            {installed.value.length > 1 && (
              <button
                role="menuitemradio"
                aria-checked={automatic}
                onClick={() => {
                  setOpen(false);
                  attempt(() => backend.setAutomatic(true));
                }}
              >
                {automatic ? <Icon name="check" /> : <span class="icon" />}
                Automatic
              </button>
            )}
            {installed.value.map(({ language }) => {
              const on = !automatic && language.code === chosen.value?.language.code;
              return (
                <button
                  key={language.code}
                  role="menuitemradio"
                  aria-checked={on}
                  onClick={() => {
                    setOpen(false);
                    attempt(() => backend.setLanguage(language.code));
                  }}
                >
                  {on ? <Icon name="check" /> : <span class="icon" />}
                  {language.name}
                </button>
              );
            })}
          </div>
          <button
            role="menuitem"
            onClick={() => {
              setOpen(false);
              page.value = "languages";
            }}
          >
            <Icon name="add" />
            Get more languages
          </button>
        </div>
      )}
    </div>
  );
}
