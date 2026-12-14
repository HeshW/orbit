# Feature: Storage (v1.8)

A Storage view (05, key 5) that answers "what fills this drive". It replaces Optimize >
Cleanup > Biggest folders; Cleanup keeps one link to it. Read only: nothing is deleted.

## Using it

- A button per drive shows used and free space; clicking it measures the drive. A folder can
  also be typed.
- The folder list and the disk map (`disk-map.md`) show the same folder side by side (stacked
  below 1100 px). Click a row or a box to look inside; the breadcrumb, Up and Backspace go back.
- "Open folder" / "Open in Explorer" opens a folder in File Explorer.
- The Largest files tab lists the 100 biggest files under the measured folder or drive, with
  name, folder and size; "Open folder" shows the file in File Explorer. It comes from the same
  scan (both methods), kept in a 100-entry heap, links and junctions not followed. In a folder
  opened from a parent's scan it keeps the parent's list and names it.
- Without administrator rights a note says measuring is slower and offers Restart as
  administrator (`fast-folder-sizes.md`).
- Palette: "Storage" (Go to).

## Files

`ui/js/views/storage.js`, `ui/css/views/storage.css` (rows, map and progress reuse the `cl-`
styles in `optimize/cleanup.css`), `ui/js/views/optimize/treemap.js`. No new command:
`cleanup_drives`, `cleanup_folder_sizes`, `cleanup_cancel`, `open_location`.

## Users

The Users view moved out of the number keys: its sidebar item and palette entries appear only
when two or more people are signed in (checked at start and every 30 s).

## Checked

`tests/ui-smoke.mjs` "storage", against the mock backend. Not checked on a real PC.
