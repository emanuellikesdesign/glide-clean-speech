<img src="assets/app-icon.png" width="96" alt="Glide Clean Speech app icon">

# Glide Clean Speech

A screen recorder for macOS that tidies up your speech. Record your screen, and Glide
Clean Speech finds the fillers, hesitations and repeated words in what you said. Each one
becomes a cut you can play, keep or restore. Your original recording stays as it was.

This is an independent fork of [Glide](https://github.com/michaelshimeles/glide), written in
Rust and maintained by [Emanuel Serbanoiu](https://github.com/emanuellikesdesign).

[Install](#install) · [Clean a recording](#clean-a-recording) ·
[Set up speech analysis](#set-up-speech-analysis) · [Build from source](#build-from-source)

![The editor in dark mode. A window recording rests on a purple and blue gradient, with
controls for the background, frame, style and shadow on the right and a timeline below.](docs/screenshots/editor.png)

## What it does

**Clean speech.** Open **Filler words** and press **Analyse**. Glide cuts every filler it
finds, numbers each cut on the timeline and lists it with the time it saves. Play a cut to
hear it, restore the phrase, or undo the whole cleanup with one click.

**Read the transcript.** The transcript scrolls with playback and highlights the current
word. **Review cuts** shows removed phrases struck through, and a click brings one back.
**Final text** shows only what remains. The copy icon in the header copies that text.

**Add captions.** Captions are transcribed on your Mac with
[whisper.cpp](https://github.com/ggml-org/whisper.cpp), so no audio leaves the Mac for them.
Edit any caption line, change the text size, or transcribe the recording again.

**Read from a teleprompter.** Paste a script and it appears in a floating window while you
record. It scrolls on its own when it hears your voice, at a pace you choose, or you can
move through it by hand.

**Shape your voice.** Shift the pitch of your microphone and voice-overs up or down by up to
three semitones, with Masculine, Natural and Feminine presets and a warmth control. Record a
voice-over on top of the video and lower the original sound underneath it.

**Edit the picture.** Glide's editor is all here: zooms that follow your clicks, a redrawn
cursor, backgrounds, shadows and device frames, blur and highlight masks, a camera bubble,
keystroke overlays and style presets.

| Transcript and captions | Filler words |
| --- | --- |
| ![The Transcript tab in dark mode. A caption is drawn at the bottom of the video, the transcript shows removed fillers struck through and the current word highlighted, and a Captions switch sits below.](docs/screenshots/transcript.png) | ![The Filler words tab in dark mode. A summary shows the seconds saved and the number of cuts, and a list shows each filler with the time it saves and a button to restore or remove it.](docs/screenshots/filler-words.png) |

All screenshots on this page come from Glide's synthetic demo recordings.

## Install

### Download the app

The installer is private and available to invited collaborators, who sign in with the GitHub
account that accepted the invitation. GitHub shows a 404 page to everyone else.

1. Open the [latest release](https://github.com/emanuellikesdesign/glide-clean-speech-releases/releases/latest)
   and download the `.dmg` file under **Assets**.
2. Quit any older copy of Glide Clean Speech, open the disk image and drag the app into
   **Applications**.
3. Open the app from Applications and allow **Screen Recording** in System Settings. Grant
   **Microphone** and **Camera** access as well if you want to record them. Restart the app
   if macOS asks you to.

The app needs Apple silicon and macOS 14 or later. It is ad-hoc signed and not notarized, so
macOS blocks its first launch. Check the download before you allow it:

```sh
shasum -a 256 "$HOME/Downloads"/Glide-Clean-Speech-*.dmg
```

Compare the result with the checksum on the release page. If they match and you trust the
download, open **System Settings → Privacy & Security** and click **Open Anyway**.

The latest installer was built on 29 December 2026 from commit `318ed3c`. The editor has been
redesigned since then and differs from the screenshots on this page. To try the current
interface, [build from source](#build-from-source).

### Build from source

You need macOS 15 or later, [Rust](https://rustup.rs) (2024 edition), Xcode and CMake
(`brew install cmake`, used to build whisper.cpp).

```sh
git clone https://github.com/emanuellikesdesign/glide-clean-speech.git
cd glide-clean-speech
scripts/build.sh
open "dist/Glide Clean Speech.app"
```

The build lands in `dist/`. Intermediate build files stay out of the repository, in
`~/.cache/cargo-target/screenstudio-rs`.

Normal builds leave out iPhone and iPad capture. To add it to your own build:

```sh
FEATURES=ios-capture scripts/build.sh
```

To run the tests, use `. scripts/env.sh && cargo test` from the repository folder.

## Clean a recording

1. On the start screen, choose what to record: the whole display, a window, or an area you
   drag out yourself. Press **Record** or use the global shortcut ⌥⇧⌘R.
2. Stop the recording. It opens in the editor.
3. Open the **Filler words** tab and press **Analyse**. The first time, Glide needs a Mistral
   API key and a word timing tool. You set both up once per Mac. See
   [Set up speech analysis](#set-up-speech-analysis).
4. Glide applies the cuts it found and lists them under **Filler words found**. Click a row
   to play across that cut. The undo arrow restores a phrase. The scissors cut a phrase that
   Glide left in.
5. **Restore all** undoes every cut at once, and **Remove all** applies every suggestion.
   **Re-analyse** runs the analysis again and asks before it replaces the list.
6. Open **Transcript** to read the result. Click a struck-through phrase to restore it, or an
   underlined one to cut it.
7. Press **Export**.

Words cut from narration recorded with the video shorten the video and the sound together.
Words cut from a voice-over shorten only that voice-over. **Undo** takes back a cleanup as
one step.

## Set up speech analysis

Speech analysis needs two things: a small tool that times the words on your Mac, and a
Mistral API key. Recording, editing and exporting work without either.

### 1. Install the word timing tool

Install [Python 3.13 for macOS](https://www.python.org/downloads/macos/), then download and
run the setup script:

```sh
curl -fsSL -o setup-alignment.sh https://raw.githubusercontent.com/emanuellikesdesign/glide-clean-speech/main/scripts/setup-alignment.sh
PYTHON=python3.13 sh setup-alignment.sh
```

The script installs NumPy, ONNX Runtime and a quantized
[Wav2Vec2](https://huggingface.co/Xenova/wav2vec2-base-960h) speech model into
`~/Library/Application Support/Glide/alignment-v1/`. It checks the model's checksum and
prints **Installed English speech alignment** when it finishes.

### 2. Add your Mistral API key

1. Sign in to [Mistral Studio](https://console.mistral.ai/api-keys) and create a key.
   Mistral shows the key only once, so copy it before you close the dialog.
   [Mistral's guide](https://docs.mistral.ai/getting-started/quickstarts/studio/activate-and-generate-api-key)
   covers account access and billing.
2. In Glide Clean Speech, click **Settings** in the toolbar or press **⌘,**.
3. Paste the key into **API key** and click **Save key**.

<img src="docs/screenshots/mistral-api-key.png" width="640" alt="The Mistral API key dialog, with an empty API key field and a Save key button, over the recording setup screen">

Glide stores the key in the macOS Keychain and checks it the first time it is used. To
replace or remove the key, open the same dialog. If the `MISTRAL_API_KEY` environment
variable is set, Glide uses it instead of the Keychain entry.

## What leaves your Mac

- **Captions** are transcribed on your Mac.
- **Filler analysis** sends your narration to Mistral. That is the complete voice-over, or
  the complete microphone track when there is no voice-over, including any audio you
  trimmed away. Mistral bills your account. Glide transcribes with
  [Voxtral Mini Transcribe 3.1](https://docs.mistral.ai/models/voxtral-mini-transcribe-3-1)
  and asks [Mistral 5 Nano](https://docs.mistral.ai/models/mistral-5-nano) which phrases to
  cut.
- Glide saves transcripts and Mistral's responses in `~/Library/Caches/Glide/fillers/`, so
  analysing the same audio again works offline. Delete that folder to clear them.
- A `.glide` project stores the full transcript, including the words you removed. Share an
  exported video when you want to share only the final edit.
- Your original recording files are never changed.

## More features

<details>
<summary>Recording, editing, audio and export</summary>

- **Recording**: the display, a window (picked on screen, and followed as it moves) or a
  dragged-out area; system audio and microphone on separate tracks; a camera bubble; a
  countdown; a control bar that stays out of the recording; hide desktop icons and the Dock;
  configurable global shortcuts; a menu bar recorder.
- **Zoom and cursor**: automatic zoom on clicks with spring motion and motion blur, plus
  manual and follow-mouse zooms. The cursor is redrawn at high resolution with smoothing,
  tilt, press feedback and optional click circles and sounds.
- **Styling**: gradient presets, solid colours, your own image or the desktop picture, with
  background blur; padding, corner radius, shadow, inset and crop; aspect ratios; laptop,
  phone and tablet frames; style presets. Every change shows on the canvas and in the
  export.
- **Masks**: blur, pixelate or highlight an area. Glide warns you when content moves under a
  blur or pixel mask and can cut that part of the video.
- **Keystrokes**: an overlay of the shortcuts you press, or every key. Turn on **Record
  keystrokes** before recording and allow Input Monitoring in System Settings.
- **Audio**: separate microphone and system audio tracks, master volume, on-device voice
  isolation (**Enhance voice**), voice-overs with ducking, and background music.
- **Export**: MP4 with H.264, HEVC or ProRes, or GIF. Pick a quality preset or a target file
  size. **Export & copy** puts the result on the clipboard.

</details>

![The editor in light mode, with a camera bubble above the window and zoom and blur tracks on the timeline](docs/screenshots/light-mode.png)

![Recording setup in dark mode, with a live preview, a camera bubble and the record bar](docs/screenshots/recording-setup.png)

`PERFORMANCE.md` has measured recording overhead and export speed. `PROGRESS.md` tracks how
the editor compares with the app it was modelled on.

## Command line

`dist/glide` is the app and a command line tool in one.

```sh
dist/glide                                  # open the app
dist/glide record -t 10                     # record the main display for 10 seconds
dist/glide record --area 200,150,1280,720 --mic
dist/glide synth demo.glide                  # a synthetic project, no permissions needed
dist/glide transcribe demo.glide --engine whisper-small
dist/glide fillers Project.glide --dry-run --select --align  # list possible cuts without saving
dist/glide clean Project.glide               # remove fillers and save reviewable cuts
dist/glide clean Project.glide --restore     # restore the cuts, offline
dist/glide export Project.glide --height 1080
dist/glide export Project.glide --format gif
dist/glide devices                          # displays, windows, cameras and microphones
dist/glide permissions --request
```

`fillers` and `clean` use the same Mistral key as the app. With the editor closed, `clean`
saves the same edits the Filler words tab would. [Speech analysis in detail](docs/speech-analysis.md)
covers the remaining options, the models and their known limits.

## Project layout

- `src/engine`: the model behind every frame. Springs, animation, time mapping, sizes, zoom,
  cursor, camera, captions, masks, device frames and typing detection.
- `src/render`: the wgpu (Metal) compositor.
- `src/capture`, `src/recorder`: screen and audio capture, written to a `.glide` package.
- `src/fillers.rs`, `src/transcribe.rs`: filler analysis and caption transcription.
- `src/app`: the egui interface.
- `site`: the SvelteKit download page. See `site/README.md`.

## Credits

Glide Clean Speech is designed and maintained by
[Emanuel Serbanoiu](https://github.com/emanuellikesdesign).

Glide's behaviour was reverse engineered from Screen Studio using REA and Claude Code (see
`analysis/SCREEN_STUDIO.md`). Glide is not affiliated with or endorsed by Screen Studio or its
authors, and contains none of its code or assets. Glide generates its own wallpapers, cursors,
device frames and click sounds.

- The capture pipeline, app chrome, menu bar and hotkey code build on
  [rec-rs](https://github.com/michaelshimeles/rec-rs) by Michael Shimeles (MIT OR Apache-2.0).
- Captions use [whisper.cpp](https://github.com/ggml-org/whisper.cpp) (MIT) through
  whisper-rs. Whisper models (MIT) are downloaded on first use.
- The Inter typeface is by Rasmus Andersson (SIL Open Font License, see `assets/fonts/OFL.txt`).

License: MIT OR Apache-2.0.
