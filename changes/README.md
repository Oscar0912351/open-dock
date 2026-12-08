# Ændringsnoter

Hver ændring brugeren kan mærke (ny funktion, forbedring, rettet fejl) får sin
egen fil her. Appen viser dem under "Hvad er nyt", når opdateringen er klar og
igen én gang efter genstarten.

```md
---
type: rettet
---
Vejr-widgeten viser nu en rolig fejlbesked, når der ikke er forbindelse.
```

- Filnavn: kort og beskrivende, fx `vejr-fejlstate.md`. Én ændring pr. fil.
- `type`: `ny`, `forbedret` eller `rettet`.
- Teksten skrives til brugeren, på dansk, i én til to sætninger (højst 400 tegn).
  Ingen filnavne, funktionsnavne eller interne detaljer.
- Interne ændringer (refaktor, tests, CI, docs) får ingen fil.

`npm run build:tauri` samler filerne i `latest.json`. `npm run publish` flytter
dem til `released.json` og `CHANGELOG.md` og sletter dem, når releasen er
udgivet. Et fejlet eller lokalt build rydder intet.

## Commit-besked

Med hooken installeret (`npm run hooks:install`, én gang pr. klon) bliver
commit-beskeden automatisk de ændringsnoter der er staget i commit'en, fx
`feat(open-dock): Ny timer-widget (+1)` med alle noterne i brødteksten. Det
gælder når beskeden er tom eller push.bat's standard `chore(...): opdatering`.
Skriver du selv en besked, bliver den stående. Uden stagede noter er beskeden
uændret.
