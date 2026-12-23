# Command line: `hb`

`hb` performs every step of the analysis; the app only calls it. `hb` lists all commands,
`hb <command> -h` the options of one.

- [Workflow](#workflow) · [Coordinates and time](#coordinates-and-time) · [Files of a run](#files-of-a-run)
- [Calibration](#calibration) · [People, ball and goals](#people-ball-and-goals) ·
  [Scenes and clips](#scenes-and-clips) · [Statistics and report](#statistics-and-report)
- [Manual shot capture](#manual-shot-capture) · [Checking and measuring](#checking-and-measuring) ·
  [Steps and state](#steps-and-state) · [Viewer options](#viewer-options)

## Workflow

All results of a match are in one **run directory**. The video is not copied; `run.json` holds its path.

```bash
R=runs/<run>
hb keyframes VIDEO.mp4 --run $R [--start 0 --end 600]
hb annotate   --run $R       # click court points; `hb propose` suggests the rest
hb solve      --run $R       # camera model and accuracy
hb teams      --run $R       # colour groups; confirm the roles in the app or in teams.json
hb track      --run $R       # camera direction per frame
hb detect     --run $R       # people and ball; the longest step, resumes after an abort
hb players    --run $R       # tracks, roles, shirt numbers
hb ball       --run $R
hb scoreboard --run $R       # needs scoreboard.json (set in the app)
hb goals      --run $R       # needs events.csv
hb phases     --run $R       # attacks and interruptions
hb stats      --run $R       # before scenes: they read the defence formations
hb scenes     --run $R
hb report     --run $R
```

`hb new --dir runs --home <team> --guest <team> --date YYYY-MM-DD` creates a run with `match.json`
beforehand. `hb status --run $R` shows the state and the next step. `hb analyze` runs the steps from `detect` on
and measures them.

**A match from several files:** `hb set-video --run $R PART1 PART2 …` joins them to one timeline. If the
camera stood elsewhere from part *n* on, `hb split-camera --part n` starts a separate calibration.

## Coordinates and time

The origin is the centre of the court. *x* runs along the sidelines (−20 = left goal as seen from the
camera, +20 = right goal), *y* along the halfway line (positive away from the camera), *z* upwards. All
values are in metres.

Frame numbers and times refer to the original video. Times are presentation timestamps of the
container. **Do not calculate `frame / fps`:** cameras drop frames, and the error grew to 26 s in a test
video.

## Files of a run

| File | Contents |
|---|---|
| `run.json` | video path or parts, resolution, frame rate, time range, backend and profile |
| `match.json` | teams, date, half length, squad (`roster`), `bench_side`, `scoreboard: "keine"` |
| `events.csv` | course of play from the match report, **with names** |
| `keyframes.json`, `keyframes/`, `panorama.jpg` | key images, camera parameters, visual check |
| `annotations.json` | court points set by hand and suggested |
| `calibration.json` | camera model and accuracy report |
| `poses.csv` | camera direction per frame |
| `teams.json`, `teams_proposal.json`, `teams_samples/` | colour groups and roles, suggestions, examples |
| `detections.csv`, `ball_candidates.csv`, `crops.bin`, `embeddings.bin` | results of `detect` |
| `tracks.csv`, `jerseys.json` | tracks with role and number, all readings |
| `ball.csv`, `flights.json`, `ball_sam3.csv`, `possession.csv` | ball |
| `scoreboard.json`, `scoreboard.csv` | position of the digits, readings |
| `goals.json`, `corners.json`, `phases.json`, `scenes.json` | goals, suggested corners, attacks, scenes |
| `stats/`, `clips/`, `report.html`, `report_teilen.html` | output |
| `scene_edits.json`, `goal_edits.json`, `number_edits.json`, `playlists.json` | manual work in the app |
| `steps.json`, `options.json`, `verworfen/` | state of the inputs, optional steps, discarded results |

`events.csv` has the columns `seq, clock_time, game_time, game_second, kind, side, number, name, team,
score_home, score_guest`. `kind` is `tor`, `7m_tor`, `7m_kein_tor`, `zeitstrafe`, `verwarnung`,
`disqualifikation` or `auszeit`; `side` is `heim` or `gast`. A contradiction in the score stops the
command.

`poses.csv` has the columns `frame, time_s, qw, qx, qy, qz` (rotation court → camera), `pan_deg,
tilt_deg, roll_deg, status, inliers`. The status is `ok`, `interpoliert` or `fehlgeschlagen` (no
rotation).

With `calibration.json` and `poses.csv` other tools can convert positions:

```rust
let geo = hb_geometry::load_calibration("runs/<run>")?;
let (xy, ok) = geo.pixel_to_court(9000, 640.0, 500.0);    // metres
let (uv, ok) = geo.court_to_pixel(9000, -13.0, 0.0, 0.0); // pixels
```

`ok == false` means that there is no position: failed frame, or a line of sight that misses the floor.

## Calibration

`hb annotate` opens a window with a key image, the list of points and a magnifier. Changes are saved at
once.

| Key | Action |
|---|---|
| *←* / *→*, *a* / *d* | previous, next key image |
| *n* / *p* | next, previous court point |
| click, drag | set, move the point |
| *Del*, *Backspace* | delete the point |
| *Space*, *Enter* / *j* | next suggestion, confirm it |
| *k* | control point on, off |
| *v* | show, hide suggestions |
| *s*, *q* / *Esc* | save, quit |

Green circles are estimation points, blue squares control points, red points have a conspicuous error,
magenta points with "?" are unconfirmed suggestions.

- Set at least **8 points in both halves**, better 12, also near the image edges, where distortion is
  largest. Points on the halfway line count for neither half.
- Goal posts are the most reliable, including their **upper edges** (*z* = 2 m). Corners and
  substitution lines are often hidden; do not guess them.
- Mark at least **3 control points**. Confirmed suggestions fit the model by design, so only control
  points clicked independently show the real accuracy.

`hb propose` suggests the remaining points after four clicks, or with `--from <run>` from an already
calibrated match in the same hall. `hb solve` uses only confirmed points and reports whether the mean
error is at most 3 px (at 1280 × 720) and the control points deviate by at most 0.5 m.

`hb overlay` renders a video with court lines, `hb snapshot --at T` single images. Lines are green
(`ok`) or yellow (`interpoliert`). Without lines, the alignment failed (red text) or the frame was not
tracked (white text).

## People, ball and goals

**Roles.** `teams.json` maps every colour group to `heim`, `gast`, `tw_heim`, `tw_gast`, `schiri` or
`verwerfen`. Only `players` reads it, so changing a role later does not repeat detection.

**Shirt numbers.** `hb players` limits readings to `roster` in `match.json`. `number_edits.json` contains
corrections from the app; they take precedence. Running `players`, `goals` and `players` again can
improve numbers, because the second run uses the scorers of the match report.

**Scoreboard.** `scoreboard.json` holds the corners and the position of the digits. For flickering LED
boards, `hb scoreboard` combines several frames automatically; `--pool N` sets the number, `--pool 1`
turns it off. `--dump S` saves the rectified board every *S* seconds.

**Corners.** `hb corners` searches the ball around every goal with SAM 3.1 (`--no-sam`: only existing ball
positions). In the app the step is optional; `hb step --run $R --on corners` switches it on.

**Ball with SAM 3.1.** `hb ball-sam3` uses the embedded helper. `--detect-url` (or `HB_DETECT_URL`) sends the
frames to an *ai-connector* on the same computer instead: a loopback address, or `local` for the running
one. Other addresses are rejected. Uploaded frames remain in the folder of the ai-connector.

**Backend and profile.** `--backend auto|coreml|directml|ort-cpu` and `--profile auto|schnell|mittel|langsam`,
see [detection](detection.md#inference-and-profiles).

## Scenes and clips

`hb scenes` creates `scenes.json` from match report, scoreboard, goals and attacks and applies
`scene_edits.json`. Every scene has start, moment and end in video seconds, title, players by number,
sources, confidence and `needs_review` (confidence below 0.75).

| Kind | Meaning |
|---|---|
| `tor`, `7m`, `strafe`, `auszeit` | from the match report |
| `ueberzahl` | the two minutes after a suspension |
| `angriff` | attack with result and category |
| `ballverlust` | end of an attack without goal, 7-metre throw or penalty |
| `kreuzen`, `eins_gegen_eins` | suggested patterns, always to be reviewed |
| `rueckzug` | how fast a team returned after losing the ball |

Categories of attacks are `konter` (up to 8 s), `zweite_welle` (up to 15 s) and `positionsangriff`, plus
`ueberzahl` or `unterzahl`. Goals also have a shot zone and the opponent's formation
(`gegen_6_0` …). The ten zones are `aussen_links`, `aussen_rechts`, `6m_links`, `6m_mitte`, `6m_rechts` (up
to 9 m), `rueckraum_links`, `rueckraum_mitte`, `rueckraum_rechts` (9 to 13 m), `fernwurf` (from 13 m) and
`7m`, as seen by the shooter.

`hb clips` cuts scenes from the original video:

```bash
hb clips --run $R --kind tor --side heim                        # one video with chapters
hb clips --run $R --kategorie konter --ergebnis tor --einzeln    # one file per scene
hb clips --run $R --keys tor:3,tor:7                             # these scenes in this order
```

Values within a filter are alternatives, several filters must all match. `--sicher` leaves out scenes to
be reviewed, `--before`/`--after` extend each scene, `--ohne-text` omits the caption. Rejected scenes are
always left out. A `.vtt` file with the titles is created too.

## Statistics and report

`hb stats` writes to `stats/`:

| File | Contents |
|---|---|
| `players.csv` | distance, time walking (below 2 m/s), jogging (4), running (5.5), sprints |
| `formations.csv` | defence phases 6:0, 5:1, 4:2, 3:3, 3:2:1, 1:5 or other; share, foremost defender |
| `retreat.csv` | time until the team is back after losing the ball |
| `shots.csv`, `scorers.csv`, `shots_<team>.png` | shots with plausible positions |
| `possession.csv`, `passes.csv`, `flights.csv` | ball; not reliable |
| `heatmap_<team>.png`, `passnet_<team>.png` | images |

`hb report` creates two HTML pages with scenes, shots, running distance and formations. Every scene has a
view of the court from above. They use shirt numbers, not names.

- `report.html` plays the local video. It stays on the computer.
- `report_teilen.html` is the same page without the video, for sharing.
- `--ball` also draws the ball; it is often missing or wrong and therefore off by default.

`hb tracking-video` renders tracks, numbers, ball and a small court into the video:

| Element | Colour |
|---|---|
| `heim` / `gast` | yellow / black |
| `tw_heim` / `tw_gast` | mint / orange |
| `schiri` | light blue |
| ball / 3D flight | magenta / red with km/h |

A thick ellipse is a measured position, a thin one predicted. The label is `#number` or `W<track>`.

## Manual shot capture

The app is the usual way (*Würfe erfassen*). `hb shots` records the exact take-off point and the point in
the goal; its positions take precedence over calculated ones. It needs `events.csv` and `match.json`.

1. In a calm frame with a readable scoreboard, press *t*, type the playing time (`632` for 6:32) and
   press *Enter*. These anchors give every goal a time window.
2. *n* / *p* jump to the window of the next or previous goal; search the shot from there.
3. Press *w* and click the foot of the shooter at **take-off**.
4. Press *b* and click the ball as it crosses the goal line.
5. *x* and a digit skip the goal: 1 not in the picture, 2 shooter hidden, 3 ball not visible, 4 camera
   too fast. *r* reopens it.

| Key | Action |
|---|---|
| *←* / *→*, *a* / *d* | 1 frame back, forward |
| *A* / *D*, *,* / *.* | 10 frames back, forward |
| *j* / *l* | 1 second back, forward |
| *Del*, *Backspace* | delete the anchor at this frame |
| *q* / *Esc* | quit |

After a new calibration, `hb shots --recompute` calculates the positions again. `hb analysis-video`
renders score and shots into the video, `hb shotmap` creates an image: home is yellow, away blue; a
circle is a goal, a square a 7-metre goal, and the current goal has a white outline.

## Checking and measuring

`hb inspect` reports coverage by court zone, people outside the court, flicker and ghost positions, and
writes images with boxes, tiles and tracks (`--frame N`).

If a run contains `gt_numbers.csv` (`frame,time_s,team,u,v,number`; team `x` for non-players), `hb players`
reports how many positions have the right, a wrong or no number.

`hb possession-label --run $R --start 60 --end 180` records who has the ball, second by second, in
`possession_gt.csv`; `hb possession` measures against it.

| Key | Action |
|---|---|
| click on a player / beside | player has the ball / ball is free here |
| *p*, *?* | interruption, unclear |
| *←* / *→*, *a* / *d* | 1 second back, forward |
| *,* / *.* | 1 frame back, forward (view only) |
| *Space* | play 2 seconds |
| *n*, *z* | next open second, zoom |
| *q* / *Esc* | quit |

## Steps and state

The app runs steps through `hb step --run $R <step>`, which records size and modification time of the
inputs in `steps.json`. If an input changes, the step and everything that builds on it is outdated.
`--mark` records a step done by hand.

`hb reset --run $R <step>` moves the results of a step and its successors to `verworfen/<time>/`.
`--dry-run` only shows them, `--hand` includes manual work, `--delete` deletes for good.

## Viewer options

```
teamwerk-videoanalyse [--spiele <folder>]
teamwerk-videoanalyse <run> [--video <path>] [--at <seconds>] [--player heim:8]
                      [--bericht kurz|wuerfe|spieler|matrix | --wurfbild | --erfassen | --playlists]
teamwerk-videoanalyse --vermessen <run> [--von <calibrated-run>]
teamwerk-videoanalyse --farbgruppen <run>
```
