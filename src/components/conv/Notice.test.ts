import { fireEvent, render, screen } from '@testing-library/svelte';
import { describe, expect, it } from 'vitest';
import { setLang } from '../../lib/i18n';
import { app } from '../../lib/state.svelte';
import type { NoticeItem } from '../../lib/types';
import Notice from './Notice.svelte';

const notice = (over: Partial<NoticeItem>): NoticeItem => ({ kind: 'notice', id: 'n1', ts: 1, level: 'info', text: '', ...over });

describe('Notice', () => {
  it('says a line as it is', () => {
    render(Notice, { item: notice({ text: 'Compacté : 12 k tokens' }) });
    expect(screen.getByText('Compacté : 12 k tokens')).toHaveClass('notice', 'info');
  });

  it('draws the switch of account past the threshold as a separator, the account it goes on on in bold (choice 24)', () => {
    render(Notice, {
      item: notice({ level: 'switch', text: 'L’agent passe sur le compte Pro : Principal est à 90 % de sa fenêtre de 5 h.' }),
    });
    const sep = screen.getByRole('separator');
    expect(sep).toHaveAccessibleName('L’agent passe sur le compte Pro : Principal est à 90 % de sa fenêtre de 5 h.');
    expect(sep.querySelector('b')).toHaveTextContent(/^L’agent passe sur le compte Pro$/);
  });
});

// WB-6 (ESC-716): the Windows barrier's refusals (W3, W4), the core's words shown as text, with the gesture.
describe('Notice of the Windows barrier', () => {
  it('says the barrier’s words as text and opens the project’s « Projet privé »', async () => {
    app.modal = null;
    const text =
      'La barrière de « Projet privé » ne peut pas tenir sur E:\app : son volume (exFAT) ne garde pas de droits d’accès. L’agent n’est pas lancé. Déplace le projet sur un volume NTFS, ou retire « Projet privé ». <img src=x onerror=alert(1)>';
    render(Notice, { item: notice({ level: 'barrier', text, project: 'p9' }) });
    const note = screen.getByRole('note', { name: 'Barrière de « Projet privé »' });
    expect(note).toHaveTextContent(text);
    expect(note.querySelector('img')).toBeNull();
    await fireEvent.click(screen.getByRole('button', { name: 'Ouvrir « Projet privé »' }));
    expect(app.modal).toEqual({ kind: 'settings', page: 'privacy', projectId: 'p9' });
  });

  it('has no gesture without its project, and is said in English', () => {
    setLang('en');
    render(Notice, { item: notice({ level: 'barrier', text: 'Windows refused this access: it’s the “Private project” barrier.' }) });
    expect(screen.getByRole('note', { name: '“Private project” barrier' })).toHaveTextContent('Windows refused this access');
    expect(screen.queryByRole('button')).toBeNull();
  });
});
