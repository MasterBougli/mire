# Mire

Réticule en overlay pour Windows, en Rust. Mire dessine une fenêtre transparente,
toujours au premier plan et traversée par les clics. Il ne s'injecte dans aucun
processus, n'utilise aucun hook et ne lit pas la mémoire des jeux. Les clics de souris
arrivent par Raw Input, l'API standard de Windows.

Les règles de chaque jeu restent les tiennes : vérifie que les overlays de réticule y
sont autorisés avant de jouer en compétitif.

## Télécharger

La dernière version est dans les
[Releases](https://github.com/MasterBougli/mire/releases/latest) : télécharge
`mire.exe` et lance-le, il n'y a rien à installer. Mire se range près de l'horloge et
`Ctrl + Alt + O` ouvre les réglages.

L'exécutable n'est pas signé : Windows SmartScreen peut afficher « Windows a protégé
votre ordinateur ». Clique sur « Informations complémentaires » puis « Exécuter quand
même ».

## Compiler et lancer

```powershell
cargo build --release
.\target\release\mire.exe
```

Un seul exécutable, trois modes :

| Commande | Rôle |
|---|---|
| `mire.exe` | Overlay, icône près de l'horloge et raccourcis clavier |
| `mire.exe --settings` | Fenêtre de réglages (ouverte par l'overlay) |
| `mire.exe --mcp` | Serveur MCP sur l'entrée / la sortie standard |

Tests : `cargo test`.

## Configuration

- Si `mire_config.json` se trouve à côté de `mire.exe`, Mire l'utilise : c'est le
  **mode portable**.
- Sinon, la configuration est dans `%APPDATA%\Mire\mire_config.json`. Cet emplacement
  reste modifiable même si Mire est installé dans « Program Files ».

On passe d'un mode à l'autre dans **Options › Fichier de configuration**.

## Serveur MCP

Pour l'ajouter à Claude Code :

```powershell
claude mcp add mire -- "C:\chemin\vers\mire.exe" --mcp
```

Quand l'overlay tourne, c'est lui qui
écrit le fichier de configuration : le serveur lui envoie les changements par message.
Un programme lancé depuis une application empaquetée (comme l'app Claude) ne voit
qu'une copie privée de `%APPDATA%`.

Outils : `get_state`, `get_profile`, `list_presets`, `render`, `apply_preset`,
`update_layer`, `add_layer`, `remove_layer`, `set_active_profile`, `import_code`,
`update_options`, `set_visible`, `ui_screenshot`.

## Codes de réticule

La Bibliothèque importe deux sortes de codes :

- les codes Mire (`MIRE1:…`), qui contiennent le profil complet ;
- les codes de réticule Valorant (`0;P;…`). Seul le réticule principal est importé,
  au repos.

Riot ne documente pas le format Valorant : la table des clés vient des outils de la
communauté.

## Signer l'exécutable

Une signature de code identifie l'éditeur de `mire.exe`. C'est le moyen le plus efficace
de limiter les faux positifs des antivirus et l'avertissement SmartScreen.

1. Obtiens un certificat de signature de code auprès d'une autorité reconnue. Ce peut
   être un certificat OV ou EV, ou un service de signature dans le cloud. Les projets
   open source peuvent aussi passer par SignPath Foundation.
2. Signe après chaque compilation :

   ```powershell
   .\scripts\sign.ps1 -Thumbprint <empreinte du certificat>
   .\scripts\sign.ps1 -PfxPath C:\chemin\certificat.pfx
   ```

   Le script signe en SHA-256 avec horodatage, puis affiche la signature. Les
   certificats sur clé matérielle ou dans le cloud demandent en général `signtool.exe`
   et l'outil du fournisseur.
3. En cas de faux positif malgré tout, soumets le fichier à l'éditeur de l'antivirus.
   Pour Microsoft Defender, c'est le portail de soumission de fichiers de Microsoft.

L'exécutable embarque déjà ses informations de version (nom, description, version), ce
qui aide aussi à le faire reconnaître.

## Publier une version

1. Change `version` dans `Cargo.toml` (par exemple `1.2.0`) et commite.
2. Crée et pousse le tag correspondant :

   ```powershell
   git tag v1.2.0
   git push origin v1.2.0
   ```

Le workflow `.github/workflows/release.yml` compile Mire sous Windows, lance les tests et
publie la release avec `mire.exe`, une archive zip et les sommes SHA-256.
