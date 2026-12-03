/**
 * A ticket dictated on the phone (MO-11, `docs/MOBILE.md` § 3.12, M16): what was said split into its title, its
 * description and its acceptance criteria, to read again and correct before creating it. Pure: the screen calls it at
 * each word heard, and the tests on sentences.
 *
 * - **« critère : … »** (« criterion: … » in English) begins a criterion, until the next one. Said in the plural
 *   (« critères : »), only with its colon: « les critères sont tenus » stays a sentence.
 * - **« titre : … »** at the start says the title, up to the end of its sentence. Else the title is the first sentence
 *   of what was said, cut at a word when it is long.
 * - **The description** is what was said before the first criterion, the title's sentence aside when it was named.
 */

export interface Dictated {
  title: string;
  description: string;
  criteria: string[];
}

/** A title longer than this is cut at a word. */
export const TITLE_MAX = 80;

/** A criterion begins here (French and English, whatever the app's language: a phone may dictate in the other). */
const CRITERION = /(?<!\p{L})(?:crit[eè]re|criterion|crit[eè]res\s*:|criteria\s*:|acceptance criterion)(?!\p{L})\s*[:,.]?\s*/giu;

/** The title named at the start. */
const TITLE = /^\s*(?:titre|title)(?!\p{L})\s*[:,.]?\s*/iu;

/** Spaces made one, as the recognizers and the keyboard leave them. */
const squeeze = (s: string): string => s.replace(/\s+/g, ' ').trim();

/** A piece made a field: its first letter capital, without its trailing punctuation. */
function field(s: string): string {
  const v = squeeze(s)
    .replace(/^[\s:,;.\-–—]+/, '')
    .replace(/[\s:,;.\-–—]+$/, '');
  return v ? v.charAt(0).toLocaleUpperCase() + v.slice(1) : '';
}

/** The first sentence of `text`, and what follows it. */
function firstSentence(text: string): [string, string] {
  const m = /^(.+?[.!?…])(?:\s+|$)/su.exec(text);
  return m ? [m[1], text.slice(m[0].length)] : [text, ''];
}

/** A title cut at a word when it is long. */
export function shortTitle(s: string, max = TITLE_MAX): string {
  if (s.length <= max) return s;
  const cut = s.slice(0, max + 1);
  const space = cut.lastIndexOf(' ');
  return field(space > max / 2 ? cut.slice(0, space) : s.slice(0, max));
}

/** What was said, split. */
export function splitDictation(said: string): Dictated {
  const text = squeeze(said);
  const pieces = text.split(CRITERION);
  const body = pieces[0];
  const criteria = pieces.slice(1).map(field).filter(Boolean);
  const named = TITLE.exec(body);
  if (named) {
    const [title, rest] = firstSentence(body.slice(named[0].length));
    return { title: shortTitle(field(title)), description: squeeze(rest), criteria };
  }
  const [first] = firstSentence(body);
  return { title: shortTitle(field(first)), description: squeeze(body), criteria };
}

/** What the screen shows of the dictation: the phrases settled, then the one under way. */
export function joinHeard(settled: string, partial: string): string {
  return squeeze(`${settled} ${partial}`);
}
