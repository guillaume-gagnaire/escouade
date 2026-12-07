# Installer

Trois étapes : Grok Build sur ta machine, le plugin dans Escouade, puis un compte.

## 1. Installer Grok Build

Installe-le avec son script :

- Windows (PowerShell) : `irm https://x.ai/cli/install.ps1 | iex`
- macOS et Linux : `curl -fsSL https://x.ai/cli/install.sh | bash`

Escouade le trouve dans le `PATH` sous le nom `grok`. Réglages › Comptes et harness montre l’exécutable trouvé et sa version. `grok update` le met à jour : Escouade le lance toujours avec `--no-auto-update` et `GROK_DISABLE_AUTOUPDATER=1`, pour qu’il ne change pas de version au milieu d’un tour.

## 2. Installer le plugin

1. Ouvre la vue Plugins : l’icône en forme de pièce de puzzle de la barre des projets, ou Réglages › Plugins.
2. S’il n’est pas déjà dans **Installés**, ouvre **Store** et cherche « Grok Build ».
3. Sur sa page, clique sur **Installer**. La fenêtre d’installation dit ce qu’il pourra faire : « Tourne dans Escouade, isolé » et « Lance pour ses agents ce programme de ton ordinateur, avec tes droits », avec `grok agent stdio --no-auto-update`. Confirme.

Une fois installé, un compte, un agent ou un projet qui choisit Grok Build le garde à chaque démarrage. Comme tout plugin, il se coupe par son interrupteur dans la vue Plugins et se désinstalle depuis sa page. Coupé ou désinstallé, aucun agent de Grok ne démarre ; leurs conversations restent.

## 3. Brancher un compte

Aucun compte n’existe au départ : un agent ne démarre que sur un compte que tu as ajouté.

1. Ouvre Réglages › Comptes et harness, puis clique sur **Ajouter un compte…** et choisis le harness « Grok Build ».
2. Choisis :
   - **Le compte de la machine** : `~/.grok` (ou le `GROK_HOME` de ton environnement), tel que `grok` l’a déjà.
   - **Un nouveau compte**, avec son propre dossier (`GROK_HOME`), où `grok` garde sa connexion, ses sessions et sa configuration. Sa **Connexion** est au choix :
     - **Compte xAI** : « Créer et se connecter » ouvre un terminal dans la fenêtre, où `grok login` tourne dans le dossier du compte et ouvre ton navigateur. Sur un serveur Escouade, c’est `grok login --device-auth` : un code à taper sur un autre appareil. Escouade ne voit jamais tes identifiants.
     - **Clé d’API** : une clé xAI (`xai-…`, sur console.x.ai, API Keys), collée dans le formulaire.
3. Dans la fiche du compte, règle le modèle, l’effort et le mode des nouveaux agents. **Se reconnecter…** relance `grok login` dans son dossier ; **Changer la clé…** redonne la clé d’un compte par clé.

Au lancement, Escouade dit à `grok` comment se connecter (`authenticate`) : par la clé pour un compte par clé, par la connexion gardée dans son dossier sinon. Si aucune ne va, l’agent dit « Connecte ce compte ».

## Ce qu’Escouade garde d’un compte

- **La liste des comptes** (nom, ordre, réglages) est dans les réglages d’Escouade, `~/.escouade/settings.json`.
- **La clé d’API** d’un compte est gardée dans le trousseau du système, et donnée à ses agents par `XAI_API_KEY` : jamais dans un fichier ni sur une ligne de commande. Le plugin ne la voit jamais ; il sait seulement que le compte passe par une clé.
- **La connexion d’un dossier** reste celle de `grok` (`auth.json` de son `GROK_HOME`). Escouade ne la lit pas.

La fiche du compte a une jauge du mois : la part de la limite de son forfait déjà utilisée et sa remise à zéro, lues par `grok usage --json` dans le dossier du compte (le service d’arrière-plan de Grok la donne ; au premier lancement, elle peut tarder). Un compte qui n’est connecté nulle part n’est pas lu.
