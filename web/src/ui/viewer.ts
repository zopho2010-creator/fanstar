import {create} from 'zustand';

/** `src`: where it comes from, as it was asked for. The viewer opens at once and brings it itself, with what the app needs to get it. */
export interface Shot {
  src: string;
  name: string;
  /** What is there quickly: shown until the picture itself has arrived. */
  small?: string;
  mime?: string;
  width?: number | null;
  height?: number | null;
}
/** Full-screen image viewer state shared across chat, market, panel, and shell. */
export interface Pictures {
  list: Shot[];
  at: number;
  open: boolean;
  removable?: boolean;
  done?: (result: {remove?: number}) => void;
}

export const useViewer = create<Pictures>(() => ({list: [], at: 0, open: false}));

/** `removable`: the one shown can be taken away; whoever asked does it. */
export const viewPictures = (list: Shot[], at = 0, removable = false) =>
  new Promise<{remove?: number}>(done => useViewer.setState({list, at, open: true, removable, done}));
export const closePictures = () => { const {done} = useViewer.getState(); useViewer.setState({list: [], open: false, done: undefined}); done?.({}); };
