/** What the user reads when something didn't work. The words are in `locales`. */
import { any, has, t } from './i18n';

export interface Failure {
  code: string;
  detail: string;
}

/** Codes where the service's own words help, because ours can't say what is wrong. */
const explained = new Set(['credit', 'model', 'blocked', 'disk', 'save', 'other', 'copy']);

/** Nothing went wrong: the user only has to do something first. */
export const isHint = (code: string) => ['nothing', 'nomessage', 'notext', 'notextbox', 'notlisted', 'nothingcopied', 'nodraft', 'composing', 'long'].includes(code);

/** What happened and what to do about it. */
export function plainText(code: string): [string, string] {
  if (!has(`failures.${code}.what`)) return [t('failures.unknown.what'), ''];
  const buttons = { worksIn: t('settings.worksIn'), another: t('chatgpt.another') };
  return [any.t(`failures.${code}.what`, buttons), has(`failures.${code}.todo`) ? any.t(`failures.${code}.todo`, buttons) : ''];
}

/** For the bubble, which has little room. The settings window can show every detail. */
export function failureText({ code, detail }: Failure): [string, string] {
  const [what, todo] = plainText(code);
  return detail && (explained.has(code) || !has(`failures.${code}.what`)) ? [what, `${todo} (${detail})`.trim()] : [what, todo];
}

/** Why there is a copy to take instead of the text being swapped. `mine` is for the user's own text. */
export function offerText(why: string, mine: boolean): [string, string] {
  const what = why === 'unsure' ? t('offers.check') : mine ? t('offers.notPutBack') : t('offers.notChanged');
  return [what, any.t(`offers.why.${why}`)];
}
