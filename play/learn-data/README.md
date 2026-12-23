# Self-play tapes and networks

This branch keeps the self-play games behind `strategist` and `mastermind`, with the networks that played
them. It is an archive on top of `main` at `d221b57`. Never merge it.

```sh
play/learn-data/restore.sh DIR
```

This writes every file to `DIR` under its short name and stops at the first whose sha256 differs from the
manifest. `DIR` then works as `PLAY_LEARN` in the commands of [play.md](../../docs/play.md). It needs
`zstd` and `sha256sum`.

## Contents

[manifest.tsv](manifest.tsv) has one row per file. The files are named by the sha256 of their content, for
tapes before compression.

- **Tapes.** 377000 games in 15 tapes. A tape's name is its first game number and its games are consecutive.
  `made_by` is the player on both sides, at the reduced effort `collect` uses. One choice in 30 is random.
- **Networks.** 15 networks: each one that played a tape, taught another network kept here or shipped, and the
  four trained on Random Battle. `made_by` lists the training tapes. `sh200w_6` is `strategist.net` and
  `g4all_2` is `mastermind.net`. All trained for three epochs, set or by default. `trust` is the percentage of the aim taken
  from the game itself, and `default` means the command did not set it (70 in `main`).
- **Converted networks.** `c100m1`, `c100m2`, `d70_1`, `d70_2` and `sh200w_6` were trained with 32 cells
  per set, the last 20 of them held at zero. They are stored without those zeros, in the shape `main` reads.

A tape holds seeds and choices, not positions. It replays only with the same rules and team generator:
pikapro `bd86e0728a719207e564e6a3e05baf08c35d5f27`.

## What was checked

On 2026-12-23, from a fresh restore on macOS arm64:

- All 377000 games replay to the recorded winner on `main` at `d221b57`.
- The first 20 games of each tape were played again. `d221b57` makes the same choices as the `tactician` and
  `sh200w_6` tapes.
- The `d70_1` and `k225t_1` tapes came from uncommitted versions of the planner. The original binaries repeat
  their first 20 games with the recorded networks. No commit tried does: `6fb3cf7` repeats none of the
  `d70_1` games, `fa70ee5` none of the 20 tried from tape 1300000, and `ff407e3` repeats 46 of 80 `k225t_1`
  games. The tapes still replay, but `collect` cannot make them again.

`program` in the manifest is the local name of the binary that ran. The binaries are not kept. The code
behind a network marked `unrecorded` was not noted.
