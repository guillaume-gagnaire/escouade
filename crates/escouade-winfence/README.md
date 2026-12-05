# escouade-winfence : la barrière d'un projet privé sous Windows natif (WB-2)

Ticket ESC-708 (WB-2) de [`docs/WINDOWS-ISOLATION.md`](../../docs/WINDOWS-ISOLATION.md) § 5.1 et § 7, après le go de WB-1 (ESC-705, le 2026-11-29). La crate du programme **`escouade-fence-run.exe`**, que l'app livre et signe à côté d'elle (`src-tauri/src/bin/escouade-fence-run.rs`, signé par la chaîne Azure comme `escouade-hook.exe`). Ailleurs que sous Windows, elle ne tient que la configuration et les refus, et le programme refuse.

**Branché à l'app par WB-4** (ESC-712, `src-tauri/src/fencerun.rs`, [`docs/WINDOWS-ISOLATION.md`](../../docs/WINDOWS-ISOLATION.md) § 5.7) : chaque lancement d'un agent clôturé passe par lui. Les ACE de refus et les étiquettes « bas » des dossiers sont à WB-3. Le lanceur ne transmet pas `PWD` (OpenCode le suit).

## Ce qu'il fait

```text
escouade-fence-run --config <fichier> -- <programme> [arguments…]
```

1. **Son propre jeton** : refusé s'il est déjà restreint ou sous l'intégrité moyenne. Un agent sous la barrière qui lance le lanceur pour changer d'ensemble est refusé.
2. **La configuration**, lue d'un fichier du dossier de données d'Escouade, dont seul le chemin passe en argument. Les SID n'y sont pas crus : la liste restrictive doit être exactement l'utilisateur et sa session (ceux du jeton du lanceur), Tout le monde, Utilisateurs authentifiés, Utilisateurs, Interactif, RESTRICTED et le SID de l'ensemble `S-1-9-…`. Un SID de plus élargirait la seconde passe (SYSTEM y ouvrirait les processus d'un autre ensemble) ; un SID de moins casse le jeton.

   ```json
   { "version": 1, "setSid": "S-1-9-…", "restrictingSids": ["S-1-5-21-…", "S-1-5-5-…", "S-1-1-0", "S-1-5-11", "S-1-5-32-545", "S-1-5-4", "S-1-5-12", "S-1-9-…"] }
   ```

   Escouade l'écrit par `FenceConfig::new(utilisateur, session, ensemble)`. La session change à chaque ouverture de session Windows : le fichier s'écrit à chaque lancement.
3. **Le jeton dérivé** de celui du lanceur (`CreateRestrictedToken`) :
   - restreint par cette liste ;
   - avec un DACL par défaut à lui : `D:(A;;GA;;;SY)(A;;GA;;;S-1-2-0)(A;;GA;;;<ensemble>)(A;;RC;;;S-1-3-4)`, c'est-à-dire SYSTEM, `LOCAL`, le SID de l'ensemble et `OWNER RIGHTS` réduit à la lecture du descripteur, jamais l'utilisateur (avec son SID, un agent d'un autre ensemble ouvrait ses processus, WB-1) ;
   - en faible intégrité (`S-1-16-4096`).

   Il est **relu** ensuite : restreint, faible, ses SID restrictifs et son DACL par défaut ceux demandés.
4. **Le fichier de configuration hors d'atteinte** : le lanceur emprunte un instant le jeton de la barrière (`ImpersonateLoggedOnUser`) et essaie, par de vraies ouvertures, d'écrire, de supprimer, de renommer le fichier ou d'en changer les droits, puis d'agir sur son dossier et chaque dossier au-dessus. Si l'une passe, c'est un refus : un agent pourrait choisir l'ensemble de son prochain lancement. La configuration ne va donc jamais dans un dossier étiqueté « bas ».
5. **Le lancement** par `CreateProcessAsUser` :
   - ses trois poignées standard héritées, et elles seules (`PROC_THREAD_ATTRIBUTE_HANDLE_LIST`) ;
   - sa console héritée, la pseudo-console d'une vue terminal comprise ;
   - l'environnement et le dossier du lanceur.

   L'enfant naît suspendu et entre dans un Job tué à la fermeture : tout l'arbre meurt avec le lanceur, ou quand l'enfant a fini. Le Job d'Escouade tient le lanceur (Jobs imbriqués). Le code de sortie est relayé. Un `.cmd` ou un `.bat` passe par `cmd /d /v:off /s /c`, chaque argument entre guillemets ; un argument avec `"`, `%` ou un saut de ligne est refusé.

## Les refus

Jamais de lancement sans la barrière : chaque étape qui échoue s'arrête avant `CreateProcessAsUser`, avec un code de sortie à elle et une ligne sur la sortie d'erreur.

```text
escouade-fence-run : la barrière n'a pas pu être posée (<étape>) : <raison>
```

