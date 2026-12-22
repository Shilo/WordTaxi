/** Everything the user reads that isn't a label right where it is used. */

export interface Failure {
  code: string;
  detail: string;
}

const failures: Record<string, string> = {
  // The two shortcuts
  nomessage: 'Point at a message, then press the shortcut again.',
  notext: 'That message has no text.',
  notextbox: 'Click in the box where you type your message first.',
  nothingcopied: "I couldn't get any text here. Click in your message, then press the shortcut again.",
  clipboard: "Your clipboard is busy, or holds something I couldn't put back. Copy something else, then try again.",
  nodraft: 'Type your message first.',
  composing: 'Finish the word you are typing first.',
  long: 'This is too long to translate.',
  copy: "Couldn't copy.",
  // The engine
  engine: 'Pick how to translate first.',
  nokey: 'Add your API key first.',
  key: "The key wasn't accepted.",
  credit: 'Your account with this service is out of credit.',
  limit: 'Too many requests. Wait a moment.',
  model: "This model isn't available. Pick another one.",
  down: 'The service has a problem right now. Try again.',
  offline: "Couldn't reach the service. Check your connection.",
  timeout: 'It took too long. Try again.',
  refused: 'The model refused to translate this.',
  empty: 'The model sent nothing back. Try again.',
  cut: 'The translation was cut off. Try again.',
  // ChatGPT
  signin: 'Your ChatGPT sign-in has ended. Sign in again.',
  turneddown: "OpenAI turned down this sign-in. If you used a different account than last time, pick “Another account” first.",
  rejected: "OpenAI didn't accept your sign-in. Sign out, then sign in again.",
  declined: "ChatGPT plan use wasn't allowed. Sign in again and allow it.",
  otheraccount: 'You signed in with a different account than the one picked here. Pick “Another account” and try again.',
  plan: "This ChatGPT account can't be used here. OpenAI only allows Plus and Pro plans.",
  blocked: "OpenAI didn't allow this request.",
  planlimit: "You've reached a limit of your ChatGPT plan.",
  notrevoked: "You're signed out here, but OpenAI couldn't be told. You can also disconnect the app in ChatGPT's settings.",
  browser: "Couldn't open your browser.",
  // This PC
  download: 'Download the model first.',
  disk: "Couldn't set up the model.",
  // Settings
  shortcut: 'Use Alt or Ctrl together with a letter, a number or an F key.',
  sameshortcut: 'The two shortcuts must differ.',
  save: "Couldn't save.",
};

/** Codes where the service's own words help, because ours can't say what is wrong. */
const explained = new Set(['credit', 'model', 'blocked', 'disk', 'save', 'other', 'copy']);

export const plainText = (code: string) => failures[code] ?? 'Something went wrong.';

/** For the bubble, which has little room. The settings window shows every detail on a line of its own. */
export function failureText({ code, detail }: Failure): string {
  const ours = plainText(code);
  return detail && (explained.has(code) || !failures[code]) ? `${ours} (${detail})` : ours;
}

/** Failures that the settings window can fix. */
export const fixedInSettings = (code: string) =>
  ['engine', 'nokey', 'key', 'credit', 'model', 'signin', 'rejected', 'declined', 'plan', 'blocked', 'planlimit', 'download'].includes(code);

export const offers: Record<string, string> = {
  changed: 'Something changed while I was translating, so I left your text alone.',
  rich: 'It has a mention, emoji or code that typing would break, so I left your text alone.',
  lost: 'The translation changed a link or lost an emoji, so I left your text alone.',
  clipboard: "I'd need your clipboard for this, but it's busy or holds something I couldn't put back.",
  fixed: "This app didn't take the translation, so your text is still there.",
  unsure: "Check the text box before you send: it doesn't show what I typed. This is your own text:",
};
