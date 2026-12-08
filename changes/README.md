# Release notes

Every change a user can notice (new feature, improvement, bug fix) gets its own
file here. The app shows them under "What's new" when an update is ready, and
once more after the restart.

```md
---
type: fixed
---
The weather widget now shows a calm error message when there is no connection.
```

- File name: short and descriptive, e.g. `weather-error-state.md`. One change per file.
- `type`: `new`, `improved` or `fixed`.
- Write the text in English, for the user, in one or two sentences (400
  characters at most). No file names, function names or internal details.
- Internal changes (refactors, tests, CI, docs) need no file.

`npm run build:tauri` collects the files into `latest.json`. `npm run publish`
moves them to `released.json` and `CHANGELOG.md` and deletes them once the
release is published. A failed or local build clears nothing.

## Commit message

With the hook installed (`npm run hooks:install`, once per clone) the commit
message becomes the release notes staged in that commit, e.g.
`feat(open-dock): New timer widget (+1)` with every note in the body. This
applies when the message is empty or push.bat's default `chore(...): opdatering`.
A message you write yourself is kept. Without staged notes the message is
unchanged.
