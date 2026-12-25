# User guide

- [Installing](#installing) · [Recording](#recording-a-suitable-video) · [Games](#games-and-sign-in) ·
  [Analysing](#analysing-a-match)
- [Reviewing scenes](#reviewing-scenes) · [Shot chart](#shot-chart) · [Playlists](#playlists) ·
  [Evaluation](#evaluation)
- [Sharing through TeamWERK](#sharing-through-teamwerk) · [Keys](#keys) ·
  [Solving problems](#solving-problems) · [Privacy](#privacy)

## Installing

In TeamWERK, open *Spielbetrieb → Videos*, choose *Apps* and download the version for your computer:

| Computer | Requirement | Note |
|---|---|---|
| Mac with Apple Silicon (M1 or later) | macOS 14 | fastest, all functions |
| Mac with Intel processor | macOS 13.4 | slow; without *Torecken schätzen* |
| Windows PC (x64) | Windows 10 or 11 | without *Torecken schätzen* |

The app is not signed, so the system warns you the first time:

- **macOS:** open the ZIP and move the app to *Applications*. Right-click it → *Open*. If macOS still
  blocks it, choose *Open Anyway* in *System Settings → Privacy & Security*.
- **Windows:** unpack the whole ZIP and start `teamwerk-videoanalyse.exe`. In the SmartScreen window,
  choose *More info → Run anyway*.

To analyse videos yourself, the app needs recognition models. It offers to download them at the first
start (*Modelle laden*): about 3.7 GB on Apple Silicon, about 0.2 GB otherwise. Without them you can
still watch matches and load finished analyses from TeamWERK.

**Coming from SpielWERK?** That is the former name. The new app takes over settings, sign-in and games
at the first start.

## Recording a suitable video

- Put the camera on a tripod in the stands, near the halfway line and as high as possible.
- Only pan and tilt. **Do not zoom** and do not move the tripod.
- Keep the scoreboard in the picture now and then; the app reads time and score from it.
- Record in 1080p if you can. Shirt numbers are hard to read in 720p.
- Prefer the original file. Videos from TeamWERK are compressed, which makes numbers harder to read.

## Games and sign-in

The app starts with the list *Spiele*. Sign in with *Bei TeamWERK anmelden* (server, email, password)
to see the matches of the active season. *Ohne Anmeldung weiter* shows only local games.

With *Angemeldet bleiben*, the app stores the session, never the password, in the keychain of your
system. The session stays valid as long as TeamWERK allows (7 days after last use by default).
*Abmelden* deletes it. After an update, macOS may ask once whether the app may read the entry; choose
*Always Allow*.

**Match from TeamWERK:** loading a match brings the line-up and course of play from the match report,
or the squad if there is no report. Then choose *Video aus TeamWERK laden* or a local file.

**Other match,** such as a training match: choose *Neues Spiel*. It stays on your computer.

**Several files:** if a match was recorded in parts, select all files and put them in order. They
must have the same resolution and frame rate. If the camera stood elsewhere in a later part, that part
is measured separately.

Games are stored in `TeamWERK/spiele` in your home folder. *Ordner hinzufügen* adds other folders.

## Analysing a match

Choose *Analysieren*. The app asks for your input at the start; after that it runs unattended. One
analysis runs at a time, and you can open other games meanwhile.

### 1. Measure the court (*Spielfeld vermessen*)

The app shows selected images and suggests where known court points are. If it has no suggestions yet,
set four starting points: choose a point in the plan and click it in the image. Goal posts are the
most reliable.

- *Enter* confirms a suggestion, *Shift+Enter* all of them. Drag a point to correct it; *Del* rejects it.
- You need at least 8 points in both halves. Do not guess hidden points.
- Mark at least 3 points as control points (*K*). They do not influence the result, but show how
  accurate it is.
- Select which sideline the benches are on. This helps with shirt numbers.

The lines drawn into the image should lie on the court lines.

### 2. Set the scoreboard (*Anzeigetafel*)

Click the four corners of the scoreboard in an image where the digits are easy to read. Then draw a
frame around the playing time, the home goals and the away goals. If there is no scoreboard, choose
*keine in der Halle*; goals are then not found automatically.

### 3. Assign colour groups (*Farbgruppen zuordnen*)

The app groups people by the colour of their clothing and suggests roles: home, away, the two
goalkeepers, referees. Click pictures that do not fit and choose the right role above, or
*Aussortieren* for spectators and benches. *Gleiche Farbe dazu* selects all pictures of the same
colour. Finish with *Fertig – Analyse fortsetzen*.

### Then wait

Recognising people is the longest step. The list *Schritte* shows the state and an estimate for every
step; the estimates improve with every run.

- *Nach diesem Schritt anhalten* pauses after the current step.
- *Abbrechen* stops at once. Recognition later continues where it stopped.
- **Outdated** steps (*veraltet*) must be computed again because something before them has changed.
  *Analysieren* does that.
- *Verwerfen …* discards a step and everything that depends on it. Your manual work is kept unless you
  select it too.
- *Torecken schätzen* is optional: it suggests the corner for every goal, but takes from about
  half an hour per match, depending on the Mac.

## Reviewing scenes

Open a game to see video, timeline and scenes. The tab *Szenen* lists attacks with their result; expand
one to see its scenes. Filters limit the list by team, result and kind of scene.

The app marks uncertain scenes for review. *N* jumps to the next one, *B* confirms, *X* rejects;
pressing the key again takes the decision back.

**Your own scenes:** *S* creates one at the current position. *I* and *O* set start and end first. You
can also drag across a free area of the timeline.

**Correcting:** *E* edits the selected scene, *M* moves it to the current position. If a goal from the
match report is in the wrong place, go to the real goal and press *M*, then continue the analysis.

**Turnovers:** an attack without a goal ends as *Ballverlust*. Mark why: *W* missed shot, *T*
technical fault, *F* attacking foul. Only when missed shots are marked can the app calculate shooting
percentages. Right-click the shooter to assign the shot.

**Shirt numbers:** right-click a player and choose the number. It applies at once to their path and is
used everywhere after the next analysis run.

### Saving

Changes are kept only in memory until you choose *Speichern* (⌘S or Ctrl+S). *Verwerfen* returns to the
last saved state. The app asks before you leave with unsaved changes.

### Display

Click a player to highlight them; their scenes and running distance are then shown. *Shift+1* to
*Shift+4* switch numbers, highlight, path and the court seen from above. *P* skips interruptions.

## Shot chart

The tab *Wurfbild* shows goals and shots of each team by zone, by corner of the goal and against each
defence formation. Click a zone for exact positions and its shots.

*Würfe erfassen …* goes through all shots with missing details. The video repeats each shot while you
set zone, corner, result, kind of shot and shooter; the next shot follows automatically.

## Playlists

*L* adds the selected scene to the active playlist. In the tab *Playlists* you can sort scenes, add
notes and play them in a row. *Als Video exportieren* creates a file with a chapter for every scene.

## Evaluation

*Auswertung* (or *Tab*) shows four views:

- ***Kurzbericht*:** key figures, notable points and the course of the score
- ***Würfe*:** shots by position, compared with the opponent
- ***Spieler*:** goals, shots, turnovers, penalties and distance per shirt number
- ***Matrix*:** how attacks of each kind ended

Click a figure to see its scenes. Goals, 7-metre throws and penalties come from the match report;
attacks, turnovers and zones from the video. A dash means that the data is missing.

## Sharing through TeamWERK

- **Store:** *In TeamWERK ablegen* attaches the finished analysis to the video. Everyone who may watch
  the video can load it. You need the right to upload videos for the match. An existing analysis is
  replaced only after you confirm.
- **Load:** *Mit Analyse laden* fetches video and analysis; nothing has to be computed again.

If the analysis has changed both here and in TeamWERK, the app says so and you decide which one to keep.

## Keys

| Key | Action |
|---|---|
| *Space* | play, pause |
| *←* / *→* | 5 seconds back, forward |
| *J* / *K* | previous, next scene |
| *N* | next scene to review |
| *B* / *X* | confirm, reject |
| *S*, *I*, *O* | new scene, set start, set end |
| *E*, *M*, *Del* | edit, move here, delete your own scene |
| *W* / *T* / *F* | missed shot, technical fault, attacking foul |
| *1*–*9*, *0* | set corner of the goal (like the number pad: 7 = top left), delete it |
| *L* | add to playlist |
| *P* | skip interruptions |
| *Tab* | evaluation |
| *Shift+1* … *Shift+4* | numbers, highlight, path, court |
| ⌘S / *Ctrl+S* | save |

While capturing shots: *1*–*9* corner, *H* saved, *V* wide, *G* blocked, *R* repeat, *Esc* end.

## Solving problems

| Problem | Solution |
|---|---|
| The court lines do not fit | Open *Spielfeld vermessen* again; remove guessed points and points marked red. |
| Players have wrong roles | Open *Farbgruppen* and move the wrong pictures. |
| Few shirt numbers | Use the original video, check the squad and assign numbers by hand. |
| No goals found | Check that match report and scoreboard are there. |
| Video is missing | It was moved; choose the file again. |
| Analysis takes very long | Normal without Apple Silicon or a suitable graphics card. Let it run overnight. |

## Privacy

The videos show players, many of them minors.

- Everything stays on your computer until you store an analysis in TeamWERK. It then contains shirt
  numbers, but no names and no video.
- Share exported videos only with people who are allowed to see the match.
- Delete games and exports you no longer need. Discarded results are in the folder `verworfen` of the
  game until you delete them.
