// Whether each block of an agent's work is open (ESC-12), kept per conversation in the WebView's storage. A block the
// user never touched is folded, under way as done (ESC-88: folded under way, its header says what the agent does). One
// they opened or folded stays so. « Tout replier / tout déplier » (Ctrl+Shift+E) sets every block of the conversation
// on screen; one that comes later is folded.
import { readPref, writePref } from './prefs';

const PREF = 'conv.workFolds';
/** The conversations kept, the latest touched last: the oldest go first. */
const KEEP = 200;
/** The blocks kept by conversation, the latest touched last. */
const KEEP_BLOCKS = 400;

interface ConvFolds {
  blocks: Record<string, boolean>;
}

function read(): Record<string, ConvFolds> {
  try {
    const v = JSON.parse(readPref(PREF) ?? '{}');
    return v && typeof v === 'object' && !Array.isArray(v) ? v : {};
  } catch {
    return {};
  }
}

class WorkFolds {
  byAgent = $state<Record<string, ConvFolds>>(read());
  /** The conversations on screen: how to fold or unfold all of their blocks (the shortcut acts on the focused one). */
  togglers = new Map<string, () => void>();

  /** Whether a block is open: as the user left it, else folded, its work under way or done (ESC-88); else `untouched`
   *  (the frame of the first launch keeps the work under way open, ESC-101). */
  isOpen(agentId: string, blockId: string, untouched = false): boolean {
    return this.byAgent[agentId]?.blocks[blockId] ?? untouched;
  }

  set(agentId: string, blockId: string, open: boolean) {
    this.setAll(agentId, [blockId], open);
  }

  /** The blocks `ids` of the conversation open, or folded. */
  setAll(agentId: string, ids: string[], open: boolean) {
    const c = this.touch(agentId);
    for (const id of ids) {
      delete c.blocks[id];
      c.blocks[id] = open;
    }
    const kept = Object.keys(c.blocks);
    for (const id of kept.slice(0, Math.max(0, kept.length - KEEP_BLOCKS))) delete c.blocks[id];
    this.save();
  }

  /** The conversation's state, moved to the end (the latest touched) and made if it was not kept. */
  private touch(agentId: string): ConvFolds {
    const c = this.byAgent[agentId] ?? { blocks: {} };
    delete this.byAgent[agentId];
    this.byAgent[agentId] = c;
    const ids = Object.keys(this.byAgent);
    for (const id of ids.slice(0, Math.max(0, ids.length - KEEP))) delete this.byAgent[id];
    return this.byAgent[agentId];
  }

  private save() {
    writePref(PREF, JSON.stringify($state.snapshot(this.byAgent)));
  }
}

export const workFolds = new WorkFolds();
