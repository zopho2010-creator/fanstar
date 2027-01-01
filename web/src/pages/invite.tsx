import {useEffect, useState} from 'react';
import {Copy, Share2} from 'lucide-react';
import {api} from '@/api';
import {canShare, share} from '@/device';
import {copy} from '@/lib/clipboard';
import {useSite} from '@/lib/site';
import {useStore} from '@/sync/store';
import {Btn} from '@/ui/parts';
import {openPopup, Popup} from '@/ui/popups';

/** Makes a new link at once: it is the only thing one can want here. */
export function inviteFriend(done?: () => void) { openPopup(<Invite done={done} />); }

function Invite({done}: {done?: () => void}) {
  const [code, setCode] = useState(''), [wrong, setWrong] = useState(''), name = useStore(s => s.me?.name), site = useSite();
  useEffect(() => {
    let on = true;
    api<{code: string}>('POST', '/invites', {}).then(r => { if (on) { setCode(r.code); done?.(); } }, error => on && setWrong(error.message));
    return () => { on = false; };
  }, [done]);
  const link = code && `${site}/join/${code}`;
  return (
    <Popup title="邀请朋友">
      {wrong ? <p className="bad pb-3">{wrong}</p> : (
        <div className="flex flex-col gap-3 pb-2">
          <div className="box"><span className="code min-h-[21px]">{link}</span></div>
          <p className="words">限一人，7 天内有效</p>
          <div className="pairbtn">
            <Btn icon={Copy} disabled={!link} onClick={() => void copy(link)}>复制</Btn>
            {canShare() ? <Btn kind="main" icon={Share2} disabled={!link} onClick={() => void share(`${name}邀请你来繁星`, link)}>分享链接</Btn> : <Btn kind="main" disabled={!link} onClick={() => void copy(`${name}邀请你来繁星：${link}`, '已复制邀请信息')}>复制邀请信息</Btn>}
          </div>
        </div>
      )}
    </Popup>
  );
}
