interface ArtistLineProps {
  artist: string;
  featuring: string[];
  className: string;
  /** Stor størrelse viser album efter kunstnerne. */
  album?: string;
  /** Vises når der hverken er kunstnere eller album (fx klynge uden medie). */
  fallback?: string;
}

/**
 * Kunstnerlinjen viser alle kunstnere som Spotify gør: kommasepareret og uden
 * "feat.". Gæsterne kommer fra titel eller kunstnerfelt.
 */
export function ArtistLine({ artist, featuring, className, album, fallback }: ArtistLineProps) {
  const artists = [artist, ...featuring]
    .flatMap((name) => name.split(";"))
    .map((name) => name.trim())
    .filter(Boolean)
    .join(", ");
  const albumText = album ?? "";

  if (!artists && !albumText) {
    return fallback ? <div className={className}>{fallback}</div> : null;
  }

  const text = artists && albumText ? `${artists} · ${albumText}` : artists || albumText;
  return <div className={className}>{text}</div>;
}
