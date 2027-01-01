import {useEffect} from 'react';
import {isPickingFiles, subscribePickingFiles} from '@/device';
import {closeTopBackLayer, hasBackLayers, subscribeBackLayers} from '@/lib/backLayerStack';

/** On phones and tablets the system's back key closes an open panel or menu before it leaves the page. */
export function useBackKey(phone: boolean) {
  useEffect(() => {
    if (!phone) return;
    const marked = () => Boolean(history.state?.layer);
    let timer = 0;
    const changed = () => {
      clearTimeout(timer);
      timer = window.setTimeout(() => {                            // after a navigation made by the same tap
        if (hasBackLayers() && !marked()) history.pushState({...history.state, layer: true}, '');
        else if (!hasBackLayers() && marked() && !isPickingFiles()) history.back();
      });
    };
    const popped = () => {
      if (hasBackLayers()) { closeTopBackLayer(); changed(); } else if (marked() && !isPickingFiles()) history.back();   // left behind under a newer page
    };
    const off = subscribeBackLayers(changed);
    const offPick = subscribePickingFiles(changed);
    addEventListener('popstate', popped);
    return () => { clearTimeout(timer); off(); offPick(); removeEventListener('popstate', popped); };
  }, [phone]);
}
