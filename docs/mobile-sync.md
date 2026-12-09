# Carrying PC changes over to the phone app

The PC app is the main one; the phone app follows it. Whatever lands on PC and can work on a
phone goes into the phone app too.

- Changes in the shared core (`crates/core`: API, playback, lyrics, themes, the backdrop
  shader, translations) reach both apps by themselves. Only check that the phone build still
  passes.
- Changes to the PC screens (`src/main.rs`) need a matching change in the phone screens
  (`crates/mobile/src/ui`), if the feature makes sense on a phone.

## At every PC release

1. Add the version's section below, one line per item of `CHANGELOG.md`'s English list.
2. Mark each line: **done** (in the phone app), **n/a** (not for phones: window buttons, the
   desktop updater, …) or **todo**.
3. Before a phone release, go through every **todo** in all sections: do it, or say why it
   waits.

The marks live here, not in `CHANGELOG.md`, because the app shows that file's lines as they
are in its update dialog.

## v0.1.21

| Change | Phone |
|---|---|
| The cover's colours slowly flowing behind now playing and the lists, Flow theme | done (same shader, GLES 3) |
| Bright covers darken the backdrop | done (`backdrop::readable_dim`, shared) |
| Trending by genre on Home | done (comes with the Home shelves) |
| Search, an artist's songs and comments load more at the bottom | todo (the phone lists show the first page only) |
| Mac: updates failing with "zip を展開できませんでした" | n/a |
| Mac: window buttons on the middle line of the top bar | n/a |
| v0.1.21+ | スマホ版にフィードタブ追加（PC にも既存） | done |
