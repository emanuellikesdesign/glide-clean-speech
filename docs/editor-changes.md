# Editor changes

This report covers the editor refinements added after `06c7b56`, including the later selection fix and consistency pass. All work is in one commit on `agent/shadow-control-1229a`.

## Changes

### Timeline and transport

- Speech rows now use the standard 36 pt track height, with matching chip geometry.
- Added a **From the beginning** button beside Play. It seeks to zero, keeps the current playback state, and returns a paused timeline to the playhead.
- Removed the separator between Split and the add commands. Split, Add zoom, Add mask, and Add camera keep even 8 pt gaps.
- Renamed the add command to **Add camera** and kept the same label, icon, tooltip, and compact Add menu entry.
- Moved ruler timestamps down inside the existing ruler padding and adjusted major ticks, minor ticks, and the playhead handle around them.
- Voice-overs now sit in a separate blue **Voice-over** track instead of drawing a yellow strip across the bottom of the selected clip. Lane packing handles overlapping narration, and the selected clip keeps one complete outline. Voice-over blocks can be selected, dragged along the timeline, and deleted from the inspector, timeline context menu, or keyboard; selecting one shows its volume and playback timing in the inspector.
- Zoom blocks now use **Cursor** for cursor-follow mode, matching the inspector.

### Inspector and controls

- Right-panel scrolling uses floating bars with a fixed 12 pt gutter. Content width and position stay fixed when the bar appears or disappears, and the bar remains draggable at narrow widths in both themes.
- Removed the camera aspect picker. The rounded-rectangle shape now comes last and exposes independent **Width** and **Height** controls from 25% to 200%.
- Camera settings are split into separate **Size** and **Position** sections. Legacy camera aspect data remains readable for older projects.
- Rebuilt voice modulation as **Masculine / Natural / Feminine** presets at −3, 0, and +3 semitones, plus editable **Pitch** and **Warmth** controls. Warmth adds a gentle low-pass blend to microphone and voice-over audio only; music and system audio bypass it.
- Export now exposes keyframe interval from 1 to 60 seconds and AAC stereo bitrate from 64 to 320 kbps for H.264 and HEVC MP4 exports. ProRes keeps the 192 kbps default. The dialog warns when a size target is infeasible, and a retry that still exceeds the target reports the saved file size.
- Cursor and Clicks preview tiles share fixed dimensions, image areas, label offsets, and selected-state painting.
- Renamed **Follow mouse** to **Cursor** in zoom controls.
- **Delete mask** now uses the same full-width button treatment as **Done**. Other selection delete actions keep their icon-text buttons.
- Cursor preview thumbnails follow the playhead and share artwork lookup with rendering. Changing the cursor style invalidates cached thumbnails and rendered textures. Unsupported vector shapes keep the recorded pointer.
- Sliders no longer paint an active track fill at zero.
- Controls that depend on a disabled toggle are hidden without clearing their saved values:
  - Camera shape, dimensions, size, position, effects, and shadow when Show camera is off.
  - Cursor style, movement, and visual click settings when Show cursor is off. Click sounds stay available.
  - Tilt when cursor smoothing is Off.
  - Idle, loop, and freeze subcontrols unless their parent toggle is on.
  - Caption text size when Show captions is off; caption editing stays available.
  - Keystroke options when Show keystrokes is off.
  - Zoom settings when Enable zoom is off.
  - Export encoder fields outside H.264/HEVC MP4.

### Control family harmonisation

- The shadow stage, crop box, position grid, and position pad now share one canvas treatment: `field` fill, 8 pt corner radius, a 1 pt inside `control_border` stroke, and an outer 1.5 pt `accent_line` focus ring at a 2 pt offset.
- The crop box gained the missing outer border, and its four percentage fields now use the same `control` fill, hover blend, pressed blend, and accent focus border as the rest of the inspector.
- Circular anchors and handles use one knob geometry: 9 pt fill dot, 2.5 pt center dot, and an 11 pt ring at 1.5 pt. Selected anchors and the shadow drag handle share the accent fill and `ON_YELLOW` center; idle anchors stay neutral.
- The position pad is now 96 pt square to match the position grid's height, uses the same 18 pt anchor inset, hides guide dots beneath the drag handle, and accepts keyboard focus with arrow-key nudging.
- Mask **Position and size** now uses the same draggable position pad with X/Y fields as Manual zoom **Focus**, followed by Width and Height fields. Resizing a mask keeps its position inside the frame.
- Shared `ControlCanvas`, `Knob`, `position_editor` and `position_and_size_editor` components in `src/app/widgets.rs` back the shadow stage, crop box, position grid, position pad, zoom Focus and mask bounds.

