// Typed bridge between business code and either a browser or a native app shell (Capacitor / custom wrapper).
// Business code calls this interface; switching to an app shell only injects `window.FanNative` or Capacitor plugins.

export type NativePlatform = 'web' | 'ios' | 'android';
export type HapticStyle = 'light' | 'medium' | 'heavy' | 'success' | 'warning' | 'error';

export interface ShareInput {
  title?: string;
  text?: string;
  url?: string;
}

export interface AppInfo {
  version: string;
  build: string;
  platform: NativePlatform;
}

export interface DeviceBridge {
  readonly platform: NativePlatform;
  readonly isNative: boolean;
  share(input: ShareInput): Promise<boolean>;
  haptics(style?: HapticStyle): Promise<void>;
  openExternal(url: string): Promise<void>;
  appVersion(): Promise<AppInfo>;
}

interface CapacitorLike {
  isNativePlatform?: () => boolean;
  getPlatform?: () => string;
  Plugins?: {
    App?: { getInfo?: () => Promise<{ version?: string; build?: string }> };
    Browser?: { open?: (options: { url: string }) => Promise<void> };
    Haptics?: {
      impact?: (options: { style: 'LIGHT' | 'MEDIUM' | 'HEAVY' }) => Promise<void>;
      notification?: (options: { type: 'SUCCESS' | 'WARNING' | 'ERROR' }) => Promise<void>;
    };
    Share?: { share?: (options: ShareInput) => Promise<unknown> };
  };
}

declare global {
  interface Window {
    FanNative?: Partial<DeviceBridge>;
    Capacitor?: CapacitorLike;
  }
}

const WEB_APP_VERSION = '1.0.0';

const VIBRATE_MS: Record<HapticStyle, number | number[]> = {
  light: 10,
  medium: 20,
  heavy: 35,
  success: [10, 40, 15],
  warning: [20, 40, 20],
  error: [30, 40, 30, 40, 30],
};

function isSafeExternalUrl(raw: string): boolean {
  try {
    const parsed = new URL(raw);
    return parsed.protocol === 'https:' || parsed.protocol === 'http:';
  } catch {
    return false;
  }
}

function normalizePlatform(raw: string | undefined): NativePlatform {
  if (raw === 'ios' || raw === 'android') return raw;
  return 'web';
}

export function detectPlatform(): NativePlatform {
  if (typeof window === 'undefined') return 'web';
  if (window.FanNative?.platform) return normalizePlatform(window.FanNative.platform);
  const cap = window.Capacitor;
  if (cap?.isNativePlatform?.()) return normalizePlatform(cap.getPlatform?.());
  return 'web';
}

export function isNativeShell(): boolean {
  if (typeof window === 'undefined') return false;
  if (window.FanNative) return window.FanNative.isNative ?? true;
  return window.Capacitor?.isNativePlatform?.() === true;
}

function createWebBridge(): DeviceBridge {
  return {
    platform: 'web',
    isNative: false,
    async share(input) {
      if (typeof navigator === 'undefined' || typeof navigator.share !== 'function') return false;
      try {
        await navigator.share(input);
        return true;
      } catch {
        return false;
      }
    },
    async haptics(style = 'light') {
      if (typeof navigator !== 'undefined' && typeof navigator.vibrate === 'function') {
        navigator.vibrate(VIBRATE_MS[style]);
      }
    },
    async openExternal(url) {
      if (!isSafeExternalUrl(url) || typeof window === 'undefined') return;
      window.open(url, '_blank', 'noopener,noreferrer');
    },
    async appVersion() {
      return { version: WEB_APP_VERSION, build: 'web', platform: 'web' };
    },
  };
}

/**
 * Resolves the active device bridge at call time:
 * 1. Explicit `window.FanNative` overrides (custom shell or test stub)
 * 2. Detected Capacitor global plugins (when running inside Capacitor iOS/Android)
 * 3. Pure web fallback implementations
 */
export function getDeviceBridge(): DeviceBridge {
  const web = createWebBridge();
  if (typeof window === 'undefined') return web;

  const cap = window.Capacitor;
  const capNative = cap?.isNativePlatform?.() === true;
  const custom = window.FanNative;
  if (!capNative && !custom) return web;

  const platform = detectPlatform();
  const isNative = isNativeShell();
  const plugins = capNative ? cap?.Plugins : undefined;

  return {
    platform,
    isNative,
    async share(input) {
      if (custom?.share) return custom.share(input);
      if (plugins?.Share?.share) {
        try {
          await plugins.Share.share(input);
          return true;
        } catch {
          return false;
        }
      }
      return web.share(input);
    },
    async haptics(style = 'light') {
      if (custom?.haptics) return custom.haptics(style);
      if (plugins?.Haptics) {
        if (style === 'success' || style === 'warning' || style === 'error') {
          if (plugins.Haptics.notification) {
            await plugins.Haptics.notification({ type: style.toUpperCase() as 'SUCCESS' | 'WARNING' | 'ERROR' });
            return;
          }
        } else if (plugins.Haptics.impact) {
          await plugins.Haptics.impact({ style: style.toUpperCase() as 'LIGHT' | 'MEDIUM' | 'HEAVY' });
          return;
        }
      }
      return web.haptics(style);
    },
    async openExternal(url) {
      if (!isSafeExternalUrl(url)) return;
      if (custom?.openExternal) return custom.openExternal(url);
      if (plugins?.Browser?.open) {
        await plugins.Browser.open({ url });
        return;
      }
      return web.openExternal(url);
    },
    async appVersion() {
      if (custom?.appVersion) return custom.appVersion();
      if (plugins?.App?.getInfo) {
        const info = await plugins.App.getInfo();
        return {
          version: info.version || WEB_APP_VERSION,
          build: info.build || 'native',
          platform,
        };
      }
      return { version: WEB_APP_VERSION, build: isNative ? 'native' : 'web', platform };
    },
  };
}
