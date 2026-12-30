import { useEffect, useRef, useState } from "preact/hooks";
import { backend } from "./backend";
import { Allowed, useWatch } from "./pages/settings";
import { Icon, Keys, Logo, matches, megabytes, Progress, Search, ShortcutPicker } from "./parts";
import { attempt, type Choice, choices, chosen, fetchModels, installed, ready, snapshot, speak } from "./state";

const steps = [Welcome, Language, Permissions, Try];

export function Onboarding() {
  const [step, setStep] = useState(0);
  const Step = steps[step];
  return (
    <div class={step === 0 ? "onboarding welcome" : "onboarding"}>
      <div class="drag" data-tauri-drag-region />
      {step > 0 && (
        <div class="steps" role="img" aria-label={`Step ${step} of ${steps.length - 1}`}>
          {steps.slice(1).map((_, i) => (
            <span key={i} class={i < step ? "done" : ""} />
          ))}
        </div>
      )}
      <Step next={() => setStep(step + 1)} back={() => setStep(step - 1)} />
    </div>
  );
}

interface Moves {
  next: () => void;
  back: () => void;
}

function Welcome({ next }: Moves) {
  return (
    <>
      <Logo />
      <h1>
        Talk.
        <br />
        Wren types.
      </h1>
      <p>
        Hold a few keys, say what you mean, and it lands wherever your cursor is. It all happens on this Mac, so your
        voice never leaves it.
      </p>
      <button class="bright large" onClick={next}>
        Set up Wren
      </button>
    </>
  );
}

/** What the Mac is set to, as a first suggestion. */
function guess(): string[] {
  const here = installed.value.map((c) => c.language.code).filter((c) => snapshot.value!.settings.spoken.includes(c));
  if (here.length > 0) return here;
  for (const wanted of navigator.languages) {
    const [language] = wanted.split("-");
    const found = choices.value.find((c) => c.language.code.split(/[-_]/)[0] === language);
    if (found) return [found.language.code];
  }
  return [];
}

function Language({ next, back }: Moves) {
  const [search, setSearch] = useState("");
  const [suggested] = useState(guess);
  const [picked, setPicked] = useState(suggested);
  const first = (c: Choice) => suggested.includes(c.language.code);
  const shown = choices.value.filter((c) => matches(c, search));
  shown.sort((a, b) => Number(first(b)) - Number(first(a)) || a.language.name.localeCompare(b.language.name));

  const wanted = picked.map((code) => choices.value.find((c) => c.language.code === code)!);
  const missing = [...new Set(wanted.map((c) => c.pack))].filter((p) => !p.installed);
  const size = megabytes(missing.reduce((sum, p) => sum + p.bytes, 0));
  const toggle = (code: string) =>
    setPicked(picked.includes(code) ? picked.filter((c) => c !== code) : [...picked, code]);
  const go = async () => {
    if (!(await speak(wanted))) return;
    fetchModels(wanted); // carries on during the next steps
    next();
  };

  return (
    <>
      <div class="content">
        <h1>What do you speak?</h1>
        <p>Pick one or more. With several, Wren hears which one you are speaking.</p>
        <Search value={search} change={setSearch} />
        <div class="choices" role="group" aria-label="Languages">
          {shown.map(({ language }) => {
            const on = picked.includes(language.code);
            return (
              <button
                key={language.code}
                class="pick"
                role="checkbox"
                aria-checked={on}
                onClick={() => toggle(language.code)}
              >
                <span class="dot">{on && <Icon name="check" />}</span>
                {language.name}
                <span class="native" dir="auto">
                  {language.native !== language.name && language.native}
                </span>
              </button>
            );
          })}
          {shown.length === 0 && <p class="none">No language matches “{search}”.</p>}
        </div>
      </div>
      <footer>
        <button class="quiet large" onClick={back}>
          Back
        </button>
        <button class="main large" onClick={go} disabled={wanted.length === 0}>
          {missing.length === 0
            ? "Continue"
            : `Download ${wanted.length === 1 ? wanted[0].language.name : `${wanted.length} languages`}, ${size}`}
        </button>
      </footer>
    </>
  );
}

/** How the download from the step before is doing. */
function Arriving() {
  const choice = chosen.value;
  if (!choice || choice.pack.installed) return null;
  if (choice.pack.received === null) {
    return (
      <div class="arriving">
        {choice.language.name} is not downloaded.
        <button class="soft" onClick={() => fetchModels([choice])}>
          Download
        </button>
      </div>
    );
  }
  return (
    <div class="arriving">
      Downloading {choice.language.name}
      <Progress choice={choice} />
    </div>
  );
}

function Permissions({ next, back }: Moves) {
  useWatch();
  const { microphone, mayType } = snapshot.value!;
  const all = microphone === "granted" && mayType;
  return (
    <>
      <div class="content">
        <h1>Let Wren help</h1>
        <p>macOS asks you first. You can change your mind in System Settings at any time.</p>
        <ul class="permissions">
          <li>
            <Icon name="microphone" />
            <div>
              <strong>Hear you</strong>
              <p>Only while you dictate. The sound is not kept.</p>
            </div>
            <Allowed yes={microphone === "granted"} allow={backend.allowMicrophone} />
          </li>
          <li>
            <Icon name="keyboard" />
            <div>
              <strong>Type for you</strong>
              <p>Turn on Wren in the Accessibility list. Without it, Wren copies the text for you to paste.</p>
            </div>
            <Allowed yes={mayType} allow={backend.allowTyping} />
          </li>
        </ul>
        <Arriving />
      </div>
      <footer>
        <button class="quiet large" onClick={back}>
          Back
        </button>
        <button class={all ? "main large" : "soft large"} onClick={next}>
          {all ? "Continue" : "Skip for now"}
        </button>
      </footer>
    </>
  );
}

function Try({ back }: Moves) {
  const { settings, shortcutWorks } = snapshot.value!;
  const [text, setText] = useState("");
  const field = useRef<HTMLTextAreaElement>(null);
  useEffect(() => {
    if (ready.value) field.current?.focus();
  }, [ready.value]);
  return (
    <>
      <div class="content">
        <h1>
          Hold <Keys shortcut={settings.shortcut} /> and talk
        </h1>
        <p>Let go when you are done. Say anything, for example what you had for breakfast.</p>
        <textarea
          ref={field}
          value={text}
          onInput={(e) => setText(e.currentTarget.value)}
          placeholder={ready.value ? "Your words land here" : ""}
          aria-label="Try it here"
          dir="auto"
        />
        <Arriving />
        <div class="other">
          {shortcutWorks ? "Prefer other keys?" : "These keys are taken by another app."}
          <ShortcutPicker shortcut={settings.shortcut} />
        </div>
      </div>
      <footer>
        <button class="quiet large" onClick={back}>
          Back
        </button>
        <button class={text ? "main large" : "soft large"} onClick={() => attempt(() => backend.finishOnboarding())}>
          {text ? "Start using Wren" : "Skip and finish"}
        </button>
      </footer>
    </>
  );
}
