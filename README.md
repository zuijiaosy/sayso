# Sayso · 顺口说

**English** | [简体中文](README.zh.md)

_Your say-so, on screen._

Local-first voice input for macOS. Hold Fn and talk, clean text lands at your cursor. Hold Fn + Left Shift and talk in Chinese, English comes out.

Website: [sayso-app.pages.dev](https://sayso-app.pages.dev) · Download: [latest release](https://github.com/zuijiaosy/sayso/releases/latest)

Forked from [Handy](https://github.com/cjpais/Handy) (MIT). Recording, global hotkeys, the non-activating overlay, reliable paste and model management come from there. Translation mode, text-model cleanup, the dictionary and cloud recognition are new.

<p align="center"><img src="docs/images/dictation-demo.gif" width="760" alt="Dictation demo: hold Fn and talk, the overlay capsule shows a waveform, the cleaned-up text lands in the chat box; then the same in translation mode"></p>

<p align="center"><sub>Hold to talk → recognizing → cleaning up → the text lands at your cursor. Then Fn + Left Shift: speak Chinese, English comes out.</sub></p>

## Screenshots

<table>
  <tr>
    <td width="50%"><img src="docs/images/home.png" alt="Home page: tagline, weekly stats and the two shortcuts"><br><sub><b>Home</b>: Fn to dictate, Fn + Left Shift to translate, this week's numbers</sub></td>
    <td width="50%"><img src="docs/images/models-text.png" alt="Models page, text model tab: provider, API key and cleanup mode"><br><sub><b>Text model</b>: DeepSeek by default, any OpenAI-compatible endpoint; cleanup off / local / fix / polish</sub></td>
  </tr>
  <tr>
    <td width="50%"><img src="docs/images/models-asr.png" alt="Models page, speech recognition tab: local models list"><br><sub><b>Speech recognition</b>: local Qwen3-ASR by default, or cloud providers</sub></td>
    <td width="50%"><img src="docs/images/dictionary.png" alt="Dictionary page with preferred spellings"><br><sub><b>Dictionary</b>: preferred spellings for names and terms</sub></td>
  </tr>
  <tr>
    <td width="50%"><img src="docs/images/history.png" alt="History page with a detail sheet: raw transcript, final text, models and tokens"><br><sub><b>History</b>: raw transcript, inserted text, models used and token counts</sub></td>
    <td width="50%"><img src="docs/images/usage.png" alt="Usage page: tinted metric cards and a 20-week activity grid"><br><sub><b>Usage</b>: characters, speaking speed and a 20-week activity grid</sub></td>
  </tr>
  <tr>
    <td colspan="2"><img src="docs/images/settings-dark.png" alt="Settings in dark mode"><br><sub><b>Settings</b>, dark mode: autostart, translation target, mic, overlay position</sub></td>
  </tr>
</table>

Every screen above can be clicked through in the browser: [try the app online](https://sayso-app.pages.dev/#try).

## Features

| Feature                | Notes                                                                                                                                                                                                                                                    |
| ---------------------- | -------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| Dictation              | `Fn`. Tap to start, tap to stop. Or hold to talk, release to finish.                                                                                                                                                                                     |
| Translation            | `Fn + Left Shift`. Target language switches from the overlay. Hold Fn then add Left Shift to turn a running dictation into a translation.                                                                                                                |
| Scene dictation        | `Fn + Left Option`. Cleans up with your own scene prompt (e.g. customer replies), separate from everyday dictation. Hold Fn then add Left Option to switch a running dictation.                                                                          |
| Rewrite selection      | On macOS, select up to 8,000 characters and speak an instruction with `Fn + Left Control`. You can also add Left Control while holding Fn. If the selection changes, Sayso copies the result.                                                            |
| App rules              | On macOS, Personalization sets cleanup and extra instructions per app for everyday dictation. Removing final periods from short sentences also applies to scene dictation.                                                                               |
| Recovery               | Retry recognition in the overlay or transcribe saved audio again from History with its original app and mode (except rewrites). General settings offer 5, 10 (default), 30 minutes or unlimited. At the limit, recording stops and transcription starts. |
| Overlay                | Black pill at the bottom of the screen: ✕ cancel, live waveform, ✓ done. Never takes focus from the field you are typing into.                                                                                                                           |
| Recognition            | Local Qwen3-ASR 0.6B (offline, 30 languages, auto language detect). SenseVoice still available. Cloud: Alibaba `qwen-audio-4-asr` (default), StepFun `stepaudio-2.5-asr`, Zhipu `glm-asr-2512`.                                                          |
| Text model             | DeepSeek `deepseek-flash` (thinking off), Alibaba Cloud, SiliconFlow, or any OpenAI-compatible endpoint.                                                                                                                                                 |
| Cleanup                | Off / local cleanup / fix only / polish (default). Local rules remove isolated fillers, merge repeated phrases and handle explicit corrections without a text model.                                                                                     |
| Quick phrases          | Set a trigger and multiline expansion under Personalization → Quick phrases. Only a whole ordinary dictation triggers expansion. The expansion skips cleanup.                                                                                            |
| Learn from corrections | Opt in on the macOS Dictionary page. Sayso can learn one short correction after pasting ordinary or scene dictation. Remove individual pairs or clear the list.                                                                                          |
| Dictionary             | Preferred spellings for names and terms. Import and export as text.                                                                                                                                                                                      |

## Where your data goes

| Setup                                            | Audio       | Text                                     |
| ------------------------------------------------ | ----------- | ---------------------------------------- |
| Local recognition, everyday cleanup off or local | stays local | stays local                              |
| Local + DeepSeek or similar                      | stays local | transcript + matching dictionary entries |
| Cloud recognition                                | uploaded    | depends on your text-model setting       |

- Quick phrases are stored in plain text locally. Never store passwords. Expansions stay out of text-model requests and appear in local history. Cloud recognition still uploads the audio of the trigger.
- When learning is enabled, Sayso checks just the inserted range for up to 20 seconds. The last 200 correction pairs are stored locally, without field snapshots. Correct spellings can be included in dictionary hints sent to a cloud text model. Turning learning off keeps the list but stops observation, replacements and hints.
- Rewrite sends the selected text, spoken instruction and dictionary hints to the configured text model even when everyday cleanup is off. With a cloud text model, these leave the device. History stores the instruction and result. Sayso keeps the source selection in session memory only. When an app lacks accessibility support for reading selected text, Sayso temporarily copies it through the clipboard and restores the previous contents.
- History stores the target app’s bundle ID locally to apply its current rules when transcribing again.
- No silent cloud fallback. If local recognition fails, it fails.
- A failed translation never inserts the original. You get Retry and Copy original.
- Polish falls back to local cleanup when the model is missing or fails. Fix-only and scene dictation fall back to the transcript with dictionary replacements.
- API keys sit in plain text in `~/Library/Application Support/com.sayso.desktop/settings_store.json`. Keychain is on the list.

## Install

1. Build or download `Sayso.app`, drop it in Applications.
2. GitHub Actions builds are not notarized. Check the download came from this repo, then clear quarantine:

   ```bash
   xattr -cr /Applications/Sayso.app
   ```

3. Grant **Microphone**, **Accessibility** and **Input Monitoring** when asked.
4. System Settings → Keyboard → "Press 🌐 key to" → **Do Nothing**. Otherwise Fn also cycles input sources.
5. Pick recognition: download Qwen3-ASR 0.6B (~811 MB), import an existing sherpa-onnx SenseVoice int8 folder, or go cloud.
6. For cloud text-model cleanup, translation or rewrite, add an API key under Models → Text model and hit Test.

### Updating

Settings → About → **Check for updates** opens the newest installer from GitHub; install it over the old copy. Every macOS build after 0.2.0 is signed with the same self-signed "Sayso Release" certificate, so an update keeps its Microphone, Accessibility and Input Monitoring grants (coming from 0.2.0 or earlier, grant them once more). Every push to `main` builds and publishes a new release automatically (`.github/workflows/release.yml`; the patch number counts up, `[skip release]` in the commit message skips it). Maintainers: the certificate lives in `~/.sayso-signing/`, never in the repo; local builds sign with `scripts/macos-signing.sh bun run tauri build`, and CI reads it from the `SAYSO_SIGNING_P12` / `SAYSO_SIGNING_P12_PASSWORD` secrets.

## License

MIT, see `LICENSE`. Third-party components and model weights: `THIRD_PARTY.md`.
