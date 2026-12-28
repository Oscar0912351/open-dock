import alpenglow from "../assets/alpenglow.webp";
import earth from "../assets/earth-night.webp";
import glacier from "../assets/glacier-summit.webp";
import alpenglowThumb from "../assets/thumb-alpenglow.webp";
import earthThumb from "../assets/thumb-earth-night.webp";
import glacierThumb from "../assets/thumb-glacier-summit.webp";
import { da } from "../shared/i18n/da";
import { CONTOURS } from "./contours";

export type WallId = keyof typeof CONTOURS;

export interface Wall {
  id: WallId;
  name: string;
  src: string;
  thumb: string;
  width: number;
  height: number;
  /** Hvor i billedet (0..1) uret står bedst. */
  peakX: number;
  /** Hvor langt til højre for urets midte toppen står (i skriftstørrelser), så kolonet går fri. */
  offset: number;
  /** Hvor stor en del af cifrene horisonten højst skjuler. */
  bite: number;
  /** Glasset widgets viser som standard: hvid tekst forsvinder på neutralt glas over en lys himmel. */
  glass: "aurora" | "laerk";
  /** Billedets lyshed bag widgets; styrer appens mørke eller lyse blæk. */
  luma: number;
  /** Lodret udsnit (0..1) bag widgets længere nede på siden; lys himmel undgås. */
  focus: number;
}

export const WALLS: Record<WallId, Wall> = {
  "glacier-summit": { id: "glacier-summit", name: da.walls.glacier, src: glacier, thumb: glacierThumb, width: 2048, height: 1356, peakX: 935 / 2048, offset: -0.44, bite: 0.3, luma: 0.9, glass: "laerk", focus: 0.9 },
  alpenglow: { id: "alpenglow", name: da.walls.alpenglow, src: alpenglow, thumb: alpenglowThumb, width: 1672, height: 941, peakX: 1040 / 1672, offset: 0.44, bite: 0.3, luma: 0.22, glass: "aurora", focus: 0.5 },
  "earth-night": { id: "earth-night", name: da.walls.earth, src: earth, thumb: earthThumb, width: 2048, height: 1362, peakX: 0.5, offset: 0, bite: 0.2, luma: 0.04, glass: "aurora", focus: 0.5 },
};

export function wallForHour(hour: number): WallId {
  if (hour >= 6 && hour < 16) return "glacier-summit";
  return hour >= 16 && hour < 21 ? "alpenglow" : "earth-night";
}

export interface World {
  left: number;
  top: number;
  width: number;
  height: number;
  fontSize: number;
  /** Skærmkoordinat for cifrenes overkant og underkant. */
  digitsTop: number;
  digitsBottom: number;
}

const clamp = (value: number, min: number, max: number) => Math.min(max, Math.max(min, value));
/** Cifrenes højde i forhold til skriftstørrelsen (Inter Tight). */
const CAP = 0.73;

/** Lægger billedet ud, så det dækker skærmen med toppen midt for uret, og uret står lige bag horisonten. */
export function layoutWorld(wall: Wall, vw: number, vh: number): World {
  const cover = Math.max(vw / wall.width, vh / wall.height);
  // Toppen skal kunne stå ved siden af kolonet uden at billedet slipper en kant.
  const narrow = vw < 800;
  const fontSize = narrow ? vw * 0.31 : Math.min(vw * 0.21, vh * 0.33);
  const peakAt = vw / 2 + fontSize * wall.offset;
  const centering = Math.max(peakAt / wall.peakX, (vw - peakAt) / (1 - wall.peakX)) / wall.width;
  const scale = clamp(centering, cover, cover * 1.2);
  const width = wall.width * scale;
  const height = wall.height * scale;
  const left = clamp(peakAt - wall.peakX * width, vw - width, 0);
  const cap = fontSize * CAP;

  // Det højeste punkt i horisonten inden for urets bredde.
  const contour = CONTOURS[wall.id];
  const from = (vw / 2 - fontSize * 1.2 - left) / width;
  const to = (vw / 2 + fontSize * 1.2 - left) / width;
  let highest = 10000;
  for (let i = 0; i < contour.length; i++) {
    const x = i / (contour.length - 1);
    if (x >= from && x <= to) highest = Math.min(highest, contour[i]!);
  }
  const edge = (highest / 10000) * height;
  // Billedet skubbes kun nedad; hullet øverst fyldes med spejlet himmel.
  const target = Math.max(vh * (narrow ? 0.37 : 0.4), cap + fontSize * 0.2);
  // Spejlingen må ikke nå ned til toppen, ellers ses et bjerg på hovedet øverst.
  const top = clamp(target - edge, 0, edge * 0.85);
  const digitsBottom = top + edge + cap * wall.bite;
  return { left, top, width, height, fontSize, digitsTop: digitsBottom - cap, digitsBottom };
}

export function horizonClip(id: WallId): string {
  const contour = CONTOURS[id];
  const points = contour.map((y, i) => `${((i / (contour.length - 1)) * 100).toFixed(2)}% ${(y / 100).toFixed(2)}%`);
  return `polygon(${points.join(",")},100% 100%,0% 100%)`;
}
