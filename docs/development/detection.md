# How recognition works

This chapter explains the methods, why they were chosen and how accurate they are. Measurements come
from a few youth matches, called *reference match A* (720p), *B* (1080p, strong lens distortion), *C* and
*D* here. They show the order of magnitude, not a guarantee for other videos.

## Camera

The camera stands still and only rotates. One camera model with one position, focal length and
distortion therefore applies to the whole video, plus one rotation per frame.

1. **`keyframes`** follows the rotation roughly (KLT features, RANSAC), selects a sharp image every 6° and
   matches them (SIFT, bundle adjustment). Strong distortion breaks the first pass; if it tracks less
   than 90 % of the steps, a second one starts with the estimated lens. Match B improved from 64 % to
   90 %.
2. **`solve`** connects this panorama with the clicked court points. `x_cam = R (X − C)`, pixels
   `f · xn · (1 + k1 r² + k2 r⁴) + (cx, cy)` as in OpenCV; camera axes: x right, y down, z forward.
3. **`track`** chains frame to frame and re-registers against the key images every 15 frames, so that
   errors do not accumulate. A frame is `ok` with at least 40 inliers, an inlier ratio of 0.4 (0.25 when
   re-registering) and sufficient sharpness. Gaps up to 3 s are interpolated.

Match A, 10 minutes: control points deviate by **0.14 m** on average; 98.3 % of the frames are `ok`,
1.7 % interpolated. Interpolated frames in fast pans are 10 to 30 px off; do not use them for shot
positions.

## People

**`detect`** runs YOLOX on overlapping tiles of 704 px, so that the ball stays large enough. The foot point
gives the court position; people more than 1 m outside the court are dropped. It also stores colours,
back crops for the numbers and an appearance vector (OSNet).

**`teams`** groups people by shirt and shorts colour and suggests roles. Similar colours are easily
confused, for example a dark red shirt with a white number and a grey referee shirt. Therefore the five
most similar examples decide, by colour and appearance together. On 197 labelled images this raised the
share of correct roles from 84 to 96 %.

**`players`** tracks in court coordinates (Kalman filter) and pauses instead of inventing positions when
someone leaves the picture. Spectators are recognised by apparent height, ghosts by short or duplicate
tracks.

**Shirt numbers** are assigned for the whole team at once:

- Two readers (CRNN, PP-OCR) read every back crop, limited to the team's own squad. Single digits count
  only if both agree.
- Tracks are split where people could have been swapped: at close contact, at gaps and in the
  substitution zone.
- All pieces then get their numbers together from readings, appearance and exclusion: at any time, one
  number belongs to one player only.
- A number keeps only the longest chain reachable at up to 9 m/s.

Match A, 5 minutes:

| | first version | after assignment | after continuity check |
|---|---|---|---|
| field positions with a number | 39.5 % | 90.1 % | 85.4 % |
| tuning set right / wrong / none (118) | 28 / 14 / 58 % | 96 / 4 / 0 % | 115 / 1 / 2 |
| independent set right / wrong / none (53) | – | 51 / 2 / 0 | 51 / 1 / 1 |
| identity jumps (above 15 m/s) | – | 418 | 89 |

Lessons:

- Raw appearance vectors hardly distinguish team-mates, because the shirt dominates. The team average is
  subtracted first.
- A hard appearance limit in the tracker breaks tracks, since turning and occlusion change the vector.
- Referees and spectators at the edge can still count as players and get numbers.

## Scoreboard and goals

**`scoreboard`** rectifies the board in every frame and reads the seven-segment digits. It aligns the digit
boxes with 60 samples from the match. Multiplexed LED boards show only part of the digits per frame; the
brightest value of the last 6 readings is then used.

**`goals`** aligns the readings with the order of scores in the match report. Single misreadings therefore
neither invent nor swap goals. In matches C and D, it found the window for 52 of 54 and 48 of 48 goals.

Within the window, it looks for the moment before the scoring team runs back. **The scorer comes from the
match report**, not from the video: recognising the shooter from positions was right for only 4 of 21
goals. Searching for the known scorer's track found 21 of 21 in match A, 16 of them at a plausible shot
position. The shot position is the take-off, always outside the goal area.

Reported times lag a few seconds behind the scoreboard, so they serve only as rough anchors.

## Attacks and scenes

**`phases`** needs no ball. If the centre of the players is at least 4 m from the halfway line, the team
whose players stand further from that goal is attacking. A change counts after 3 s. The end of an attack
is set to the goal or the moment when everyone turns round. Interruptions come from the stopped match
clock, so there are none without a scoreboard. In match A, the team in possession was right for 81 of 98
labelled seconds (83 %).

**Patterns** (crossings, one-on-one) are simple rules on the tracks. They have a confidence of 0.5 and
always need review.

**Retreat** is the time until, of at least four visible field players, at most one is still in the
opponent's half. A player still there after 6 s counts as late.

**Formations** sort the defenders by depth and separate lines at gaps over 1.3 m. The most frequent form of
a phase wins if it applies in at least 30 % of the moments.

## Ball

The ball is the weakest part. It is small, blurred at shots and often hidden.

- **`ball`** links candidates from YOLOX and from movement and fits a parabola to flights. Flights whose
  depth is undetermined get no 3D track.
- **`ball-sam3`** finds more but takes seconds per frame. In 238 labelled frames with a ball, the true ball
  was among the candidates in 169, and the calculated track hit it in 90 (23 wrong hits).
- The holder of the ball was right in 41 of 157 labelled moments and wrong in 20; otherwise the app shows
  none. Showing nothing is preferred to showing something wrong.

Do not use turnovers and passes per player from `stats` as facts.

## Inference and profiles

All networks run through `crates/infer` with ONNX Runtime 1.23.2:

| Backend | Used on |
|---|---|
| `coreml` | Apple Silicon |
| `directml` | Windows |
| `ort-cpu` | everything else, for example Intel Macs |

Number readers always run on the CPU; with CoreML they were slower and less accurate.

`detect` measures the detector on the first 20 frames and chooses a profile:

| Profile | Time per frame | People |
|---|---|---|
| `schnell` | below 6 ms | every frame, YOLOX-M |
| `mittel` | 6 to 200 ms | every frame, YOLOX-S |
| `langsam` | above 200 ms | every third frame, YOLOX-S, carried forward in between |

The aim is that an analysis takes at most twice as long as the video. When `track` is followed by
`detect`, both run side by side, because one uses the CPU and the other mainly the GPU.

**CPUs with SME (Apple M4 and later):** the KleidiAI path of ONNX Runtime 1.23 sizes a buffer by the first
convolution of the process and reads past its end later. `hb` therefore runs a wide convolution first
(`kleidiai_warmup`) and serialises the runs of a process; number readers run in separate processes. Keep
this when updating ONNX Runtime unless the bug is proven fixed.

To compare two backends, run `detect` with `--start`/`--end` on two copies of a run and compare
`detections.csv`; boxes should agree except for rounding.
