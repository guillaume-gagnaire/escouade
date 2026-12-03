import type { Tree } from '../types';

// The browser's client (BC-2, ESC-711, docs/REMOTE.md « Le client navigateur, BC-2 »): the page escouade-server serves,
// its pairing by a key of this browser, what it cannot do yet, « Oublier ce serveur ».
export default {
  pair: {
    title: 'Appairer ce navigateur',
    lead: 'Sur le serveur, lance escouade-server pair : il affiche un code valable 10 minutes. Tape-le ici avec un nom pour ce navigateur.',
    keyNote: 'Ce navigateur garde une clé qui ne quitte jamais cette page, ni ne se lit : aucun jeton n’est enregistré.',
    portNote:
      'Garde cette adresse à Escouade seul : une autre page servie plus tard sur le même port pourrait se servir de la clé tant qu’elle est ouverte.',
    code: 'Code d’appairage',
    codePlaceholder: 'ABCD-EFGH',
    name: 'Nom de cet appareil',
    namePlaceholder: 'Le portable du bureau',
    submit: 'Appairer',
    busy: 'Appairage…',
    revoked: 'Ce navigateur n’est plus appairé : « {device} » a été révoqué le {date}.',
    revokedBy: 'Ce navigateur n’est plus appairé : « {device} » a été révoqué le {date}, depuis « {by} ».',
    forgotten: 'Ce serveur est oublié : la clé de ce navigateur est effacée.',
    noCrypto:
      'Ce navigateur ne sait pas garder une clé (WebCrypto ou IndexedDB absents) : ouvre la page dans un navigateur récent, en http://127.0.0.1 ou en https.',
    unreachable: 'Le serveur ne répond pas : vérifie le tunnel, puis réessaie.',
    reason: {
      none: 'Aucun code n’attend sur le serveur : lance escouade-server pair.',
      expired: 'Ce code a expiré : demande-en un nouveau (escouade-server pair).',
      wrong: 'Ce code n’est pas le bon : vérifie-le et réessaie.',
      wait: 'Trop d’essais faux depuis cette adresse : attends une minute.',
      key: 'La clé de ce navigateur n’a pas été acceptée : recharge la page et réessaie.',
      other: 'Appairage refusé : {error}',
    },
  },
  version:
    'Le serveur est passé en {server} : la page a été rechargée une fois et reste en {client}. Recharge-la quand le serveur aura fini sa mise à jour.',
  forget: {
    title: 'Ce navigateur',
    lead: 'Appairé à ce serveur par une clé que la page ne peut ni lire ni emporter.',
    button: 'Oublier ce serveur',
    confirm: 'Oublier ce serveur ? Sa clé est effacée de ce navigateur et l’appareil est révoqué sur le serveur.',
    notRevoked: 'La clé est effacée, mais le serveur n’a pas pu révoquer cet appareil : révoque-le avec escouade-server devices revoke.',
  },
  refused: {
    dialog: 'Choisir un fichier ou un dossier de ce poste ne se fait pas encore dans le navigateur.',
    opener: 'Ce lien ne s’ouvre pas dans le navigateur : seuls les liens http et https s’ouvrent, dans un nouvel onglet ({url}).',
    window: 'La fenêtre d’Escouade n’existe pas dans le navigateur : il garde la sienne.',
    events: 'Les événements des fenêtres de bureau n’existent pas dans le navigateur.',
    desk: '« {command} » se fait sur un poste de bureau, pas dans le navigateur.',
  },
} as const satisfies Tree;
