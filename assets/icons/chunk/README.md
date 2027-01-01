# Chunk 16px Thick Interface Icons

Glide's interface icons come from the [Chunk 16px Thick Interface Icons](https://www.svgrepo.com/collection/chunk-16px-thick-interface-icons/) collection on SVG Repo (uploaded by Noah Jacobus, public domain).

Each PNG here is a 64×64 white alpha mask rasterized from the 16×16 SVG for tinting at runtime in egui and AppKit. The same SVGs supply `site/src/lib/ui/icons.ts` for the download page demo.

`flashlight.png` is an original Glide mask for the interactive Shadow preview.

These interface icons have individual SVG Repo source records (public domain):

- `align-text-justify.png` — https://www.svgrepo.com/show/535128/align-text-justify.svg
- `camera.png` — https://www.svgrepo.com/show/535246/camera.svg
- `bolt.png` — https://www.svgrepo.com/show/535218/bolt.svg
- `card-stack.png` — https://www.svgrepo.com/show/535248/card-stack.svg
- `command.png` — https://www.svgrepo.com/svg/535321/command
- `comments-slash.png` — https://www.svgrepo.com/svg/535322/comments-slash
- `copy.png`: https://www.svgrepo.com/svg/535325/copy
- `indent.png` — https://www.svgrepo.com/svg/535450/indent
- `cursor.png` — https://www.svgrepo.com/show/535338/cursor.svg
- `volume-high.png` — https://www.svgrepo.com/show/535722/volume-high.svg
- `video.png`: https://www.svgrepo.com/svg/535719/video
- `vector-square.png`: https://www.svgrepo.com/svg/535720/vector-square
- `video-camera.png`: https://www.svgrepo.com/svg/535721/video-camera

The `command`, `comments-slash` and `indent` masks were rendered with resvg 0.51.0 via resvg-py 0.6.0, with transparent pixels normalized to white.

The native `angle-down`, `angle-left`, `angle-right` and `checkmark` masks use a 2-unit stroke on the original 16-unit grid, with square-cut ends and a miter join. The down chevron follows `(2,5) → (8,11) → (14,5)`; rotate it 90° clockwise for left and counterclockwise for right. The checkmark follows `(2,7.5) → (6,11.5) → (14,3.5)`.
