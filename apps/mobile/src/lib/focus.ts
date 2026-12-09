// The focus given back when a screen of the « + » closes (ESC-841): to what opened it; when that is gone (an item of the
// « + »'s sheet, closed under it), to the « + » itself, once the shell is no longer inert. Never taken from a screen that
// opened in its place (the conversation of an agent just launched). The « + »'s sheet closes before the screen opens,
// under an inert shell: what had the focus then is the page itself.

export function giveBack(before: HTMLElement | null): void {
  if (before && before !== document.body && before.isConnected) {
    before.focus();
    return;
  }
  requestAnimationFrame(() => {
    const now = document.activeElement;
    if (now && now !== document.body) return;
    document.querySelector<HTMLElement>('.head .plus')?.focus();
  });
}
