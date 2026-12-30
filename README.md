# Wren

Hold a shortcut, talk, and the text lands wherever the cursor is. Speech is recognized on this Mac with
[TinyASR](https://github.com/dkaraush/tinyasr); no audio is sent anywhere.

- Works in every app, with a small floating pill that shows only the waves
- 73 languages to download, several at once. Wren can hear which of yours you are speaking, or you choose it in the
  window or the menu bar
- A dictionary for names, short forms and long phrases
- A history of what was said, kept on this Mac, which can be turned off

## Run

Needs Rust, Node, and the Xcode command line tools. macOS only for now.

```bash
npm install
npm run tauri dev
```

`npm run tauri build -- --bundles app` makes the app, in `src-tauri/target/release/bundle/macos`.

macOS ties the Accessibility permission to one exact build. After building again, remove Wren from the list in System
Settings, under Privacy & Security, Accessibility, and allow it once more. Signing with a developer certificate
(`signingIdentity` in `src-tauri/tauri.conf.json`) avoids that. Under `tauri dev`, both permissions belong to the
terminal.

## Layout

In `src-tauri/src`:

- `dictation.rs`: one dictation from start to end, on one thread
- `shortcut.rs`, `pill.rs`, `system.rs`: the global shortcut, the floating pill, permissions and typing into other apps
- `engine.rs`, `audio.rs`, `transcript.rs`: the recognizer, the microphone, and the text built from the two
- `language.rs`: detecting the spoken language. It is decided after 2 seconds of speech and checked once more after 8
  or at the end; if that changes it, the text starts over from the kept audio
- `dictionary.rs`, `store.rs`: the user's words, settings and history, stored as JSON in
  `~/Library/Application Support/dev.redot.wren`
- `catalog.rs`, `downloads.rs`: the languages, and fetching their models

The windows are in `src` (TypeScript and Preact). `src-tauri/resources/models` has the three small models every
language uses: voice detection, language detection and paragraphs. `src-tauri/vendor/tinyasr` is the TinyASR source.

## Test

```bash
cd src-tauri && cargo test
```

The speech tests use the macOS `say` command and download the English and Arabic models on the first run. To try a
debug build without speaking, set `WREN_PCM` to a file of raw 16-bit mono 48 kHz audio; it is played in place of the
microphone.
