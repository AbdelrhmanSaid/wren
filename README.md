# Wren

Hold a shortcut, talk, and the text lands wherever the cursor is. Speech is recognized on this Mac with
[TinyASR](https://github.com/dkaraush/tinyasr); no audio is sent anywhere.

- Works in every app, with a small floating pill that shows only the waves
- 73 languages to download, several at once. Wren can hear which of yours you are speaking, or you choose it in the
  window or the menu bar
- A dictionary for names, short forms and long phrases
- A history of what was said, kept on this Mac, which can be turned off
- Text that cannot be typed is copied instead, and the menu bar can copy the last dictation again, also without a history

## Install

Needs a Mac with Apple silicon.

```bash
curl -L https://github.com/AbdelrhmanSaid/wren/releases/latest/download/Wren.app.tar.gz | tar xz -C /Applications
```

Apple has not checked the app, so macOS stops a copy downloaded with a browser from opening. One fetched with `curl` opens.

Wren asks GitHub for a newer version when it starts and every 6 hours. It says so in the window and the menu bar, and
installs it only when told to, under Settings.

## Build

GitHub builds the app, so Rust is not needed here. To publish a version, wait for CI to pass, then push a tag. The
tag sets the version of the app:

```bash
git tag v0.2.0 && git push origin v0.2.0
```

To try a branch without publishing it, build it on GitHub and fetch the app from the run:

```bash
gh workflow run release.yml --ref my-branch
gh run download --name Wren
```

`npm install && npm run tauri dev` runs it from here instead. That needs Rust, Node and the Xcode command line tools,
and several gigabytes in `src-tauri/target`. Under `tauri dev`, both permissions belong to the terminal.

### Signing

`./scripts/signing-keys.sh` makes the update key and the certificate, and stores them as secrets of the repository. It
is needed once. Keep a copy of `~/.tauri/wren`: a Wren that is installed accepts only updates signed with that key, and
macOS keeps its permissions only while the certificate stays the same.

## Layout

In `src-tauri/src`:

- `dictation.rs`: one dictation from start to end, on one thread
- `shortcut.rs`, `pill.rs`, `system.rs`: the global shortcut, the floating pill, permissions and typing into other apps
- `engine.rs`, `audio.rs`, `transcript.rs`: the recognizer, the microphone, and the text built from the two
- `language.rs`: detecting the spoken language. It is decided after 2 seconds of speech and checked once more after 8
  or at the end; if that changes it, the text starts over from the kept audio
- `clipboard.rs`: lending the clipboard to a paste. The old content comes back once the app has read the text; if no app
  reads it within 3 seconds, the text stays on the clipboard and the pill says so
- `dictionary.rs`, `store.rs`: the user's words, settings and history, stored as JSON in
  `~/Library/Application Support/dev.redot.wren`
- `catalog.rs`, `downloads.rs`: the languages, and fetching their models
- `updates.rs`: finding and installing a newer Wren

The windows are in `src` (TypeScript and Preact). `src-tauri/resources/models` has the three small models every
language uses: voice detection, language detection and paragraphs. `src-tauri/vendor/tinyasr` is the TinyASR source.

## Test

CI runs `cargo test` on every push to `master` and every pull request.

The speech tests use the macOS `say` command and download the English and Arabic models on the first run. To try a
debug build without speaking, set `WREN_PCM` to a file of raw 16-bit mono 48 kHz audio; it is played in place of the
microphone.

## License

Wren is under the [MIT License](LICENSE). The copy of TinyASR in `src-tauri/vendor/tinyasr` keeps its own,
[Apache 2.0](src-tauri/vendor/tinyasr/LICENSE).
