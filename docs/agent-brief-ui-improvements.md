# UI improvements brief

This brief turns a list of 15 change requests into work an agent can pick up. The numbers match the original list (item 5 was skipped there).

## Context

- Work on the fork `emanuellikesdesign/glide-clean-speech`, on a branch from its `main`. Never commit to the original Glide repository. Leave the website in `site/` alone.
- Existing projects must open and render as they do today. New settings get defaults so old project files keep loading.
- The editor is built with egui. The floating teleprompter is a separate native AppKit window (`src/app/prompter.rs`), and its scroll tracking lives in `src/engine/prompter.rs`.
- Screenshots and demos come from the synthetic recordings and `glide snapshot`, never from a real desktop. The snapshot tool can fake the microphone level for the teleprompter.
- Each change ships with what the repository's `AGENTS.md` asks for: tests, `scripts/selftest.sh`, before and after snapshots in `.artifacts/`, and a clean `git diff --check`.

## Suggested order

1. Small fixes that later work depends on: items 1, 12, 16, 9 and 6.
2. The shared modal design: item 2.
3. The teleprompter: items 4, 7, 8, 13 and 15.
4. The editor and audio: items 3, 10, 11 and 14.

Open one pull request per group so each can be reviewed and merged on its own.

## Shared controls

### 1. A proper dismiss button

Today the just-recorded banner closes with the Chunk "X" icon (`widgets::icon_button(ui, widgets::Icon::X, …)` in `src/app/editor.rs`). The user finds that icon ugly.

Build one dismiss button and use it everywhere something can be closed:

- A round 20 pt target with a thin two-stroke cross drawn for this app, not taken from the Chunk pack.
- A quiet fill on hover and a pointing-hand cursor.
- An accessibility label ("Dismiss" or "Close").

Put it in `src/app/widgets` with the other shared controls.

Done when no Chunk `Icon::X` is used as a dismiss control, and the banner and every dialog from item 2 show the same button in light and dark.

### 2. One design for all modals

Today each dialog is built on its own: the Mistral key dialog (`src/app/key_settings.rs`), the export dialog (`src/app/export_dialog.rs`), the area and window recording overlays (`src/app/mod.rs`) and the just-recorded banner (`src/app/recbar.rs`). Title style, spacing, button order and closing behavior differ between them.

Build one shared modal in `src/app/widgets` and move every dialog onto it. Do not wait for design options: build from this brief and show before and after screenshots in the pull request.

- A title, an optional description, then the content.
- One action row at the bottom. The primary action sits on the right, secondary actions to its left. A destructive action uses the warning color and is never the primary action.
- The editor behind the modal dims and cannot be clicked.
- Esc closes the modal when nothing is running. Enter runs the primary action. Keyboard focus moves into the modal and returns to what was focused before.
- One corner radius and one set of paddings, taken from the theme.
- A modal that must not close yet (an export or a transcription in progress) says so instead of hiding its buttons.

Done when all four surfaces use the shared modal, the keyboard rules hold for each of them (covered by tests), and snapshots of each dialog show the same title, spacing and action row in light and dark.

### 12. Button labels sit at the vertical center

Today labels in shared buttons sit slightly above the center. The text box is centered, but it reserves more space below the baseline than above. The offset also differs between text-only buttons and buttons with an icon (`text_button` in `src/app/widgets/buttons.rs`).

Center labels on their visible glyphs instead, for every shared button, including toolbar buttons and menu rows.

Done when a test measures the glyph bounds of representative labels ("Record", "Ag", "Cancel", "123") and finds equal space above and below within 0.5 pt, and before and after crops at 2x confirm it.

### 16. White values and units inside fields

Today some numeric controls show their value or unit (px, %, x) at the right edge of the field in gray.

Draw the value and its unit in the primary text color in every numeric control, number fields and sliders alike. The title of a field keeps its secondary color.

Done when a snapshot of the Background and Camera panels shows no gray digits or units inside a field, in light and dark, and the contrast test still passes.

### 9. Padding and inset change on their own

Today the app changes Padding by itself. When the background, its blur or the shadow changes while Padding is 0 %, `Style::reveal_background` (`src/project/model.rs`) sets Padding to 8 % and the corner radius to 12 px, and only shows a status message afterwards. To the user this looks like changing the gradient resets Padding and Inset.

- Changing the gradient, its colors, its angle or the background type must never change Padding, Inset, Radius or the inset color.
- If Padding is 0 % and the background cannot be seen, show an inline hint with a button that sets Padding to 8 %. Let the user decide.
- Reproduce any other wrong behavior in Padding and Inset and list each one with a before screenshot before fixing it.

Done when a regression test changes the gradient at Padding 0 % and finds Padding, Inset and the radius unchanged, and every reproduced case has a before and after pair.

### 6. Panels show and hide smoothly

Today clicking the active sidebar tab hides the inspector and clicking another tab shows it again (`inspector_hidden` in `src/app/editor.rs`). The canvas changes size in a single frame.

Animate the change:

- The inspector fades and slides over about 200 ms with an ease-out curve, using the helpers in `src/app/motion.rs`.
- The canvas and the timeline resize continuously while it happens.
- Controls inside the inspector take no input while they move.
- Reduce Motion shows and hides the panel without animation.

Done when frames captured during the animation show no single-frame jump, and the existing inspector tests still pass.

## Teleprompter

### 4. Pause button, microphone indicator and script badges

Three changes to the floating teleprompter.

**Progress around the pause button.** Draw a ring around the pause button that fills as the script is read, using the tracker's progress. The ring is dim until reading starts. The button keeps its size and position. With Reduce Motion the ring moves without animating.

