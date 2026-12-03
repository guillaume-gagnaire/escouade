// A ticket dictated on the phone (MO-11): what was said split into its title, its description and its criteria.
import { describe, expect, it } from 'vitest';
import { joinHeard, shortTitle, splitDictation, TITLE_MAX } from './dictation';

describe('a dictation split into a ticket', () => {
  it('takes the title from the first sentence and each « critère : » as a criterion', () => {
    const said =
      'Reste dû sur le PDF après un avoir partiel. Quand une facture payée reçoit un avoir partiel, le reste dû doit apparaître. ' +
      'Critère : le PDF de FAC-38 montre le reste dû et la date de l’avoir. Critère : les tests e2e couvrent un avoir partiel sur une facture payée.';
    expect(splitDictation(said)).toEqual({
      title: 'Reste dû sur le PDF après un avoir partiel',
      description:
        'Reste dû sur le PDF après un avoir partiel. Quand une facture payée reçoit un avoir partiel, le reste dû doit apparaître.',
      criteria: [
        'Le PDF de FAC-38 montre le reste dû et la date de l’avoir',
        'Les tests e2e couvrent un avoir partiel sur une facture payée',
      ],
    });
  });

  it('hears « critère » without its colon, as Android’s dictation writes it, and in any case', () => {
    const said = 'relances automatiques à J+15 critère un mail part quinze jours après l échéance CRITÈRE, le client peut se désinscrire';
    expect(splitDictation(said)).toEqual({
      title: 'Relances automatiques à J+15',
      description: 'relances automatiques à J+15',
      criteria: ['Un mail part quinze jours après l échéance', 'Le client peut se désinscrire'],
    });
  });

  it('keeps « critères » in a sentence unless it is followed by its colon', () => {
    const said = 'Les critères sont tenus par les tests. Critères : tout passe';
    expect(splitDictation(said).criteria).toEqual(['Tout passe']);
    expect(splitDictation(said).description).toBe('Les critères sont tenus par les tests.');
    // Neither a word that holds it.
    expect(splitDictation('Le critérium cycliste').criteria).toEqual([]);
  });

  it('takes the title named at the start, its sentence out of the description', () => {
    const said =
      'Titre : export comptable au format FEC. Les comptables le demandent chaque mois. Critère : le fichier passe Test Compta Demat';
    expect(splitDictation(said)).toEqual({
      title: 'Export comptable au format FEC',
      description: 'Les comptables le demandent chaque mois.',
      criteria: ['Le fichier passe Test Compta Demat'],
    });
  });

  it('hears English too', () => {
    const said = 'Title: partial credit notes. Criterion: the PDF shows what is still due. Acceptance criterion: e2e covers it';
    expect(splitDictation(said)).toEqual({
      title: 'Partial credit notes',
      description: '',
      criteria: ['The PDF shows what is still due', 'E2e covers it'],
    });
  });

  it('gives nothing for nothing said, and no title when only criteria were said', () => {
    expect(splitDictation('')).toEqual({ title: '', description: '', criteria: [] });
    expect(splitDictation('   critère : ça marche')).toEqual({ title: '', description: '', criteria: ['Ça marche'] });
    // An empty criterion (said twice, or at the end) is dropped.
    expect(splitDictation('Un ticket. Critère : critère : un seul critère :').criteria).toEqual(['Un seul']);
  });

  it('cuts a long title at a word', () => {
    const long =
      'Quand une facture payée reçoit un avoir partiel le reste dû doit apparaître sur le PDF avec la date de l’avoir et son numéro';
    const title = splitDictation(long).title;
    expect(title.length).toBeLessThanOrEqual(TITLE_MAX);
    expect(title).toBe('Quand une facture payée reçoit un avoir partiel le reste dû doit apparaître sur');
    expect(shortTitle('x'.repeat(100))).toHaveLength(TITLE_MAX);
  });

  it('shows the phrases settled, then the one under way', () => {
    expect(joinHeard('Quand une facture payée.', ' reçoit  un avoir ')).toBe('Quand une facture payée. reçoit un avoir');
    expect(joinHeard('', '')).toBe('');
  });
});
