import {Component, useEffect, useState, type ReactNode} from 'react';
import {apiUrl} from '@/api';
import {isMissing, isOld, renew, unsaved} from '@/lib/fresh';
import {Star} from './Mark';
import {Btn} from './parts';

// What breaks stays where it broke: without this one error anywhere leaves an empty page.

/** `at`: when it changes, what is inside gets another chance. `instead`: shown in place of the usual words. */
export class Guard extends Component<{children: ReactNode; at?: string; instead?: ReactNode}, {error: Error | null}> {
  state = {error: null as Error | null};
  static getDerivedStateFromError(error: Error) { return {error}; }
  componentDidUpdate(old: {at?: string}) { if (this.state.error && old.at !== this.props.at) this.setState({error: null}); }
  render() {
    const {error} = this.state;
    if (!error) return this.props.children;
    return this.props.instead === undefined ? <Broken error={error} /> : this.props.instead;
  }
}

function Broken({error}: {error: Error}) {
  const missing = isMissing(error), [offline, setOffline] = useState(false);
  useEffect(() => { if (missing) void isOld().then(old => { if (old && ![...unsaved].some(holds => holds())) renew(); }); }, [missing]);
  const again = async () => {
    // Without a connection a reload would only give the error page of the browser.
    try { await fetch(apiUrl('/version'), {cache: 'no-store'}); location.reload(); } catch { setOffline(true); }
  };
  return (
    <Notice title={missing ? '页面加载失败' : '页面出错了'} text={offline ? '网络连接中断，请稍后重试' : '重新加载后可继续使用，未发送的文字会保留'}>
      <Btn kind="main" onClick={() => void again()}>重新加载</Btn>
      <Btn onClick={back}>返回</Btn>
    </Notice>
  );
}

/** The router counts its pages. Before the first one there is nothing of ours to go back to. */
function back() {
  if ((history.state as {idx?: number} | null)?.idx) { history.back(); return; }
  history.replaceState({idx: 0, key: 'default'}, '', '/');
  dispatchEvent(new PopStateEvent('popstate', {state: history.state}));
}

/** One thing to say, in the middle of an otherwise empty page. */
export function Notice({title, text, children}: {title: string; text: string; children?: ReactNode}) {
  return (
    <div className="grid h-full w-full place-items-center p-8" role="alert">
      <div className="flex max-w-[340px] flex-col items-center text-center">
        <Star size={64} />
        <h1 className="mt-5 text-[17px] font-semibold">{title}</h1>
        <p className="dim mt-1.5 text-[14px]">{text}</p>
        <div className="mt-6 flex gap-2.5">{children}</div>
      </div>
    </div>
  );
}
