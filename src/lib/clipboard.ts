// Copying text. The Clipboard API of the web needs no permission of Tauri after a click.

/**
 * Copies the text of an element that is on screen, exactly as it stands there. False when
 * that did not work; the text is then selected, so that Cmd+C still copies it.
 */
export async function copyTextOf(element: HTMLElement): Promise<boolean> {
  try {
    await navigator.clipboard.writeText(element.textContent ?? "");
    return true;
  } catch {
    // An older macOS, or a browser that refuses: the old way copies what is selected.
    getSelection()?.selectAllChildren(element);
    return document.execCommand("copy");
  }
}
