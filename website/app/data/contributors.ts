// The people who helped Escouade, besides its maintainer: the authors of pull requests (merged, or taken up in a
// ticket) and of useful issues (bugs, suggestions, audits). The one list: the site's page and the row of the home
// page read it, and scripts/contributors.mjs checks it against GitHub, downloads the photos and writes the README's
// section from it. Bots, AI co-authors and the maintainer are left out (EXCLUDED).
//
// Read by Node itself too (scripts/contributors.mjs, with its types stripped): it imports nothing but types.
import type { Lang } from './language';

export const REPO_SLUG = 'guillaume-gagnaire/escouade';

/** The maintainer: every contribution is theirs, none is credited. */
export const MAINTAINER = 'guillaume-gagnaire';

/**
 * Accounts that are never credited, whatever they did: the maintainer, the AI co-authors of commits and the bots
 * (any account GitHub types `Bot` is left out too).
 */
export const EXCLUDED: readonly string[] = [MAINTAINER, 'claude', 'Copilot', 'copilot-swe-agent', 'dependabot[bot]', 'github-actions[bot]'];

/** Numbers deliberately left uncredited, so that the script stops reporting them: #50 is #51 before it was redone. */
export const SET_ASIDE: readonly number[] = [50];

export interface Contributor {
  /** Their GitHub login, as GitHub writes it. */
  login: string;
  /** The name their GitHub profile shows, or their login when it shows none. */
  name: string;
  /** Their pull requests, by number. */
  pulls: readonly number[];
  /** Their issues, by number. */
  issues: readonly number[];
  /** What they brought, in one sentence, in each language. */
  text: Record<Lang, string>;
}

/** Most contributions first. */
export const CONTRIBUTORS: readonly Contributor[] = [
  {
    login: 'Metalzoid',
    name: 'Florian Gagnaire',
    pulls: [6, 7, 17, 18, 19, 20, 21, 23, 24, 25, 27, 44],
    issues: [],
    text: {
      fr: 'Les dossiers d’agents, la visionneuse d’images, les messages modifiables pendant un tour, le choix du compte selon ses quotas et la branche de départ des agents.',
      en: 'Agents’ folders, the image viewer, messages that can be edited during a turn, the account chosen by its quotas and the agents’ starting branch.',
    },
  },
  {
    login: 'OshOEz',
    name: 'OshOEz',
    pulls: [45, 46, 47, 48, 51],
    issues: [],
    text: {
      fr: 'La toile des agents, la fenêtre des nouveautés, les liens escouade://agent et le plan d’un agent dans le serveur MCP ; depuis son fork, un client navigateur et un audit du mode serveur.',
      en: 'The agents’ canvas, the what’s new window, escouade://agent links and an agent’s plan in the MCP server; from a fork, a browser client and an audit of the server mode.',
    },
  },
  {
    login: 'epommereuil',
    name: 'Eric Pommereuil',
    pulls: [12, 14, 16],
    issues: [],
    text: {
      fr: 'La projection de chaque quota à sa remise à zéro, son réglage, et le modèle sur lequel tourne vraiment un sous-agent.',
      en: 'The projection of each quota at its reset, its setting, and the model a subagent really runs on.',
    },
  },
  {
    login: 'mpweb01',
    name: 'mpweb01',
    pulls: [],
    issues: [37, 38, 39, 40, 41, 42, 43],
    text: {
      fr: 'Sept rapports précis en écrivant un plugin : réglages et secrets par projet, jokers des commandes, secrets sans trousseau, plugins en développement.',
      en: 'Seven precise reports while writing a plugin: per-project settings and secrets, command wildcards, secrets without a keychain, plugins in development.',
    },
  },
  {
    login: 'darkomenx',
    name: 'darkomen',
    pulls: [],
    issues: [2, 3, 13],
    text: {
      fr: 'Les premiers essais sous Windows et WSL : Claude Code introuvable, son chemin dans WSL, sa version et ses commandes.',
      en: 'The first trials on Windows and WSL: Claude Code not found, its path in WSL, its version and its commands.',
    },
  },
  {
    login: 'cderv',
    name: 'Christophe Dervieux',
    pulls: [],
    issues: [4, 5],
    text: {
      fr: 'Le dossier des worktrees choisi par projet, et l’import des tickets GitHub sans rien écrire en retour.',
      en: 'The worktrees’ folder chosen per project, and importing GitHub tickets without writing anything back.',
    },
  },
  {
    login: 'btouchard',
    name: 'Benjamin Touchard',
    pulls: [],
    issues: [9, 11],
    text: {
      fr: 'Les liens d’une conversation qui s’ouvraient dans la fenêtre d’Escouade, et les modèles absents du choix du modèle.',
      en: 'Links in a conversation that opened inside Escouade’s window, and the models missing from the model picker.',
    },
  },
  {
    login: 'Chapercher',
    name: 'Quentin',
    pulls: [],
    issues: [8, 26],
    text: {
      fr: 'L’idée de la dictée, et une mesure précise de la mémoire prise par le remote control au démarrage.',
      en: 'The idea of dictation, and a precise measure of the memory the remote control took at startup.',
    },
  },
  {
    login: 'ibasaw',
    name: 'Sébastien Vérité',
    pulls: [],
    issues: [10],
    text: {
      fr: 'La taille du texte de l’interface, réglable sans toucher à celle du système.',
      en: 'The interface’s text size, set without changing the system’s.',
    },
  },
  {
    login: 'tbo-cosp',
    name: 'Thomas BOUAL',
    pulls: [],
    issues: [15],
    text: {
      fr: 'Le choix entre le rail vertical et les onglets pour les projets.',
      en: 'The choice between the vertical rail and tabs for the projects.',
    },
  },
  {
    login: 'yusufm99',
    name: 'Yusuf Mohammed',
    pulls: [],
    issues: [49],
    text: {
      fr: 'Le harness d’un ticket choisi par le serveur MCP, pour qu’un agent chef répartisse le travail entre plusieurs harness.',
      en: 'A ticket’s harness chosen through the MCP server, so that a lead agent can share the work between several harnesses.',
    },
  },
];

/** The size of a photo, in pixels: downloaded at twice the largest size the site shows it at. */
export const AVATAR_SIZE = 128;

/** A contributor's photo, a file of the site's public/ (downloaded by scripts/contributors.mjs). */
export const avatarOf = (login: string) => `contributors/${login.toLowerCase()}.webp`;

/** Their GitHub profile. */
export const profileOf = (login: string) => `https://github.com/${login}`;

/** A pull request or an issue of the repository (GitHub sends one to the other when needed). */
export const pullOf = (n: number) => `https://github.com/${REPO_SLUG}/pull/${n}`;
export const issueOf = (n: number) => `https://github.com/${REPO_SLUG}/issues/${n}`;

/** Where the page of the contributors lives in `lang` (a route, without the base URL). */
export const contributorsPath = (lang: Lang) => (lang === 'en' ? '/en/contributors/' : '/contributors/');
