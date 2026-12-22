/** What someone typed as a number, with a decimal point or a comma. "" = empty, NaN = not a number. */
export function parseNumber(text: string): number | "" {
  const t = text.trim().replace(",", ".");
  return t === "" ? "" : /^[+-]?(\d+\.?\d*|\.\d+)$/.test(t) ? Number(t) : NaN;
}
