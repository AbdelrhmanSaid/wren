import "@fontsource-variable/gabarito";
import { render } from "preact";
import { Onboarding } from "./onboarding";
import { Dictionary } from "./pages/dictionary";
import { Home } from "./pages/home";
import { Languages } from "./pages/languages";
import { Settings } from "./pages/settings";
import { Icon, Logo } from "./parts";
import { Switcher } from "./switcher";
import { connect, type Page, page, problem, snapshot } from "./state";
import "./styles.css";

const pages: Record<Page, [string, () => preact.JSX.Element]> = {
  home: ["Home", Home],
  dictionary: ["Dictionary", Dictionary],
  languages: ["Languages", Languages],
  settings: ["Settings", Settings],
};

function App() {
  const now = snapshot.value;
  return (
    <>
      {now && (now.settings.onboarded ? <Main /> : <Onboarding />)}
      {problem.value && (
        <div class="problem" role="alert">
          {problem.value}
          <button class="small" aria-label="Close" onClick={() => (problem.value = null)}>
            <Icon name="close" />
          </button>
        </div>
      )}
    </>
  );
}

function Main() {
  const [, Current] = pages[page.value];
  return (
    <div class="main-window">
      <nav data-tauri-drag-region>
        <Logo />
        {(Object.keys(pages) as Page[]).map((name) => (
          <button key={name} aria-current={page.value === name ? "page" : undefined} onClick={() => (page.value = name)}>
            {pages[name][0]}
          </button>
        ))}
        {snapshot.value!.newVersion && (
          <button class="new-version" onClick={() => (page.value = "settings")}>
            Update available
          </button>
        )}
        <Switcher />
      </nav>
      <main key={page.value}>
        <div class="column">
          <Current />
        </div>
      </main>
    </div>
  );
}

render(<App />, document.getElementById("app")!);
connect();
