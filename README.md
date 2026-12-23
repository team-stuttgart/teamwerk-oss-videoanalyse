# TeamWERK-VideoAnalyse

Desktop app for macOS and Windows that analyses handball matches from a single video. One camera on
a tripod at the sideline is enough; it may pan and tilt, but not zoom. From the video, the app
determines where the players are on the court, and derives scenes, attacks, shot charts and
statistics.

It works with [TeamWERK](https://github.com/team-stuttgart/teamwerk-oss), the management platform for
handball clubs: matches, squads, match reports and videos come from there, and finished analyses go
back there. Local videos work without TeamWERK. The user interface is German.

Recognition runs entirely on your computer, without cloud services.

## Documentation

| | |
|---|---|
| [User guide](docs/usage.md) | installing, analysing a match, reviewing scenes, evaluation |
| [Development](docs/development/README.md) | building, project structure, releases |
| [Command line `hb`](docs/development/cli.md) | all steps without the app, files of an analysis |
| [How recognition works](docs/development/detection.md) | methods, measured accuracy, limits |

Operators: how to publish a release on your server is described in the TeamWERK documentation,
`docs/operations/desktop-apps.md`.

## What to expect

| Reliable | Check by hand | Not reliable |
|---|---|---|
| positions on the court, scenes from the match report, score from a readable scoreboard | attacks, turnovers, shirt numbers, shot positions, patterns such as crossings | ball possession of single players, passes, top speeds |

## Privacy

Videos, match reports and results show or name people, many of them minors. They stay on your
computer. An analysis stored in TeamWERK contains shirt numbers, but no names and no video. Never
commit match data to this repository.

## Third-party models

The recognition models have their own licences, see
[Development](docs/development/README.md#models-and-licences). The Re-ID weights are cleared only for
research and non-commercial use.

## Licence

[GNU Affero General Public License v3.0](LICENSE) (AGPL-3.0-only), like
[TeamWERK](https://github.com/team-stuttgart/teamwerk-oss). If you pass on a changed version, you must
offer its source code as well. Bundled programs (ffmpeg, ONNX Runtime, DirectML) and the fonts keep their
own licences; their texts come with every package.
