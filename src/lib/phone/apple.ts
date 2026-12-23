// What an iPhone or iPad does differently from Android. Every browser there is Safari
// inside, so this looks at the device and not at the browser.

/** iPadOS says it is a Mac, but no Mac has a touch screen. */
export function isApplePhone({ userAgent, maxTouchPoints }: { userAgent: string; maxTouchPoints: number }): boolean {
  return /iPhone|iPad|iPod/.test(userAgent) || (/Macintosh/.test(userAgent) && maxTouchPoints > 1);
}

export const onApple = () => isApplePhone(navigator);

/** Opened from the home screen, without the bars of the browser. */
export const fromHomeScreen = () => matchMedia("(display-mode: standalone)").matches;
