/** The code in what somebody typed or pasted: the code itself, a link, or a whole message with the link in it. */
export const codeOf = (text: string) => /\/join\/([\w-]+)/.exec(text)?.[1] ?? text.trim();
