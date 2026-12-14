import { t } from "../../../shared/i18n";

interface ArtistLineProps {
  artist: string;
  featuring: string[];
  className: string;
  /** Stor størrelse viser album efter kunstneren. */
  album?: string;
  /** Vises når der hverken er kunstner eller gæster (fx klynge uden medie). */
  fallback?: string;
}

/**
 * Kunstnerlinjen: kunstner, medvirkende kunstnere i dæmpet tone og valgfrit
 * album. Gæsterne bevares som én streng pr. markør, så vi ikke gætter på navne.
 */
export function ArtistLine({
  artist,
  featuring,
  className,
  album,
  fallback,
}: ArtistLineProps) {
  const feat = featuring.length ? t("media.feat", { artists: featuring.join(", ") }) : "";
  const albumText = album ?? "";

  if (!artist && !feat && !albumText) {
    return fallback ? <div className={className}>{fallback}</div> : null;
  }

  return (
    <div className={className}>
      {artist}
      {artist && (feat || albumText) && " · "}
      {feat && <span className="np-feat">{feat}</span>}
      {feat && albumText && " · "}
      {albumText}
    </div>
  );
}
