/** Safari lays the keyboard over the page instead of making it smaller: the page and its sheets end above it (`--kb`).
 *  Phones narrower than 375 px show the whole page a little smaller. */
export function followKeyboard() {
  if (screen.width < 375) document.querySelector('meta[name=viewport]')?.setAttribute('content', 'width=375,viewport-fit=cover,interactive-widget=resizes-content');
  const view = window.visualViewport;
  if (!view) return;
  const fit = () => {
    const covered = view.scale > 1.01 ? 0 : Math.round(innerHeight - view.height);
    document.documentElement.style.setProperty('--kb', `${covered > 80 ? covered : 0}px`);
    if (covered > 80 && scrollY) scrollTo(0, 0);
  };
  view.addEventListener('resize', fit);
  view.addEventListener('scroll', fit);
}
