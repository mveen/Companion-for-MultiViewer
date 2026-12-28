// Runs in the page: how wide ten ones are next to ten zeros in the font of the window, for every weight
// the app uses. 1 means that numbers under each other line up.
export async function digitWidths(): Promise<number[]> {
  const widths: number[] = [];
  for (const weight of [400, 500, 600, 700]) {
    const [ones, zeros] = ["1111111111", "0000000000"].map((digits) => {
      const span = document.createElement("span");
      span.style.cssText = `position: absolute; font-size: 100px; font-weight: ${weight}; font-variant-numeric: tabular-nums`;
      span.textContent = digits;
      document.querySelector("main")!.append(span);
      return span;
    });
    // Asking for the width starts loading the font.
    ones.getBoundingClientRect();
    await document.fonts.ready;
    widths.push(Math.round((ones.getBoundingClientRect().width / zeros.getBoundingClientRect().width) * 100) / 100);
    ones.remove();
    zeros.remove();
  }
  return widths;
}
