import type {ApiError} from '@/api';
import {Loading} from './Mark';
import {Btn, Empty} from './parts';
import {useBusy} from './popups';

type Wrong = Pick<ApiError, 'message'>;
export function Failed({error, retry}: {error: Wrong; retry?: () => unknown}) {
  const [busy, run] = useBusy();
  return <Empty>{error.message}{retry ? <><br /><Btn size="sm" className="mt-3" disabled={busy} onClick={() => void run(async () => { await retry(); })}>{busy ? '正在重试…' : '重试'}</Btn></> : null}</Empty>;
}
/** Stands where something is asked for with `useLoad`: that it is on its way, or why it did not come; above what is there already,
 *  that it could not be read again. */
export function Pending({of: {data, error, reload}, text}: {of: {data?: unknown; error?: Wrong; reload?: () => unknown}; text?: string}) {
  if (data !== undefined) return error ? <p className="words bad mb-3" role="alert">{error.message}</p> : null;
  return error ? <Failed error={error} retry={reload} /> : <div className="late"><Loading compact text={text} /></div>;
}
