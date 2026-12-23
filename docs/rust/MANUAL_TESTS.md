# Manual tests (interactive windows)

The window tools can't be compared automatically. Use a copy of a run. Check on macOS and on
Windows (arrow keys, German keyboard layout for `?`).

## hb possession-label

`hb possession-label --run R --start 60 --end 90`

1. Window "hb possession-label" appears; resizing keeps the aspect ratio.
2. Click on a player → "halter (Weg N)", next second; click beside → "frei" with a circle.
3. `p` → pause, `?` → unclear.
4. Left/right arrow and `a`/`d` jump ±1 s; `,`/`.` shift the view ±1 frame.
5. Space plays 2 s, any key stops.
6. `n` jumps to the next open second.
7. `z` zooms; a click in the zoom hits the right spot.
8. Clicks in the side bar are ignored.
9. `q`, Esc and closing the window end the tool; possession_gt.csv is written and the summary printed.

Automated checks done: rendered UI frames in 5 states pixel-identical to Go, possession_gt.csv
byte-identical, CLI/error paths identical.

## hb annotate

`hb annotate --run R` (on a copy, ideally after `hb propose`)

1. Window "hb annotate" appears; resizing keeps the aspect ratio. The side bar shows the court
   sketch, the point list and the key help.
2. Left/right and `a`/`d` switch keyframes (wrapping); `n`/`p` switch the catalogue point; a
   click in the list selects a point.
3. Left click in the image → "gesetzt: NAME", the magnifier follows the mouse. Dragging a point
   → "verschoben".
4. Delete and Backspace remove the point under the mouse; `k` toggles control point (square, "[K]").
5. Suggestions are magenta with "?". Space → next suggestion with magnifier; Enter and `j` confirm.
6. `v` hides/shows suggestions from the calibration; `s` → "gespeichert".
7. `q`, Esc and closing the window end the tool; annotations.json is written and
   "N Zuordnungen gespeichert in …" printed.

Automated checks done: 6 UI states pixel-identical to Go (same decoded keyframe pixels),
annotations.json byte-identical, CLI/error paths identical.

## hb shots

`hb shots --run R` (on a copy)

1. Window "hb shots" appears; resizing keeps the aspect ratio. Side bar: goal x/n, window,
   frame/status, release/ball, counters, anchors, key help.
2. Left/right and `a`/`d` ±1 frame, `A`/`D` and `,`/`.` ±10 frames, `j`/`l` ±1 s; `n`/`p`
   switch the goal (wrapping).
3. `w`, then click: magnifier follows the mouse; then "Abwurf bei (x, y) m", green circle and cross.
4. `b`, then click: "Ball: Tor …"; a click beside the goal shows the red UNPLAUSIBEL box (gone
   after 6 s). Clicks in the side bar are ignored.
5. `t`, digits, Backspace, Enter sets an anchor ("Anker mm:ss bei … s"); a contradicting anchor
   gives a red warning. Delete/Backspace removes the nearby anchor.
6. `x`, then 1–4 skips the goal with a reason; `r` reopens it; Esc cancels a mode ("abgebrochen").
7. `q` and Esc (no mode) and closing the window end the tool; shots.json is written and
   "Tore im Bereich: …" printed.
8. `hb shots --run R --recompute` prints "N Würfe neu berechnet: …" without a window.

Automated checks done: 53 scripted UI actions → shots.json byte-identical, all intermediate
states identical, 8 UI states pixel-identical to Go; CLI/error paths identical.
