// The controls' scale (ESC-71): finds, in the `<style>` of the components, a height or a font size set by hand on a button
// or a segment, instead of the scale's tokens of src/app.css (`--control-*`). Read by src/control-scale.test.ts.
import { parse } from 'svelte/compiler';

/** A height or a font size set by hand on a button: where, on what, and how. */
export interface ControlRule {
  /** The component, from src/ (`components/Conversation.svelte`). */
  file: string;
  /** The selector's part that names the button (`.vseg button`), as written. */
  selector: string;
  /** `height`, `min-height`, `font-size` or `font`. */
  property: string;
  value: string;
}

const PROPERTIES = new Set(['height', 'min-height', 'font-size', 'font']);

/** A class that names a control: a button (`btn`, `icon-btn`, `send-btn`…) or a segment (`seg`, `vseg`, `layout-seg`,
 *  `segmented`…). */
const CONTROL_CLASS = /(^|-)(btn|seg|segmented)(-|$)|^btn|seg$/;

/** The last compound of a complex selector, the element it styles, without its pseudo-classes nor `:global( )`. */
export function subject(selector: string): string {
  let s = selector.replace(/:global\(([^()]*(?:\([^()]*\)[^()]*)*)\)/g, '$1');
  // Top-level combinators and spaces only: what is in parentheses (`:not(.a .b)`, `:has(...)`) stays with its compound.
  let depth = 0;
  let last = 0;
  for (let i = 0; i < s.length; i++) {
    const c = s[i];
    if (c === '(' || c === '[') depth++;
    else if (c === ')' || c === ']') depth--;
    else if (depth === 0 && /[\s>+~]/.test(c)) last = i + 1;
  }
  s = s.slice(last);
  // Its pseudo-classes and pseudo-elements, with their arguments.
  return s.replace(/::?[\w-]+(\((?:[^()]|\([^()]*\))*\))?/g, '');
}

/** The classes that only say a control's kind or size (`.btn.primary`, `.btn.small`): they name no button of their own. */
const MODIFIERS = new Set([
  'btn',
  'icon-btn',
  'primary',
  'ghost',
  'danger',
  'small',
  'sm',
  'xs',
  'md',
  'lg',
  'icon',
  'icon-only',
  'on',
  'active',
  'quiet',
  'wide',
]);

/** The classes a component gives to its `.btn` and `.icon-btn` (`class="btn primary send"` → `send`): a selector on one
 *  of them styles a button too. */
export function buttonClasses(source: string): Set<string> {
  const markup = source.replace(/<style[\s\S]*?<\/style>/g, '').replace(/<script[\s\S]*?<\/script>/g, '');
  const found = new Set<string>();
  for (const m of markup.matchAll(/\bclass="([^"]*)"/g)) {
    const tokens = m[1]
      .replace(/\{[^}]*\}/g, ' ')
      .split(/\s+/)
      .filter(Boolean);
    if (!tokens.includes('btn') && !tokens.includes('icon-btn')) continue;
    for (const c of tokens) if (!MODIFIERS.has(c)) found.add(c);
  }
  return found;
}

/** Whether the element a selector styles is a button or a segment (`own`: the classes of the component's buttons). */
export function isControl(selector: string, own: Set<string> = new Set()): boolean {
  const s = subject(selector);
  if (/^button\b/.test(s)) return true;
  if (/\[role=?['"]?(button|tab)/.test(s)) return true;
  for (const m of s.matchAll(/\.([\w-]+)/g)) if (CONTROL_CLASS.test(m[1]) || own.has(m[1])) return true;
  return false;
}

/** The comment right before a rule, if any. */
function commentBefore(source: string, start: number): string | null {
  const before = source.slice(0, start).trimEnd();
  if (!before.endsWith('*/')) return null;
  const open = before.lastIndexOf('/*');
  return open < 0 ? null : before.slice(open);
}

/** An exception is written right above its rule, with its reason in words: `/* off-scale: a menu's row, not a button *\/`. */
export function offScale(comment: string | null): boolean {
  return !!comment && /off-scale:\s*\S[\s\S]{10,}/.test(comment);
}

/** Whether a value is the scale's: a token `--control-*`, or no size at all (`auto`, `100%`, `inherit`…). */
export function onScale(value: string): boolean {
  if (/var\(--control-/.test(value)) return true;
  return !/\d(px|rem|em)\b/.test(value);
}

type Node = { type: string; start: number; end: number; [k: string]: unknown };

/** The rules of a component that set a height or a font size by hand on a control. */
export function controlRules(file: string, source: string): ControlRule[] {
  const ast = parse(source, { modern: true }) as unknown as { css: { children: Node[] } | null };
  if (!ast.css) return [];
  const own = buttonClasses(source);
  const found: ControlRule[] = [];
  const walk = (nodes: Node[]) => {
    for (const node of nodes) {
      const block = node.block as { children: Node[] } | null | undefined;
      if (node.type === 'Rule') {
        const prelude = node.prelude as { children: Node[] };
        const selectors = prelude.children.map((c) => source.slice(c.start, c.end).trim());
        const exempt = offScale(commentBefore(source, node.start));
        const controls = exempt ? [] : selectors.filter((x) => isControl(x, own));
        for (const d of block?.children ?? []) {
          if (d.type !== 'Declaration') continue;
          const property = String(d.property).toLowerCase();
          const value = String(d.value).trim();
          if (!PROPERTIES.has(property) || onScale(value)) continue;
          for (const selector of controls) found.push({ file, selector, property, value });
        }
      }
      if (block) walk(block.children.filter((c) => c.type === 'Rule' || c.type === 'Atrule'));
    }
  };
  walk(ast.css.children);
  return found;
}
