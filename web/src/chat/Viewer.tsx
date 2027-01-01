import {useEffect, useMemo, useState} from 'react';
import {Trash2} from 'lucide-react';
import Lightbox, {useLightboxState} from 'yet-another-react-lightbox';
import Download from 'yet-another-react-lightbox/plugins/download';
import Zoom from 'yet-another-react-lightbox/plugins/zoom';
import 'yet-another-react-lightbox/styles.css';
import {create} from 'zustand';
import {ApiError, loadAuthMedia, loadMedia} from '@/api';
import {LAYER_DIALOG, useBackLayer} from '@/lib/backLayerStack';
import {StarRing} from '@/ui/Mark';
import {ask} from '@/ui/popups';
import {download} from '@/ui/save';
import {useViewer, type Shot} from '@/ui/viewer';

/** The pictures themselves, by where they come from, as far as they have arrived. */
const useSeen = create<Record<string, {url?: string; width?: number; height?: number; failed?: string}>>(() => ({}));
async function bring(p: Shot) {
  if (useSeen.getState()[p.src]?.url) return;
  useSeen.setState({[p.src]: {}});
  try {
    const url = await (p.small ? loadMedia(p.src, p.mime) : loadAuthMedia(p.src)), img = new Image();
    await new Promise((done, fail) => { Object.assign(img, {onload: done, onerror: () => fail(new Error('no picture')), src: url}); });
    await img.decode().catch(() => {});   // so that it does not flicker in
    useSeen.setState({[p.src]: {url, width: img.naturalWidth || undefined, height: img.naturalHeight || undefined}});
  } catch (error) {
    useSeen.setState({[p.src]: {failed: error instanceof ApiError && error.code === 'machine_offline' ? '电脑离线，无法加载原图' : p.small ? '原图加载失败' : '图片加载失败'}});
  }
}
const useSmall = (small?: string) => {
  const [url, setUrl] = useState<string>();
  useEffect(() => {
    let active = true;
    if (small) loadAuthMedia(small).then(u => { if (active) setUrl(u); }, () => {});
    return () => { active = false; };
  }, [small]);
  return url;
};
/** What is looked at comes first; the ones beside it wait for that, unless the chat has shown them as they are. */
function Slide({p, offset, rect}: {p: Shot; offset: number; rect: {width: number; height: number}}) {
  const {currentSlide} = useLightboxState(), first = useSeen(s => Boolean(currentSlide && 'src' in currentSlide && s[currentSlide.src]?.url));
  const seen = useSeen(s => s[p.src]), small = useSmall(p.small), wanted = offset === 0 || !p.small || first;
  useEffect(() => { if (wanted) void bring(p); }, [wanted, p]);
  const width = seen?.width ?? p.width ?? 0, height = seen?.height ?? p.height ?? 0, src = seen?.url ?? small;
  const scale = width && height ? Math.min(rect.width / width, rect.height / height, 1) : 0;
  return <img className="yarl__slide_image" draggable={false} alt={p.name} src={src} style={scale ? {width: width * scale, height: height * scale} : undefined} hidden={!src} />;
}
/** How far the one is that is looked at. */
function Arriving({list}: {list: Shot[]}) {
  const {currentIndex} = useLightboxState(), p = list[currentIndex], seen = useSeen(s => (p ? s[p.src] : undefined));
  if (!p || seen?.url) return null;
  return (
    <div className="arriving">
      {seen?.failed ? <>{seen.failed}<button type="button" className="font-medium underline" onClick={() => void bring(p)}>重试</button></> : <><StarRing size={20} label="正在加载" />{p.small ? '正在加载原图' : '正在加载图片'}</>}
    </div>
  );
}

/** How it is being touched. Fingers that enlarge a picture come down on the black beside it as well and slip: that never closes it. */
function useTouch(open: boolean) {
  const [touch, setTouch] = useState({finger: false, several: false});
  useEffect(() => {
    if (!open) return;
    // The first finger begins a new gesture; it stays one of several until all have left.
    const down = (e: PointerEvent) => setTouch({finger: e.pointerType === 'touch', several: !e.isPrimary});
    window.addEventListener('pointerdown', down, true);
    return () => window.removeEventListener('pointerdown', down, true);
  }, [open]);
  return touch;
}
/** The viewer makes everything else on the page dead, also the notices above it, which have buttons of their own. */
function notices() {
  const all = [...document.body.children].find(e => e.querySelector('.toasts'));
  for (const what of ['inert', 'aria-hidden']) all?.removeAttribute(what);
}
/** Pictures over the whole screen: swipe between them, pinch to enlarge, download. */
export default function Viewer() {
  const {list, at, open, removable, done} = useViewer(), [index, setIndex] = useState(at), seen = useSeen();
  const {finger, several} = useTouch(open);
  const [opened, setOpened] = useState(list);
  if (opened !== list) { setOpened(list); setIndex(at); }
  // How far it can be enlarged depends on its size, which not everybody knows who shows one.
  const sizes = list.map(p => `${seen[p.src]?.width ?? p.width ?? ''}x${seen[p.src]?.height ?? p.height ?? ''}`).join(' ');
  const slides = useMemo(() => sizes.split(' ').map((size, k) => { const [width, height] = size.split('x').map(n => Number(n) || undefined); return {src: list[k]?.src ?? '', alt: list[k]?.name, width, height}; }).slice(0, list.length), [list, sizes]);
  const close = (result: {remove?: number} = {}) => { useViewer.setState({open: false}); useSeen.setState({}, true); done?.(result); };
  const keep = (src: string) => { const p = list.find(x => x.src === src); if (p) void download(seen[src]?.url ?? src, p.name || '照片'); };
  const remove = async () => { if (await ask({title: '删除这张照片？', body: '30 天内可在改动记录中恢复。', yes: '删除'})) close({remove: index}); };
  useBackLayer(open, LAYER_DIALOG, () => close(), {blocksParentDismiss: true});
  return (
    <Lightbox open={open} close={() => close()} index={index} on={{view: v => setIndex(v.index), entered: notices}} slides={slides} plugins={[Zoom, Download]}
      toolbar={{buttons: [removable ? <button key="remove" type="button" className="yarl__button" aria-label="删除照片" onClick={() => void remove()}><Trash2 className="yarl__icon p-1" /></button> : null, 'close']}}
      carousel={{finite: true, preload: 1}} download={{download: ({slide}) => { if ('src' in slide) keep(slide.src); }}}
      render={{slide: ({slide, offset, rect}) => { const p = 'src' in slide && list.find(x => x.src === slide.src); return p ? <Slide p={p} offset={offset} rect={rect} /> : null; }, controls: () => <Arriving list={list} />, ...(list.length > 1 ? {} : {buttonPrev: () => null, buttonNext: () => null})}} controller={{closeOnPullDown: !several, disableSwipeNavigation: several, closeOnBackdropClick: !finger}} />
  );
}
