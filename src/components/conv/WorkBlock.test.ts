import { render, screen, waitFor } from '@testing-library/svelte';
import userEvent from '@testing-library/user-event';
import { createRawSnippet } from 'svelte';
import { beforeEach, describe, expect, it, vi } from 'vitest';
import { setLang } from '../../lib/i18n';
import { app } from '../../lib/state.svelte';
import type { WorkBlock as Block } from '../../lib/workgroups';
import { agent, fakeBackend, resetApp } from '../../test/ipc';
import TurnCard from './TurnCard.svelte';
import WorkBlock from './WorkBlock.svelte';

const body = createRawSnippet(() => ({ render: () => '<p>le fil du travail</p>' }));
const block = (over: Partial<Block> = {}): Block => ({
  kind: 'work',
  id: 'w1',
  items: [],
  steps: 9,
  thoughts: 2,
  reads: 3,
  commands: 3,
  failed: 0,
  files: [
    { path: 'src/lib/export/csv.ts', abs: 'C:/code/demo-api/src/lib/export/csv.ts', add: 68, del: 1, created: true },
    { path: 'src/routes/+page.svelte', abs: 'C:/code/demo-api/src/routes/+page.svelte', add: 12, del: 3, created: false },
  ],
  add: 80,
  del: 4,
  startTs: 1_000,
  endTs: 215_000,
  live: false,
  ...over,
});

