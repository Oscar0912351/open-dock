export const da = {
  skip: "Gå til indhold",
  brand: "Open Dock",
  download: "Hent til Windows",
  downloadShort: "Hent",
  demoNote: "Musik, vejr og målinger er eksempler.",
  hero: {
    title: "Et smukkere skrivebord.",
    intro: "Ur, musik, vejr og noter direkte på din baggrund i Windows.",
  },
  film: {
    music: "Din musik, uden at skifte vindue.",
    weather: "Vejret, før du kigger ud.",
    system: "Din pc, i ét blik.",
    all: "Alt det vigtige, samlet ét sted.",
  },
  faq: {
    title: "Spørgsmål",
    items: [
      ["Hvad kan jeg bruge Open Dock til?", "Se klokken, følg vejret, styr musikken, og hold øje med din pc. Du kan placere widgets hver for sig eller samle dem i en gruppe, der folder sig ud, når du har brug for den."],
      ["Kan jeg bruge mine egne baggrunde?", "Ja. Vælg et billede eller en video fra din pc under Baggrunde i kontrolcentret. Du kan også vælge et af billederne i galleriet."],
      ["Hvad sker der, når jeg åbner et program?", "Som standard ligger dine widgets bag dine vinduer. Tryk på Windows-tasten og D for at se skrivebordet. Du kan også vælge, at en bestemt widget altid skal ligge øverst."],
      ["Bruger en videobaggrund strøm, når jeg spiller?", "Open Dock sætter videoen på pause, når et spil eller et maksimeret vindue dækker skrivebordet. Det sker også, når du låser din pc."],
      ["Er Open Dock gratis?", "Ja. Open Dock er open source under MIT-licensen. Du behøver ingen konto. Appen indsamler ingen brugsstatistik. Funktioner som vejr og opdateringer henter data fra eksterne tjenester."],
    ],
  },
  ending: {
    title: ["Gratis.", "Open source.", "Uden konto."],
    fallback: "Til Windows 10 og 11, 64-bit",
    release: (version: string, size: string, date: string) => `Version ${version}, ${size} MB, udgivet ${date}`,
    versions: "Alle versioner",
    license: "Licens",
    docs: "Dokumentation",
  },
};
