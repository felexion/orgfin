// SPDX-License-Identifier: GPL-3.0-or-later
// The organization's accent color, made readable on the light and dark themes.

/** Swatches offered in Settings: the color on light, then on dark. */
export const ACCENTS: [string, string][] = [
  // The default: near black on light, near white on dark.
  ["#262626", "#ededed"],
  ["#1f8a5b", "#4fd08e"],
  ["#1d6fa5", "#5db4f0"],
  ["#6a4fb3", "#b39bf0"],
  ["#b3541e", "#f0a070"],
  ["#a3304f", "#f07a9a"],
];

export const BACKGROUND = { light: "#f6f6f6", dark: "#181818" };
const INK = { light: "#ffffff", dark: "#0c0c0c" };

const channels = (hex: string) => [1, 3, 5].map((i) => Number.parseInt(hex.slice(i, i + 2), 16));

function luminance(hex: string): number {
  const [r = 0, g = 0, b = 0] = channels(hex).map((v) => {
    const c = v / 255;
    return c <= 0.03928 ? c / 12.92 : ((c + 0.055) / 1.055) ** 2.4;
  });
  return 0.2126 * r + 0.7152 * g + 0.0722 * b;
}

export function contrast(a: string, b: string): number {
  const [low = 0, high = 0] = [luminance(a), luminance(b)].sort((x, y) => x - y);
  return (high + 0.05) / (low + 0.05);
}

function mix(hex: string, target: number, share: number): string {
  return `#${channels(hex)
    .map((v) =>
      Math.round(v + (target - v) * share)
        .toString(16)
        .padStart(2, "0"),
    )
    .join("")}`;
}

/**
 * The accent as shown, and the text color on top of it. The color is darkened
 * or lightened until both reach the 4.5 to 1 that small text needs.
 */
export function shades(accent: string, dark: boolean): { accent: string; ink: string } {
  const mode = dark ? "dark" : "light";
  const paired = dark ? ACCENTS.find(([light]) => light === accent)?.[1] : undefined;
  const base = paired ?? accent;
  for (let share = 0; share < 1; share += 0.04) {
    const shown = mix(base, dark ? 255 : 0, share);
    if (contrast(shown, BACKGROUND[mode]) >= 4.5 && contrast(shown, INK[mode]) >= 4.5)
      return { accent: shown, ink: INK[mode] };
  }
  return { accent: dark ? "#ffffff" : "#000000", ink: INK[mode] };
}
