import type { DiscordSnapshot } from "../../../shared/bindings";

export const DISCORD_EXPANDED_MAX_INLINE_ROWS = 5;

export function computeDiscordExpandedHeight(data: DiscordSnapshot | null): number {
  if (!data || !data.inCall) return 76;
  if (data.participants.length === 0) return 86;
  const inlineCount = Math.min(DISCORD_EXPANDED_MAX_INLINE_ROWS, data.participants.length);
  const base = 46;
  const rows = inlineCount * 26 + Math.max(0, inlineCount - 1) * 3;
  const controls = data.canControlVoice ? 30 : 0;
  return Math.max(88, base + rows + controls);
}