| Étape (`refusal::Step`)          | Code         | Quand                                                                  |
| -------------------------------- | ------------ | ---------------------------------------------------------------------- |
| `Usage` (arguments)              | `0xE5CF0001` | arguments faux, configuration en chemin relatif                         |
| `NotWindows` (système)           | `0xE5CF0002` | ailleurs que sous Windows                                               |
| `AlreadyFenced`                  | `0xE5CF0003` | le lanceur tourne déjà sous un jeton restreint ou bas                   |
| `Config` (configuration)         | `0xE5CF0004` | fichier absent, illisible, d'une autre version, SID faux ou en trop     |
| `ConfigWritable`                 | `0xE5CF0005` | le fichier ou un dossier au-dessus se modifie sous la barrière          |
| `Restrict` (jeton restreint)     | `0xE5CF0006` | `CreateRestrictedToken`                                                 |
| `DefaultDacl`                    | `0xE5CF0007` | le DACL par défaut                                                       |
| `Integrity` (faible intégrité)   | `0xE5CF0008` | le niveau « bas »                                                        |
| `Verify` (vérification)          | `0xE5CF0009` | le jeton relu n'est pas celui demandé                                    |
| `Program` (programme)            | `0xE5CF000A` | introuvable, ou un argument qu'un `.cmd` ne reçoit pas sans risque       |
| `Job`                            | `0xE5CF000B` | le Job de l'arbre                                                        |
| `Launch` (lancement)             | `0xE5CF000C` | `CreateProcessAsUser` (un fichier qui n'est pas un programme)            |

`Step::of_code` relit un code. Une commande peut sortir avec l'un d'eux : c'est la ligne, qui commence par `refusal::PREFIX`, qui dit un refus à coup sûr.

## Le TLS de Windows (SChannel) sous le jeton

Il ne marche pas, et **ce n'est pas réparable dans le jeton**. LSA refuse les identifiants de SChannel à tout client dont le jeton est restreint (`SEC_E_NO_CREDENTIALS`, 0x8009030E), quels que soient les SID de la liste.

Cherché le 2026-12-03 avec le lanceur d'essai et le `curl.exe` de `System32` :

| Jeton                                                                    | `curl.exe https://…` |
| ------------------------------------------------------------------------ | -------------------- |
| la barrière (restreint et bas), ou restreint seul (B0)                    | échec                |
| la barrière avec le DACL par défaut de l'utilisateur                     | échec                |
| la liste restrictive avec **tous** les groupes de l'utilisateur          | échec                |
| la liste avec, en plus, SYSTEM, Administrateurs, OWNER RIGHTS, SERVICE…  | échec                |
| un jeton « write-restricted », où la liste ne vaut que pour l'écriture   | échec                |
| **bas seul, sans liste restrictive**                                      | **200**              |

Ôter la liste, ce serait ôter la barrière : les ACE de refus du SID de l'ensemble ne vaudraient plus. WB-4 donne donc aux harness un TLS hors de SChannel : OpenSSL et des racines dans un fichier (`http.sslBackend=openssl`, `SSL_CERT_FILE`, `CODEX_CA_CERTIFICATE`, `NODE_EXTRA_CA_CERTS`). Copilot CLI, sans réseau sous le jeton, reste hors des projets privés sous Windows.

## Les tests

```sh
cd src-tauri
cargo test -p escouade-winfence
cargo clippy -p escouade-winfence --all-targets -- -D warnings          # et --target x86_64-unknown-linux-gnu, x86_64-apple-darwin
```

Sous Windows, sans droit d'administrateur, dans des dossiers temporaires qu'ils retirent (`tests/common`). Ils lancent le binaire `winfence-launcher` (le même `main` que `escouade-fence-run.exe`) et des sondes `winfence-probe`. Ces deux programmes servent aux tests seuls et ne sont jamais livrés.

- le jeton : restreint, `0x1000`, ses 8 SID restrictifs, son DACL par défaut, sans l'utilisateur ;
- le code de sortie relayé (0, 7, 300, -2) ; les poignées, l'environnement et le dossier hérités ; la pseudo-console (ConPTY, largeur, entrée tapée) ;
- le dossier privé refusé :
  - à `cmd` (`type`, `dir`) et à PowerShell (`Get-Content`, `[IO.File]`) ;
  - à un petit-enfant (cmd → cmd, cmd → PowerShell, cmd → sonde) ;
- une écriture refusée dans le privé et dans un dossier ordinaire, permise dans le dossier « bas » de l'agent ;
- l'ouverture d'un processus de l'utilisateur refusée (erreur 5), celle d'un agent d'un autre ensemble aussi, celle du même ensemble permise ;
- l'arbre tué avec le lanceur ; la boucle locale permise dans les deux sens ;
- chaque refus : son code, sa ligne, et la commande jamais lancée. Les étapes de la dérivation ont des tests unitaires (`token.rs`).