### Download page

- Updated the timeline card with the rewind button, voice-over row, and current labels: Clip, Zoom, Mask, Voice-over, Add zoom, Add mask, and Add camera.
- Replaced the old pitch-slider copy with voice presets plus pitch and warmth.

### QA follow-up fixes

- Fixed scrollbar drag hit-testing across three widths and both themes.
- Fixed paused rewind behavior and responsive toolbar keyboard focus.
- Fixed stale cursor preview textures, Ripple strength resets, and unsupported pointer artwork.
- Fixed camera dragging on an axis with no spare room, thick camera borders producing non-finite texture coordinates, and rounded-camera crop updates.
- Clamped AAC bitrate inputs to the encoder's supported range and handled saved files above a size target.
- Kept the first warmth step close to bypass and preserved bit-exact neutral processing.

## Requirements audit

| # | Request | Status | Evidence |
| - | ------- | ------ | -------- |
| 1 | Equal Speech track height | Pass | `SPEECH_H = TRACK_H`; `speech_chips_match_the_standard_track_row`; release screenshot. |
| 2 | From the beginning button | Pass | `Command::FromBeginning` seeks to zero and preserves playback state; transport dispatch test. |
| 3 | No Split separator | Pass | Separator drawing removed; toolbar spacing tests. |
| 4 | Add camera label | Pass | `ADD` label and page card use Add camera; transport test. |
| 5 | Lower ruler timestamps | Pass | `RULER_TOP_INSET` and tick ranges; ruler clearance test and screenshot. |
| 6 | Stable panel scrolling and padding | Pass | Floating scroll style, fixed gutter, constant-width multi-frame test and drag QA. |
| 7 | No aspect picker; rounded rectangle last; Width and Height | Pass | Shape order, removed picker, rounded dimension controls, model and camera tests. |
| 8 | Separate Size and Position sections | Pass | `camera_look` sections and native camera screenshot. |
| 9 | Voice presets, extra modulation, codec controls | Pass | Inspector presets and Warmth, export fields, model/writer/audio tests and synthetic exports. |
| 10 | Aligned Cursor and Clicks tiles | Pass | Shared preview card geometry and label-offset test; light/dark screenshots. |
| 11 | Follow mouse renamed to Cursor | Pass | Inspector segmented control, timeline mode label, absence test. |
| 12 | Delete mask matches Done | Pass | Shared full-width panel action; button geometry test and mask screenshot. |
| 13 | Cursor type updates | Pass | Playhead-based preview key, shared artwork resolver, renderer cache test, preview pixel test. |
| 14 | No yellow slider fill at 0% | Pass | Conditional active fill and zero-fill painting test. |
| 15 | Hide dependent controls | Pass | Conditional sections and saved-value preservation test. |
| - | Selected clip appearance | Pass | Separate Voice-over track; selected/unselected light/dark snapshots; timeline layout test. |

## Verification

- Rust unit and integration suite: 247 unit tests passed, 2 ignored; 20 integration tests passed.
- Release app built with `scripts/build.sh`; `scripts/selftest.sh` passed all five groups: cargo tests, synthetic MP4/GIF export, background checks, synthetic phone recording, and GUI frames.
- Site: `npm run check` reports 0 errors and 0 warnings; `npm run build` passes; Svelte autofixer reports no issues.
- Download page preview checked at 1440 px and 390 px in light and dark. `/download` returns a 302 to the latest release asset.
- Visual evidence is in `.artifacts/ui-revisions-20261230/`: native light/dark tab and selection snapshots, site full-page and timeline card captures, and export/audio artifacts. Control family before/after captures are in `.artifacts/family-20261230/`.

## Limitations

- Verification used synthetic recordings and generated audio. No physical microphone listening test or real desktop recording was performed.
- The app build is ad-hoc signed for local testing.
