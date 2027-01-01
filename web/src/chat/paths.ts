// Files on the computer of a Bot, as an answer names them.

const LINE = /(?:[:#]L?(\d+)(?:[-:]L?\d+)?|\((\d+)(?:,\d+)?\))$/;

/** Whether a piece of code is the path of a file. One without a folder could be anything, so it needs one; so does the ending. */
export function isPath(text: string) {
  const path = text.replace(LINE, '');
  if (path.length > 400 || /[*?"<>|\n{}$`]|:\/\/|^[-~]/.test(path) || /:/.test(path.replace(/^[a-z]:[\\/]/i, ''))) return false;
  const whole = /^([a-z]:[\\/]|\/)/i.test(path);
  return /[\\/][^\\/]*\.[a-z][a-z0-9_]{0,11}$/i.test(path) && (whole || !/\s/.test(path)) && !path.startsWith('//');
}

/** Where such a path leads: the page opens it, at the line if there is one. */
export function fileLink(text: string) {
  const [, one, two] = LINE.exec(text) ?? [], line = one ?? two;
  return `/file?${new URLSearchParams({path: text.replace(LINE, ''), ...(line ? {line} : {})})}`;
}
