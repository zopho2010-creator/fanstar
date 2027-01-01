export const time = (d: Date) => d.toLocaleTimeString('zh-CN', {hour: '2-digit', minute: '2-digit', hour12: false});
const midnight = (d: Date) => new Date(d.getFullYear(), d.getMonth(), d.getDate()).getTime();
const date = (d: Date) => d.toLocaleDateString('zh-CN', {...(d.getFullYear() === new Date().getFullYear() ? {} : {year: 'numeric'}), month: 'numeric', day: 'numeric'});

function dayName(d: Date): string {
  const days = Math.round((midnight(new Date()) - midnight(d)) / 86_400_000);
  return days <= 0 ? '' : days === 1 ? '昨天' : days < 7 ? d.toLocaleDateString('zh-CN', {weekday: 'short'}) : date(d);
}
/** In a list: 20:40, 昨天, 周三, 12/3 */
export const when = (at: number) => { const d = new Date(at); return dayName(d) || time(d); };
/** 今天, 昨天, 周三, 12/3 */
export const since = (at: number) => dayName(new Date(at)) || '今天';
/** Between messages: 今天 20:40, 昨天 20:40, 12/3 20:40 */
export const moment = (at: number) => { const d = new Date(at); return `${dayName(d) || '今天'} ${time(d)}`; };
export const fileSize = (n: number) => (n >= 1048576 ? `${(n / 1048576).toFixed(1)} MB` : `${Math.max(1, Math.round(n / 1024))} KB`);
