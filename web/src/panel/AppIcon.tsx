import type {CSSProperties} from 'react';
import type {Icon} from '@/protocol';
import icons from '../../../gateway/components/icons.json';

const ICONS = icons as Record<string, string>;
/** A picture a component can name. They come with fan, so nothing foreign is drawn here. */
export function Lucide({name, size}: {name: string; size?: number}) {
  return <svg className="i" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth={1.75} strokeLinecap="round" strokeLinejoin="round" aria-hidden="true" style={size ? {width: size, height: size} : undefined} dangerouslySetInnerHTML={{__html: ICONS[name] ?? ICONS.puzzle ?? ''}} />;
}
export function AppIcon({of, size = 32}: {of: Pick<Icon, 'icon' | 'color'>; size?: number}) {
  return <span className="app" style={{width: size, height: size, '--h': of.color} as CSSProperties}><Lucide name={of.icon} size={Math.round(size * .54)} /></span>;
}
