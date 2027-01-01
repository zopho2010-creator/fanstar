// Runs before the page is drawn, so that a dark screen never flashes white. The choice itself is made in 我, 外观.
(() => {
  const dark = matchMedia('(prefers-color-scheme: dark)');
  window.fanLook = choice => {
    if (choice) try { localStorage.setItem('fan-look', choice); } catch { /* storage blocked */ }
    let look = 'system';
    try { look = localStorage.getItem('fan-look') || look; } catch { /* storage blocked */ }
    const now = look === 'system' ? (dark.matches ? 'dark' : 'light') : look;
    document.documentElement.dataset.theme = now;
    document.querySelector('meta[name=theme-color]')?.setAttribute('content', now === 'dark' ? '#101012' : '#ffffff');
    // In the app the clock and battery above the page have to stay readable too.
    window.ipc?.postMessage(JSON.stringify({do: 'look', dark: now === 'dark'}));   // the frame of the client for Windows
    window.Capacitor?.Plugins?.StatusBar?.setStyle?.({style: now === 'dark' ? 'DARK' : 'LIGHT'});
    return look;
  };
  window.fanLook();
  // How large messages are written, on this device only. The sizes themselves are in styles/app.css.
  window.fanSize = choice => {
    if (choice) try { localStorage.setItem('fan-size', choice); } catch { /* storage blocked */ }
    let size = 'usual';
    try { size = localStorage.getItem('fan-size') || size; } catch { /* storage blocked */ }
    document.documentElement.dataset.size = size;
    return size;
  };
  window.fanSize();
  dark.addEventListener('change', () => window.fanLook());
})();
