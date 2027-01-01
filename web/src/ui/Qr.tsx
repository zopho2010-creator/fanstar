import {useMemo} from 'react';
import {encodeQR} from 'qr';

/** Always dark on white: many scanners do not read it the other way round. */
export function Qr({text, size}: {text: string; size: number}) {
  const {side, path} = useMemo(() => {
    const dots = encodeQR(text, 'raw', {ecc: 'medium', border: 1});
    return {side: dots.length, path: dots.flatMap((line, y) => line.flatMap((dark, x) => (dark ? `M${x} ${y}h1v1h-1z` : []))).join('')};
  }, [text]);
  return <svg width={size} height={size} viewBox={`0 0 ${side} ${side}`} fill="#18181b" shapeRendering="crispEdges" role="img" aria-label="二维码"><path d={path} /></svg>;
}
