/// <reference types="vite/client" />
interface Window {
  /** public/theme.js: with a choice it is kept and applied; returns the one that holds. */
  fanLook(choice?: 'system' | 'light' | 'dark'): 'system' | 'light' | 'dark';
  /** The same for the size of messages. */
  fanSize(choice?: 'small' | 'usual' | 'large' | 'larger'): 'small' | 'usual' | 'large' | 'larger';
}
