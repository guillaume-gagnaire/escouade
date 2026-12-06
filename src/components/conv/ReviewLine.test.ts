import { fireEvent, render, screen } from '@testing-library/svelte';
import { beforeEach, describe, expect, it } from 'vitest';
import { resetApp } from '../../test/ipc';
import ReviewLine from './ReviewLine.svelte';

const meta = { file: 'src/sepa/pain008.ts', kind: 'blocks' as const, count: 1, reasons: ['Garde isoDate'], created: false };

describe('ReviewLine', () => {
  beforeEach(() => resetApp());

  it('says the refusal, its reason and who received it, the note unfolded on demand', async () => {
    const ts = new Date(2026, 11, 5, 14, 6).getTime();
    render(ReviewLine, { review: meta, text: 'Relecture de l’utilisateur : …', name: 'export-sepa', ts, status: 'received' });
    expect(screen.getByText('Tu as refusé un bloc de pain008.ts')).toBeInTheDocument();
    expect(screen.getByText('« Garde isoDate »')).toBeInTheDocument();
    expect(screen.getByText('· reçu par export-sepa à 14:06')).toBeInTheDocument();
    expect(screen.queryByTestId('review-note')).not.toBeInTheDocument();
    await fireEvent.click(screen.getByRole('button', { name: 'Voir la note' }));
    expect(screen.getByTestId('review-note')).toHaveTextContent('Relecture de l’utilisateur : …');
  });

  it('says the file put back, the new file deleted, several blocks, a note in the queue', () => {
    const { unmount } = render(ReviewLine, { review: { ...meta, kind: 'file', reasons: [] }, text: '', name: 'a', status: 'queued' });
    expect(screen.getByText('Tu as remis pain008.ts à son début du tour')).toBeInTheDocument();
    expect(screen.getByText('· en file pour a')).toBeInTheDocument();
    unmount();
    render(ReviewLine, { review: { ...meta, kind: 'blocks', count: 3 }, text: '', name: 'a', status: 'turnEnd' });
    expect(screen.getByText('Tu as refusé 3 blocs de pain008.ts')).toBeInTheDocument();
    expect(screen.getByText('· part à a à la fin de son tour')).toBeInTheDocument();
  });
});