**Microphone indicator.** Today only the status line shows whether the microphone works ("Speak to scroll", "Scrolling", "Mic unavailable"). Add a soft glow behind the text that brightens with the live microphone level, so it is obvious when the microphone is live and tracking. It dims when the microphone is muted or unavailable. The text must stay readable above it (a contrast ratio of at least 4.5:1).

**Script badges.** Let the script use a light markup, shown as badges in the script field and in the teleprompter window. A badge is a small rounded pill with white capital letters: gray for a pause, blue for slow or fast. The reference image shows "It's one payment. PAUSE 2 No subscription." followed by "SLOW And every update is included."

| Markup | Badge | Behavior while reading |
| --- | --- | --- |
| `[pause 2]` | PAUSE 2 | Scrolling waits 2 seconds at this point. Speaking starts it again sooner. |
| `[slow] … [/slow]` | SLOW | The passage scrolls slower (0.75x) until the closing tag. |
| `[fast] … [/fast]` | FAST | The passage scrolls faster (1.3x) until the closing tag. |
| `*word*` | none | The word is bold and in the accent color in the teleprompter. |

- Badge text is not counted as script words, for voice tracking or for the duration estimate.
- Markup that is unknown or left open is shown as plain text and is never removed.
- The script is saved as plain text with the markup in it, so it stays portable.

Done when the parser has unit tests for nested, unclosed and unknown markup, the script field and the teleprompter window show the badges as in the reference image, the tracker applies the pause and speed changes (tests in `src/engine/prompter.rs`), and snapshots show the ring and the glow at low and high microphone levels.

### 7. Swap the position pad and the Scrolling section

Today the Teleprompter settings panel shows the script, then the position pad (the 3 by 3 grid that places the window on screen), then the Scrolling section (`script_settings` in `src/app/home.rs`).

Swap those two. The Scrolling section (Trigger and Speed) comes right after the script, and the position pad follows it. Nothing else in the panel moves.

Done when a snapshot of the panel shows the new order, and the existing tests for the position pad and the scrolling settings still pass.

### 8. Teleprompter background blur

The settings panel already has an Opacity slider for the teleprompter window (25 % to 95 %), next to Text size.

- Add a blur setting for what is behind the window, from 0 to 60 px.
- Offer both settings in the teleprompter window's own options menu as well, so they can be changed while reading.
- Save them with the other teleprompter settings.

Done when both settings apply while the window is open, the text stays readable at the lowest opacity, and a before and after pair shows the blur.

### 13. A focused script editor with a duration estimate

Today the script is typed into a small field in the Teleprompter panel.

- Add a Focus button that opens the script in a large editor covering the editor canvas, with nothing else on screen and the badges from item 4 shown.
- Show how long the script takes to read: the number of words divided by the reading speed in words per minute, plus the pauses. The reading speed defaults to 150 words per minute and can be changed.
- Show the estimate under the small field as well as in the focused editor.
- Esc or a Done button returns to the editor and keeps the script.

Done when the estimate matches the word count, speed and pauses (covered by a test), and snapshots show the focused editor in light and dark.

### 15. Scrims while scrolling

Add fades at the top and bottom edges of the scrolling text in the teleprompter window, so lines fade out as they reach the edges. The timeline's scroll fades (`widgets::scroll_with_fades_on`) are the reference.

Done when lines fade at both edges, the line being read is never faded, and no fade covers the controls.

## Editor and audio

### 3. Caption editing

Today each caption line is a row with a start time and a one-line text field (`caption_lines` in `src/app/inspector.rs`). The rows sit in the narrow inspector column, the fields are small, and the sections around them fold away, so editing many lines means scrolling and unfolding.

Redesign caption editing for working through many lines. Do not wait for design options: build from this brief and show before and after screenshots in the pull request.

- A wide editing surface, not the narrow inspector column.
- One line per caption with its time and its text, with no folded sections between the lines.
- Enter moves to the next line. Going back to an earlier line stays possible.
- A warning on a line that has too many words for its duration.
- Focusing a line shows that moment in the preview.
- Editing keeps the line's timing, as it does today.

Done when the agent's own before and after snapshots show the same ten lines being edited with less scrolling and no folded sections, existing caption edits still save (`edit_line` tests), and the contrast and widget tests pass.

### 10. Three built-in presets

Today the Presets menu in the editor toolbar starts empty ("No presets yet"). Users save their own styles to `~/Library/Application Support/Glide/presets` (`src/project/presets.rs`).

- Ship three presets that are always in the list and sit above the user's own.
- Built-in presets cannot be deleted or overwritten.
- Users add and delete their own presets as they do today.

The agent designs the three built-in presets. They should be clearly different from each other and use features the app already has.

Done when a fresh install lists the three built-in presets, applying one changes the whole style, and the existing preset tests pass.

### 11. Voice keeps its pitch at any speed

Today audio for a slice played at 2x speed is resampled (`retime` in `src/export/audio.rs`), which raises the pitch. Speech sounds like a chipmunk.

Keep the pitch when a slice's speed changes, in the export and in the editor preview. From 0.5x to 2x, the pitch of a steady tone should stay within one semitone of the original.

Done when a test exports a steady tone at 1x, 1.5x and 2x and finds the same pitch within one semitone, the export does not get measurably slower (report the before and after export time for the synthetic recording), and there is a short exported sample for listening.

### 14. Audio waveform in the main track

Today the main track shows one block per kept slice with a label. Audio is not visible on it, and a split happens at the playhead (`Editor::split`).

Draw the audio waveform of the recording inside the blocks of the main track, following each block's timing and speed. Splitting stays as it is today, at the playhead.

Done when the waveform lines up with the sound at any zoom level and after a speed change, it stays readable on short blocks (no waveform below a minimum width), and the track can still be split at the playhead.
