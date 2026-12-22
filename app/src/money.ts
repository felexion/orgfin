// SPDX-License-Identifier: GPL-3.0-or-later
// Money is whole centavos everywhere. Text becomes centavos here and nowhere
// else, digit by digit, so no amount ever passes through a fraction.

/** Far above any student organization, far below where numbers lose centavos. */
const MAX = 1e14;

/** "1,234.5" to 123450. Null when it isn't a plain peso amount. */
export function parsePesos(text: string): number | null {
  const m = /^(\d+|\d{1,3}(?:,\d{3})+)(?:\.(\d{0,2}))?$/.exec(
    text
      .trim()
      .replace(/^(₱|php)\s*/i, "")
      .replace(/^\.(?=\d)/, "0."),
  );
  if (!m) return null;
  const centavos = Number(m[1]?.replaceAll(",", "") + (m[2] ?? "").padEnd(2, "0"));
  return centavos <= MAX ? centavos : null;
}

/** 123450 to "1,234.50". */
export function plain(centavos: number): string {
  const digits = Math.abs(centavos).toString().padStart(3, "0");
  const pesos = digits.slice(0, -2).replace(/\B(?=(\d{3})+$)/g, ",");
  return `${centavos < 0 ? "-" : ""}${pesos}.${digits.slice(-2)}`;
}

/** 123450 to "₱1,234.50". */
export function php(centavos: number): string {
  return centavos < 0 ? `-₱${plain(-centavos)}` : `₱${plain(centavos)}`;
}

/** "1.5" to 1500 thousandths. */
export function parseQuantity(text: string): number | null {
  const m = /^(\d{1,9})(?:\.(\d{0,3}))?$/.exec(text.trim().replace(/^\.(?=\d)/, "0."));
  return m ? Number(`${m[1]}${(m[2] ?? "").padEnd(3, "0")}`) : null;
}

export function quantity(milli: number): string {
  const digits = milli.toString().padStart(4, "0");
  const part = digits.slice(-3).replace(/0+$/, "");
  return digits.slice(0, -3) + (part && `.${part}`);
}

function divideHalfUp(n: bigint, d: bigint): number {
  return Number((2n * n + d) / (2n * d));
}

/** Quantity times unit cost, to the nearest centavo. The ledger checks it. */
export function lineAmount(milli: number, unitCost: number): number {
  return divideHalfUp(BigInt(milli) * BigInt(unitCost), 1000n);
}

/** What the contingency line will be. The ledger computes the real one. */
export function contingency(budget: number, basisPoints: number): number {
  return divideHalfUp(BigInt(budget) * BigInt(basisPoints), 10_000n);
}

export function sum(amounts: (number | null)[]): number {
  return amounts.reduce<number>((a, b) => a + (b ?? 0), 0);
}
