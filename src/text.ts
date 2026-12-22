/** Everything the user reads that isn't a label right where it is used. */

export interface Failure {
  code: string;
  detail: string;
}

/** The first sentence says what happened, the rest what to do. */
const failures: Record<string, string> = {
  // The two shortcuts
  nothing: 'Point at a message, or type your own first.',
  nomessage: 'Point at a message, then try again.',
  notext: 'This message has no text.',
  notextbox: 'Click in the box where you type your message first.',
  notlisted: 'This app hides what you type. Add it to “Works in” in the settings first.',
  nothingcopied: 'Click in the message you are typing, then try again.',
  clipboard: "WordTaxi can't use your clipboard right now. Copy something else, then try again.",
  nodraft: 'Type your message first.',
  composing: 'Finish the word you are typing first.',
  long: 'This is too long to translate.',
  copy: "Couldn't copy.",
  // Any translator
  engine: 'WordTaxi has no translator yet. Choose one first.',
  nokey: 'The API key is missing. Add it first.',
  key: "The API key wasn't accepted. Check that it is complete and still works.",
  credit: 'Your account with this service is out of credit. Add some there, or change the translator.',
  limit: 'Too many requests. Wait a moment.',
  model: "This model isn't available. Pick another one.",
  down: 'The service has a problem right now. Try again.',
  offline: "Couldn't reach the service. Check your connection.",
  timeout: 'It took too long. Try again.',
  refused: 'The model refused to translate this.',
  empty: 'The model sent nothing back. Try again.',
  noreply: 'The model on this PC can only translate.',
  cut: 'The translation was cut off. Try again.',
  // ChatGPT
  signin: 'Your ChatGPT sign-in has ended. Sign in again.',
  turneddown: 'OpenAI turned down this sign-in. If you used a different account than last time, pick “Another account” first.',
  rejected: "OpenAI didn't accept your sign-in. Sign in again.",
  declined: "WordTaxi may not use your ChatGPT plan yet. Sign in again and allow it.",
  otheraccount: 'You signed in with a different account than the one picked here. Pick “Another account” and try again.',
  plan: "This ChatGPT account can't be used here. OpenAI only allows Plus and Pro plans.",
  blocked: "OpenAI didn't allow this request.",
  planlimit: "You've reached a limit of your ChatGPT plan. Look at your usage, or change the translator.",
  notrevoked: "You're signed out here, but OpenAI couldn't be told. You can also disconnect WordTaxi in ChatGPT's settings.",
  browser: "Couldn't open your browser.",
  // This PC
  download: "The model isn't on this PC yet. Download it first.",
  disk: "Couldn't set up the model.",
  // Settings
  shortcut: 'Use a letter or a number with Ctrl or Alt, or an F key.',
  onlyalone: 'This key alone is a part of other shortcuts. Take an F key, or a letter with Ctrl or Alt.',
  typing: 'This key is for typing. Press Ctrl or Alt with it, or take an F key.',
  editing: 'You need these keys for copying and editing. Pick others.',
  altgr: 'Ctrl with Alt types special letters on many keyboards. Pick others.',
  altalone: 'Alt opens menus. Use Ctrl or Shift, or press another key with it.',
  closes: 'These keys close the window. Pick others.',
  winkey: 'The Windows key belongs to Windows. Pick another one.',
  f12: 'Windows keeps F12 for itself. Pick another one.',
  clash: 'The first press would already do the other job.',
  save: "Couldn't save.",
  startup: "Windows didn't allow this.",
};

/** Codes where the service's own words help, because ours can't say what is wrong. */
const explained = new Set(['credit', 'model', 'blocked', 'disk', 'save', 'other', 'copy']);

/** Nothing went wrong: the user only has to do something first. */
export const isHint = (code: string) => ['nothing', 'nomessage', 'notext', 'notextbox', 'notlisted', 'nothingcopied', 'nodraft', 'composing', 'long'].includes(code);

/** What happened and what to do about it. */
export function plainText(code: string): [string, string] {
  const text = failures[code] ?? 'Something went wrong.';
  const end = text.indexOf('. ');
  return end < 0 ? [text, ''] : [text.slice(0, end + 1), text.slice(end + 2)];
}

/** For the bubble, which has little room. The settings window can show every detail. */
export function failureText({ code, detail }: Failure): [string, string] {
  const [what, todo] = plainText(code);
  return detail && (explained.has(code) || !failures[code]) ? [what, `${todo} (${detail})`.trim()] : [what, todo];
}

/** Why there is a copy to take instead of the text being swapped. `mine` is for the user's own text. */
export function offerText(why: string, mine: boolean): [string, string] {
  if (why === 'unsure') return ['Check the text box before you send.', "It doesn't show what WordTaxi typed. This is your own text:"];
  return [mine ? "Your own text wasn't put back." : "Your text wasn't changed.", offers[why]];
}

export const offers: Record<string, string> = {
  changed: 'Something changed in the meantime.',
  rich: 'It has a mention, emoji or code that would break.',
  lost: 'The translation changed a link or lost an emoji.',
  clipboard: "It needs your clipboard, which is busy or holds something that couldn't be put back.",
  fixed: "This app didn't take the new text.",
  unsure: '',
};
