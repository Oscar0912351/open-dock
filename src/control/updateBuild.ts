import { getDateTimeFormatter } from "../shared/format";
import { t } from "../shared/i18n";

/** Build-id'et er udgivelsestidspunktet i unix-sekunder. Samme versionsnummer
    udgives i mange udgaver, så over for brugeren er tidspunktet udgavens navn. */
export function formatBuildDate(buildId: number): string {
  const at = new Date(buildId * 1000);
  return t("settings.updateBuildDate", {
    date: getDateTimeFormatter("da-DK", "update-build-date", {
      day: "numeric",
      month: "short",
    }).format(at),
    time: getDateTimeFormatter("da-DK", "update-build-time", {
      hour: "2-digit",
      minute: "2-digit",
    }).format(at),
  });
}

/** "udgaven fra 8. dec. kl. 22.14" — versionsnummeret nævnes kun, når det er nyt. */
export function describeBuild(
  build: { version: string; buildId: number },
  installedVersion: string,
): string {
  const date = formatBuildDate(build.buildId);
  return build.version && build.version !== installedVersion
    ? t("settings.updateBuildVersion", { version: build.version, date })
    : t("settings.updateBuild", { date });
}