describe('WorkBlock', () => {
  beforeEach(() => resetApp());

  it('sums up the work folded: steps, files with their lines, commands, duration, and the files to open', () => {
    render(WorkBlock, { block: block(), agent: agent({ status: 'done' }), open: false, onToggle: () => {}, body });
    const head = screen.getByRole('button', { expanded: false });
    expect(head).toHaveAccessibleName('Travail, 9 étapes, 2 fichiers (lignes : 80 en plus, 4 en moins), 3 commandes, 3m 34s');
    expect(head.textContent).toContain('2 fichiers +80 −4');
    // Its thread is not drawn while it is folded.
    expect(screen.queryByText('le fil du travail')).toBeNull();
    const files = screen.getAllByTestId('work-file');
    expect(files.map((f) => f.textContent)).toEqual(['csv.ts+68−1nouveau', '+page.svelte+12−3']);
  });

  it('says reads and thoughts when the work changed no file, and what failed', () => {
    render(WorkBlock, {
      block: block({ files: [], add: 0, del: 0, commands: 0, steps: 4, thoughts: 1, failed: 1 }),
      agent: agent(),
      open: false,
      onToggle: () => {},
      body,
    });
    expect(screen.getByRole('button')).toHaveAccessibleName('Travail, 4 étapes, 1 réflexion, 3 lectures, 1 échec, 3m 34s');
    expect(screen.queryByRole('list')).toBeNull();
  });

  it('unfolds and folds from its line, at the keyboard too', async () => {
    const onToggle = vi.fn();
    const { rerender } = render(WorkBlock, { block: block(), agent: agent(), open: false, onToggle, body });
    await userEvent.click(screen.getByRole('button', { expanded: false }));
    expect(onToggle).toHaveBeenLastCalledWith(true);
    await rerender({ open: true });
    const head = screen.getByRole('button', { expanded: true });
    expect(screen.getByText('le fil du travail')).toBeInTheDocument();
    expect(head.getAttribute('aria-controls')).toBe('work-w1');
    head.focus();
    await userEvent.keyboard('{Enter}');
    expect(onToggle).toHaveBeenLastCalledWith(false);
  });

  it('says the work under way, counted to now', () => {
    app.now = 61_000;
    render(WorkBlock, {
      block: block({ live: true, endTs: null }),
      agent: agent({ status: 'running' }),
      open: true,
      onToggle: () => {},
      body,
    });
    expect(screen.getByRole('button', { expanded: true })).toHaveAccessibleName(/^Au travail, .*, 1m 00s$/);
  });

  it('says what the agent does now, folded under way: its last step as its row names it, and whether it runs (ESC-88)', async () => {
    app.now = 61_000;
    const a = agent({ status: 'running', cwd: 'C:/code/demo-api' });
    const thought = { kind: 'thinking', id: 't1', ts: 1_000, text: 'Je regarde', streaming: false } as const;
    const bash = {
      kind: 'tool',
      id: 'c1',
      ts: 2_000,
      name: 'Bash',
      input: { command: 'npm test -- --run\nnpm run lint' },
      status: 'running',
    } as unknown as Block['items'][number];
    const { rerender } = render(WorkBlock, {
      block: block({ live: true, endTs: null, items: [thought, bash], steps: 2, files: [], add: 0, del: 0 }),
      agent: a,
      open: false,
      onToggle: () => {},
      body,
    });
    const head = screen.getByRole('button', { expanded: false });
    expect(head).toHaveAccessibleName('Au travail, Bash npm test -- --run, 2 étapes, 3 commandes, 2 réflexions, 3 lectures, 1m 00s');
    const now = screen.getByTestId('work-now');
    expect(now.querySelector('.badge')?.textContent?.trim()).toBe('Bash');
    // Its first line only, as its row in the thread starts.
    expect(now.querySelector('.arg')?.textContent).toBe('npm test -- --run');
    expect(screen.getByTestId('work-now-running')).toHaveClass('on');
    expect(head.textContent).toContain('2 étapes');
    // A thought that comes after: named so, the ring kept while it streams.
    await rerender({
      block: block({
        live: true,
        endTs: null,
        items: [thought, { ...bash, status: 'ok' } as Block['items'][number], { ...thought, id: 't2', streaming: true }],
        steps: 3,
        files: [],
      }),
    });
    expect(screen.getByTestId('work-now').textContent?.trim()).toBe('Réflexion');
    expect(screen.getByTestId('work-now-running')).toHaveClass('on');
    // Its step done, the ring keeps its place, hidden: the line does not move.
    await rerender({ block: block({ live: true, endTs: null, items: [thought, { ...bash, status: 'ok' } as Block['items'][number]] }) });
    expect(screen.getByTestId('work-now-running')).not.toHaveClass('on');
    // Unfolded, the thread says it; done, the summary is back.
    await rerender({ open: true });
    expect(screen.queryByTestId('work-now')).toBeNull();
    await rerender({ open: false, block: block() });
    expect(screen.queryByTestId('work-now')).toBeNull();
    expect(screen.getByRole('button', { expanded: false }).textContent).toContain('2 fichiers +80 −4');
  });

  it('opens a file of the work in the editor, against its base, on the agent’s worktree', async () => {
    fakeBackend({ fs_tree: () => ({ root: 'C:/code/demo-api/.claude/worktrees/x', files: [], truncated: false }) });
    const a = agent({
      status: 'done',
      cwd: 'C:\\code\\demo-api\\.claude\\worktrees\\x',
      worktree: { path: 'C:\\code\\demo-api\\.claude\\worktrees\\x', branch: 'ccm/x', baseBranch: 'main' },
    });
    const files = [{ path: 'src/auth.ts', abs: 'C:/code/demo-api/.claude/worktrees/x/src/auth.ts', add: 12, del: 3, created: false }];
    render(WorkBlock, { block: block({ files }), agent: a, open: false, onToggle: () => {}, body });
    await userEvent.click(screen.getByRole('button', { name: 'Voir les changements de src/auth.ts dans l’éditeur' }));
    await waitFor(() => expect(app.editor.p1?.places.a1?.active).toBe('src/auth.ts'));
    expect(app.editor.p1.reveal).toMatchObject({ path: 'src/auth.ts', diff: true });
  });

  it('says the live review: « · 1 à relire » in its header, each file’s state on its chip (LR-5)', () => {
    const files: Block['files'] = [
      { path: 'src/a.ts', abs: 'C:/w/src/a.ts', add: 2, del: 1, created: false, review: 'toReview' },
      { path: 'src/b.ts', abs: 'C:/w/src/b.ts', add: 2, del: 1, created: false, review: 'reviewed' },
      { path: 'src/c.ts', abs: 'C:/w/src/c.ts', add: 2, del: 1, created: false, review: 'partlyRefused' },
    ];
    render(WorkBlock, { block: block({ files }), agent: agent({ status: 'done' }), open: false, onToggle: () => {}, body });
    const head = screen.getByRole('button', { expanded: false });
    expect(head.textContent).toContain('·1 à relire');
    expect(head.getAttribute('aria-label')).toContain('1 à relire');
    const chips = screen.getAllByTestId('work-file');
    expect(chips.map((c) => c.dataset.review)).toEqual(['toReview', 'reviewed', 'partlyRefused']);
    expect(chips.map((c) => c.textContent)).toEqual(['a.ts+2−1à relire', 'b.ts+2−1', 'c.ts+2−1refusé en partie']);
    expect(chips[0]).toHaveAccessibleName('Relire src/a.ts dans l’éditeur (à relire)');
  });

  it('opens a file of the turn under review in the review, the follow turned on (LR-5)', async () => {
    const backend = fakeBackend({
      review_turn: () => ({
        agent: 'a1',
        open: false,
        files: [
          {
            path: 'src/a.ts',
            root: 'C:/w',
            created: false,
            deleted: false,
            add: 2,
            del: 1,
            state: 'toReview',
            hash: 'h',
            origin: 'kept',
            mark: null,
            blocks: [{ id: 'b1', state: 'toReview', oldStart: 3, oldLines: 1, newStart: 3, newLines: 2, lines: ['-a', '+b', '+c'] }],
          },
        ],
        reviewed: 0,
        total: 1,
      }),
    });
    const files: Block['files'] = [{ path: 'src/a.ts', abs: 'C:/w/src/a.ts', add: 2, del: 1, created: false, review: 'toReview' }];
    const a = agent({ status: 'done' });
    app.agents[a.id] = a;
    render(WorkBlock, { block: block({ files }), agent: a, open: false, onToggle: () => {}, body });
    await userEvent.click(screen.getByTestId('work-file'));
    const { follow } = await import('../../lib/follow.svelte');
    expect(follow.isOn(a.id)).toBe(true);
    await waitFor(() => expect(backend.called('review_turn').length).toBeGreaterThan(0));
    // Not against its base: the review opens it.
    expect(app.editor.p1?.reveal ?? null).toBeNull();
  });

  it('speaks English', () => {
    setLang('en');
    try {
      render(WorkBlock, { block: block(), agent: agent(), open: false, onToggle: () => {}, body });
      expect(screen.getByRole('button', { expanded: false })).toHaveAccessibleName(
        'Work, 9 steps, 2 files (lines: 80 added, 4 removed), 3 commands, 3m 34s',
      );
      expect(screen.getAllByTestId('work-file')[0].textContent).toBe('csv.ts+68−1new');
    } finally {
      setLang('fr');
    }
  });
});

describe('TurnCard with the work in blocks', () => {
  beforeEach(() => resetApp());

  it('counts the files the blocks already show, without listing them again', () => {
    render(TurnCard, {
      item: { kind: 'turn', id: 'r1', ts: 1, durationMs: 1000, cost: 0, tokens: 0, isError: false, interrupted: false, error: null },
      agent: agent({ status: 'done' }),
      last: true,
      edits: [{ path: 'src/auth.ts', add: 12, del: 3 }],
      listed: false,
    });
    expect(screen.getByText('1 fichier modifié')).toBeInTheDocument();
    expect(screen.queryByRole('list')).toBeNull();
  });
});
