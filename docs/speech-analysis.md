# Speech analysis in detail

How Glide Clean Speech finds filler words, what each command line option does, and where
the results are stored. To set up the Mistral key and the word timing tool, see
[Set up speech analysis](../README.md#set-up-speech-analysis).

## How analysis works

1. Glide sends each complete voice-over to Mistral for transcription. When there is no
   voice-over, it sends the complete microphone track. Trimmed audio is included.
2. New transcriptions use
   [Voxtral Mini Transcribe 3.1](https://docs.mistral.ai/models/voxtral-mini-transcribe-3-1)
   (`voxtral-mini-transcribe-3-1`). Glide passes common English filler phrases as vocabulary
   hints and retries HTTP 429 and server errors after 2, 5 and 15 seconds.
3. [Mistral 5 Nano](https://docs.mistral.ai/models/mistral-5-nano) selects the phrases to
   remove from the transcript. When Mistral answers with HTTP 404, 429 or a server error,
   Glide retries with Mistral Small 4 (`mistral-small-2603`). If a response picks invalid or
   overlapping ranges, or removes more than 25% of a chunk, Glide falls back to fillers it
   flagged locally. The same 25% limit applies to that fallback.
4. The word timing tool runs on your Mac and times each word. Two passes check the word
   boundaries. Glide skips uncertain joins and any range that conflicts with an existing trim.
5. Glide also listens for short voiced sounds between words and lists them as **Hesitation**.
   This detector was tuned on one recording. It can mistake other sounds for fillers, and it
   can miss a hesitation that sits inside a word. Listen to those cuts before you keep them.

Check the text against the recording before you rely on it. Speech recognition can omit
hesitations and repeated words.

## Live narration and voice-overs

Words cut from narration recorded with the video shorten the screen and the microphone
together. Words cut from a voice-over shorten only that voice-over's playback, so the video
length and the other tracks stay in place. The mixer crossfades each speech join over 20 ms.

## Review cuts in the app

Open the **Filler words** tab and press **Analyse**. Analysis runs in the background. When no
cached result matches, Glide sends the complete narration to Mistral first. **Cancel**
discards the result. A request already in flight may still finish.

Click a row to play across its cut. The undo arrow restores the phrase, and the scissors cut a
phrase that Glide left in. **Remove all** and **Restore all** switch the whole list at once. If
you move a cut boundary by hand, the cut becomes a regular trim. Undo and redo treat each
cleanup as one edit.

**Re-analyse** runs the analysis again and asks for confirmation before it replaces the list.
It reuses matching cached responses. The first re-analysis of a project transcribed with an
older model sends the narration to Voxtral Mini Transcribe 3.1 when no matching transcript is
cached. Opening a project with saved cuts does not trigger an upload.

## Edit from the transcript

Open **Transcript** after a cleanup. In **Review cuts**, click struck-through text to restore a
phrase, or underlined text to cut it again. Each edit supports undo and redo, and the edits
remain after you reopen the project. Click a word or a timestamp to seek there. Right-click a
phrase to seek without changing it.

**Final text** shows the narration that remains. The copy icon in the header copies the final
text from either view. The transcript follows playback, and word timings are approximate.
Voice-overs appear in separate sections.

A project with speech cuts from an older build has no word timings. To add them, press
**Load saved transcript** in the Transcript tab, or run the command below with the editor
closed. Both use the word timing tool and need the cached transcript of the original project.
Existing edits stay, and only cuts still saved in that project are marked.

```sh
dist/glide clean Project.glide --transcript
```

## Captions

**Transcribe microphone** in the Transcript tab builds captions from the same
Voxtral transcript, so a recording that has already been analysed needs no second
upload. The word timing tool then times each word, and the result is saved in
`recording/transcript.json`. **Transcribe again** asks before it replaces your
captions and your edits to them. A silent microphone track produces no captions.

With the editor closed, the same transcription runs from the command line:

```sh
dist/glide transcribe Project.glide
```

## Command line

The command line tools use the same Mistral key as the app. Glide never writes the key to a
project or to `settings.json`. Removing the key leaves saved edits and cached results intact.

### List possible cuts

To inspect a recording without editing it, run:

```sh
dist/glide fillers Project.glide --dry-run --select
dist/glide fillers Project.glide --dry-run --model mistral-small-2603
dist/glide fillers Project.glide --dry-run            # timed detection only
```

This sends each complete voice-over, or the complete microphone track when there are no
voice-overs, to Mistral. The project and its captions stay unchanged.

`--select` lets Mistral 5 Nano choose the phrases to remove. `--model` implies `--select`
and lets you compare selection models on the same cached transcript. With neither option,
Glide prints tentative cuts in seconds from the start of each track. Voxtral Mini Transcribe
3.1 provides timestamps for segments only, so this preview needs the word timing tool unless
an older timed result is cached.

To preview the timed edits for English narration, install the word timing tool, then add
`--align`:

```sh
dist/glide fillers Project.glide --dry-run --align --model mistral-small-2603
dist/glide fillers Project.glide --dry-run --align --select --force
```

`--force` undoes existing speech cuts and analyses the audio again from scratch. Alignment
runs on your Mac after transcription and selection. Glide then reports the proposed cuts
without saving anything.

### Apply and restore cuts

With the editor closed, the command line can save or restore the same edits as the app:

```sh
dist/glide clean Project.glide   # optional: --model mistral-small-2603
dist/glide export Project.glide -o cleaned.mp4
dist/glide clean Project.glide --restore
```

`--restore` restores the remaining cuts on your Mac and needs no network access.

## Storage

Glide stores the full transcript, the word timings and the cut decisions in `project.json`,
including the speech you removed. Keep that in mind when you share an editable project. The
original media is unchanged. Preview, export and restore work offline.

Glide keeps transcripts and Mistral's responses per project and request in
`~/Library/Caches/Glide/fillers/`. Delete that folder to clear them.

Opening a cleaned project in an older build can discard the review data when that build saves
the project.
