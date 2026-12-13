import type { Tree } from '../types';

// The browser's client (BC-2, ESC-711, docs/REMOTE.md « Le client navigateur, BC-2 »): the page escouade-server serves,
// its pairing by a key of this browser, what it cannot do yet, « Oublier ce serveur ».
export default {
  pair: {
    title: 'Appairer ce navigateur',
    lead: 'Crée un code dans un espace déjà appairé à ce serveur : Réglages › Appareils › « Créer un code ». Il vaut 10 minutes. Tape-le ici avec un nom pour ce navigateur.',
    keyNote: 'Ce navigateur garde une clé qui ne quitte jamais cette page, ni ne se lit : aucun jeton n’est enregistré.',
    portNote:
      'Garde ce port local à Escouade seul, un port peu commun : un autre programme servi sur ce port, avant ou après, agit comme ce navigateur tant qu’une de ses pages reste ouverte ou en cache. Après l’avoir prêté, fais « Oublier ce serveur » (Réglages › Serveurs), puis appaire de nouveau.',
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
      none: 'Aucun code n’attend sur le serveur. Crée un code dans un espace déjà appairé à ce serveur : Réglages › Appareils › « Créer un code ».',
      expired: 'Ce code a expiré. Crée un code dans un espace déjà appairé à ce serveur : Réglages › Appareils › « Créer un code ».',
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
    notRevoked:
      'La clé est effacée, mais le serveur n’a pas pu révoquer cet appareil. Retire-le dans un espace déjà appairé à ce serveur : Réglages › Appareils › « Retirer ».',
  },
  refused: {
    dialog:
      'Un chemin de ce poste ne veut rien dire pour le serveur : dans le navigateur, les dossiers sont ceux du serveur (tape le chemin), un fichier se joint ou s’envoie.',
    opener: 'Ce lien ne s’ouvre pas dans le navigateur : seuls les liens http et https s’ouvrent, dans un nouvel onglet ({url}).',
    openerTab: 'Ce lien ne s’ouvre pas d’ici : le navigateur n’ouvre que http, https, mailto et tel ({url}).',
    window: 'La fenêtre d’Escouade n’existe pas dans le navigateur : il garde la sienne.',
    events: 'Les événements des fenêtres de bureau n’existent pas dans le navigateur.',
    desk: '« {command} » se fait sur un poste de bureau, pas dans le navigateur.',
  },
  // BC-3 (ESC-714): what changes machines, done by the browser or said.
  files: {
    view: 'Voir',
    download: 'Télécharger',
    downloadName: 'Télécharger {name}',
    runnable: 'programme, script ou page : se télécharge seulement, jamais ouvert d’ici ; vérifie-le avant de le lancer',
    saved: '« {name} » téléchargé par le navigateur.',
    runnableSaved:
      '« {name} » est un programme, un script ou une page : téléchargé par le navigateur, jamais ouvert d’ici. Vérifie-le avant de le lancer.',
  },
  logo: {
    tooBig: '« {name} » pèse plus d’1 Mo : un logo pèse 1 Mo au plus.',
  },
  notify: {
    label: 'Notifications du navigateur',
    default: 'Le navigateur demande la permission au premier clic dans la page, si elles sont allumées.',
    granted: 'Permises : une par alerte, rien quand l’onglet est regardé ; un clic ramène l’onglet.',
    denied: 'Refusées par le navigateur : permets-les dans les réglages du site pour les recevoir.',
    unsupported: 'Ce navigateur n’a pas de notifications : le compte de ce qui attend reste dans le titre de l’onglet.',
  },
  login: {
    tunnel:
      'Le retour de la connexion attend sur localhost:{port} de {name}, que le navigateur ne relaie pas : ouvre ce tunnel depuis cette machine avant de te connecter, ou colle le code de la page dans le terminal ci-dessous.',
  },
  tunnel: {
    lead: 'Le port {port} est celui du serveur : le navigateur ne le relaie pas. Ouvre un tunnel vers le port {port} du serveur depuis cette machine, puis ouvre la page.',
    copy: 'Copier la ligne',
    copied: 'Ligne copiée',
    open: 'Ouvrir localhost:{port}',
  },
  missing: {
    title: 'Ce qui ne se fait pas dans le navigateur',
    voice: 'La voix : le micro, la transcription et les voix lues sont ceux d’Escouade sur un poste de bureau.',
    voiceShort: 'La voix ne se fait pas dans le navigateur : elle est d’Escouade sur un poste de bureau.',
    ports:
      'Les ports du serveur (le serveur de test d’un agent) ne sont pas relayés : ouvre un tunnel vers le port {port} du serveur depuis cette machine.',
    signIn:
      'La connexion d’un compte qui revient par localhost (Codex, Gemini) demande le même tunnel, sur son port ; sinon, le code de la page se colle dans le terminal.',
    update: 'La mise à jour : la page est celle du serveur, elle se met à jour avec lui (escouade-server update), puis se recharge.',
    reveal: '« Afficher dans l’Explorateur » : les dossiers sont ceux du serveur, ils s’ouvrent dans le panneau Fichiers.',
  },
} as const satisfies Tree;
