# Feature: Storage (v1.8)

A Storage view (05, key 5) that answers "what fills this drive". It replaces Optimize >
Cleanup > Biggest folders; Cleanup keeps one link to it. It can move one item at a time to
the Recycle Bin.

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

## Delete to Recycle Bin

"Delete" is on folder rows, the selected map box and Largest files rows. One confirm names the
full path and size. The sizes on screen are reduced afterwards without measuring again. Code:
`src-tauri/src/cleanup/recycle.rs`; every guard is there and runs again at delete time.

Refused:

- Anything but a plain `C:\...` path that is the item's real name: relative, UNC, `\\?\`,
  `\\.\`, `..`, short (8.3) names, streams, trailing dots or spaces, substituted drives.
- Links (junctions, symlinks, cloud placeholders), as the item or anywhere above it.
- Items marked as system.
- Drive roots; `$Recycle.Bin`, System Volume Information and Recovery; Windows, Program Files
  and ProgramData and everything in them; the users folder, profile folders and their AppData,
  Local, Roaming and LocalLow folders themselves; Orbit's install, program and data folders;
  any folder that contains one of these.

Never permanent:

- Before the shell is asked: the drive must be a fixed disk with a Recycle Bin that is on and
  big enough (without a saved size limit, under 5% of the drive), no path in the item may reach
  260 characters, and every folder in it must be readable.
- During: `IFileOperation` with `FOFX_RECYCLEONDELETE` and `FOF_WANTNUKEWARNING`, and a
  progress sink that aborts any delete not marked `TSF_DELETE_RECYCLE_IF_POSSIBLE`. The
  folders above the item are held open so none can be swapped for a link.

Windows itself may remove the oldest things in a full Recycle Bin to make room.

## Files

`ui/js/views/storage.js`, `ui/css/views/storage.css` (rows, map and progress reuse the `cl-`
styles in `optimize/cleanup.css`), `ui/js/views/optimize/treemap.js`,
`src-tauri/src/cleanup/recycle.rs`. Commands: `cleanup_drives`, `cleanup_folder_sizes`,
`cleanup_cancel`, `open_location`, `storage_delete_check`, `storage_recycle`.

## Users

The Users view moved out of the number keys: its sidebar item and palette entries appear only
when two or more people are signed in (checked at start and every 30 s).

## Checked

`tests/ui-smoke.mjs` "storage", against the mock backend. `cleanup/recycle_tests.rs` covers
the refusals; its ignored test recycles a scratch file and folder it made (`cargo test
recycles_a_scratch -- --ignored`). Not checked in the real app.
