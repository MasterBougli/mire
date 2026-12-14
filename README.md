<div align="center">

<img src="docs/logo.png" width="96" alt="Logo de Mire">

# Mire

**Un réticule personnalisable par-dessus tous tes jeux, sur Windows.**

[![Dernière version](https://img.shields.io/github/v/release/MasterBougli/mire?label=version&color=34d399)](https://github.com/MasterBougli/mire/releases/latest)
[![Vérification](https://github.com/MasterBougli/mire/actions/workflows/ci.yml/badge.svg)](https://github.com/MasterBougli/mire/actions/workflows/ci.yml)
![Windows 10 et 11](https://img.shields.io/badge/Windows-10%20%7C%2011-0078d4)
![Écrit en Rust](https://img.shields.io/badge/Rust-2024-b7410e)

[**Télécharger Mire**](https://github.com/MasterBougli/mire/releases/latest) · un seul fichier, rien à installer

**Français** · [English](README.en.md)

<img src="docs/reculs.gif" width="560" alt="Réticules animés qui réagissent au clic gauche">

</div>

## Ce que fait Mire

- **Des réticules en calques** : croix, point, cercle, carré, triangle, losange, chevron,
  arcs de cercle ou image, empilés comme dans un logiciel de dessin, avec contour,
  couleur, opacité et rotation. Glisse les calques dans la liste pour choisir lequel passe
  par-dessus les autres, et sélectionne-en plusieurs (Ctrl + clic ou Maj + clic) pour les
  régler d'un coup.
- **Un halo lumineux** : une lueur douce autour d'un calque, pour un effet néon qui reste
  visible sur les décors chargés.
- **Une couleur par branche** : chaque branche de la croix peut avoir sa couleur. Le
  bouton « Séparer les branches en calques » va plus loin : chaque branche devient un
  calque, avec son contour, son animation et sa place dans l'ordre.
- **Des animations** : une branche qui monte quand tu tires, un cercle qui s'ouvre, une
  couleur qui passe au rouge pendant le tir. Chaque branche de la croix peut bouger
  seule, et un même calque peut cumuler jusqu'à quatre animations.
- **Des animations au clavier** : le réticule s'ouvre quand tu sautes (Espace), se
  resserre quand tu t'accroupis (Ctrl)… avec la touche de ton choix.
- **Une bibliothèque** de 57 réticules prêts à l'emploi, dont 22 réticules de
  recul. Ce sont des effets visuels pilotés par ta souris : ils ne suivent pas le recul
  réel du jeu.
- **Un réticule par jeu** : Mire active le bon profil dès que la fenêtre du jeu passe au
  premier plan.
- **Un autre réticule en visant** : tant que le clic droit est maintenu, Mire affiche un
  second profil, par exemple un réticule plus fin pour la lunette.
- **Un réticule par arme** : les touches 1, 2, 3… de ton choix changent de profil.
- **Le nom du profil à l'écran** : quand Mire change de réticule, son nom s'affiche une
  seconde sous le réticule.
- **Les codes Valorant et CS2** : importe un code de réticule Valorant ou Counter-Strike 2,
  ou exporte le tien vers ces jeux.
- **Des profils bien rangés** : classe tes profils dans des dossiers et retrouve-les avec
  la barre de recherche.
- **Des sauvegardes automatiques** : Mire garde les 10 dernières versions de ta
  configuration, à restaurer en un clic.
- **Les mises à jour** : Mire vérifie tout seul si une nouvelle version est sortie, te
  prévient près de l'horloge et s'installe en un clic. Une fenêtre « Quoi de neuf » résume
  ensuite ce qui a changé.
- **En français ou en anglais**, avec des palettes de couleurs pour daltoniens.
- **Léger** : quand rien ne bouge, l'overlay ne redessine rien et n'utilise pas le
  processeur.

## Aperçu

<p align="center">
  <img src="docs/editeur.png" alt="L'éditeur : calques à gauche, aperçu sur un décor au centre, réglages du calque à droite">
</p>

L'éditeur : les calques à gauche, l'aperçu au centre (sur un fond sombre, clair, un
décor ou ta propre capture d'écran du jeu), et les réglages du calque à droite, ici deux
animations sur la même croix. Maintiens le clic sur l'aperçu pour tester les animations.

<table>
  <tr>
    <td width="50%"><img src="docs/bibliotheque.png" alt="La bibliothèque de réticules"></td>
    <td width="50%"><img src="docs/profils.png" alt="La page des profils avec les jeux associés"></td>
  </tr>
  <tr>
    <td align="center"><b>Bibliothèque</b> : survole un réticule animé pour le voir bouger.</td>
    <td align="center"><b>Profils</b> : dossiers, recherche, jeux associés et partage.</td>
  </tr>
  <tr>
    <td colspan="2"><img src="docs/options.png" alt="Les options : langue, visée, réticule par arme"></td>
  </tr>
  <tr>
    <td colspan="2" align="center"><b>Options</b> : langue, réticule en visant et réticule par arme.</td>
  </tr>
</table>

## Installer

1. Télécharge `mire.exe` dans les
   [Releases](https://github.com/MasterBougli/mire/releases/latest).
2. Lance-le. Mire se range près de l'horloge et la fenêtre de réglages s'ouvre. Au
   premier lancement, un assistant te guide en trois étapes : ton réticule, ton jeu et
   tes raccourcis.
3. Choisis un réticule dans la **Bibliothèque**, puis ajuste-le dans l'**Éditeur**.

L'exécutable n'est pas signé : Windows SmartScreen peut afficher « Windows a protégé
votre ordinateur ». Clique sur « Informations complémentaires » puis « Exécuter quand
même ». Chaque release donne aussi les sommes SHA-256 des fichiers, pour vérifier ce que
tu as téléchargé.

### Raccourcis

| Raccourci | Action |
|---|---|
| `Ctrl + Alt + H` | Afficher ou masquer le réticule |
| `Ctrl + Alt + →` / `←` | Profil suivant / précédent |
| `Ctrl + Alt + O` | Ouvrir les réglages |

Tu peux les changer dans **Options › Raccourcis clavier**.

Dans l'éditeur, quand la fenêtre de réglages est active :

| Raccourci | Action |
|---|---|
| `Ctrl + clic`, `Maj + clic` | Sélectionner plusieurs calques |
| `Ctrl + A` | Sélectionner tous les calques |
| `Ctrl + D` | Dupliquer la sélection |
| `Suppr` | Supprimer la sélection |
| `Ctrl + Z` / `Ctrl + Y` | Annuler / rétablir |

## Changer de réticule tout seul

| Situation | Où le régler |
|---|---|
| Un réticule différent pour chaque jeu | **Profils › Jeux associés** : ajoute le titre de la fenêtre du jeu, par exemple `VALORANT`. |
| Un autre réticule en visant | **Options › Visée (clic droit)** : « Afficher un autre profil tant que le clic droit est maintenu ». |
| Un réticule par arme | **Options › Réticule par arme** : associe une touche à un profil. |

Mire lit seulement le titre de la fenêtre au premier plan. Pour les touches d'arme, il
ne regarde que les touches que tu as choisies, et seulement quand le jeu est au premier
plan : il ne sait donc pas quelle arme tu tiens vraiment (molette, arme ramassée,
munitions vides).

À chaque changement, le nom du profil s'affiche une seconde sous le réticule. Tu peux
couper cet affichage dans **Options › Nom du profil à l'écran**.

## Animer le réticule avec une touche

Dans l'**Éditeur**, choisis un effet pour un calque, puis le déclencheur « Touche
maintenue (clavier) » et la touche : Ctrl pour s'accroupir, Espace pour sauter, Maj pour
marcher, ou n'importe quelle autre. L'effet joue tant que la touche est enfoncée. Deux
exemples sont dans la Bibliothèque : « Saut : s'ouvre » et « Accroupi : se resserre ».

Mire ne regarde que les touches utilisées par tes animations et tes touches d'arme.

### Plusieurs animations sur un calque

Le bouton **+ Ajouter une animation** en ajoute une autre au même calque (quatre au
maximum), chacune avec son effet et son déclencheur. Elles jouent ensemble : la croix
peut s'écarter pendant le tir **et** changer de couleur pendant un saut. Les exemples
« Rouge au tir » et « Tir + saut » sont dans la Bibliothèque.

L'effet **Changement de couleur** fait passer le calque de sa couleur à celle de ton
choix, puis revenir. Comme tous les effets de Mire, il réagit à ta souris et à tes
touches : il ne regarde jamais l'image du jeu.

## Codes de réticule

- **Code Mire** (`MIRE1:…`) : contient tout le profil, animations et images comprises.
  Bouton **Copier le code** dans la page Profils.
- **Code Valorant** (`0;P;…`) : colle-le dans la Bibliothèque pour l'importer. Le bouton
  **Copier en code Valorant** fait l'inverse, quand le réticule peut être dessiné par
  Valorant (des croix et un point d'une seule couleur, sans cercle ni image).
- **Code CS2** (`CS…`, ou l'ancien format `CSGO-…`) : colle-le dans la Bibliothèque pour
  l'importer. Le bouton **Copier en code CS2** fait l'inverse, pour une croix (complète
  ou en T) et un point d'une seule couleur (branches comprises). Les tailles sont adaptées à la hauteur de
  ton écran. Dans CS2, colle le code dans les réglages du réticule (bouton de partage
  et d'import).

Les animations ne passent ni dans Valorant ni dans CS2 : le code contient le réticule au
repos. Riot et Valve ne documentent pas ces formats : Mire s'appuie sur le travail de la
communauté (pour CS2, la bibliothèque libre
[csgo-sharecode](https://github.com/akiver/csgo-sharecode)).

## Mises à jour

Mire demande à GitHub s'il existe une version plus récente : peu après son démarrage,
puis toutes les six heures, et à l'ouverture des réglages. C'est son seul accès à
Internet, et il n'envoie rien te concernant.

Quand une version est sortie, Mire te prévient une fois par un message près de l'horloge
(jamais pendant qu'un jeu est au premier plan) et l'indique dans le menu de son icône.
Dans les réglages, un bouton apparaît avec la liste des nouveautés : Mire télécharge la
version, vérifie sa somme SHA-256, remplace `mire.exe` et redémarre. Après la mise à
jour, la fenêtre « Quoi de neuf » résume ce qui a changé.

Tu peux couper cette vérification dans **Options › Mises à jour**.

## Langue et couleurs

- **Options › Langue / Language** : français, anglais, ou automatique (Mire suit la langue de
  Windows).
- **Options › Couleurs** : les pastilles de couleur proposées dans l'éditeur. Trois
  palettes s'ajoutent à l'habituelle : daltonisme rouge-vert, daltonisme bleu-jaune et
  contraste élevé. Tes réticules existants ne changent pas.

## Ce que Mire ne fait pas

Mire dessine une fenêtre transparente, toujours au premier plan et traversée par les
clics. Il ne s'injecte dans aucun processus, n'utilise aucun hook, ne lit pas la mémoire
des jeux et ne modifie aucun fichier de jeu. Les clics de souris et les touches
arrivent par Raw Input, l'API standard de Windows : seules les touches que tu as
choisies sont prises en compte.

> [!WARNING]
> Les règles de chaque jeu restent les tiennes : vérifie que les overlays de réticule y
> sont autorisés avant de jouer en compétitif.

## Configuration

- Si `mire_config.json` se trouve à côté de `mire.exe`, Mire l'utilise : c'est le
  **mode portable**, pratique sur une clé USB.
- Sinon, la configuration est dans `%APPDATA%\Mire\mire_config.json`.

On passe d'un mode à l'autre dans **Options › Fichier de configuration**.

### Sauvegardes

Pendant que tu règles tes réticules, Mire copie régulièrement ta configuration dans le
dossier `mire_backups`, à côté du fichier de configuration, et garde les 10 dernières
copies. **Options › Sauvegardes** les liste avec leur date : un clic restaure celle de
ton choix (et `Ctrl + Z` annule la restauration si tu changes d'avis).

## Piloter Mire depuis Claude (serveur MCP)

`mire.exe --mcp` lance un serveur MCP : une IA comme Claude peut alors créer et régler tes
réticules pour toi. Pour l'ajouter à Claude Code :

```powershell
claude mcp add mire -- "C:\chemin\vers\mire.exe" --mcp
```

Quand l'overlay tourne, c'est lui qui écrit le fichier de configuration : le serveur lui
envoie les changements par message, et ils s'affichent tout de suite.

Outils : `get_state`, `get_profile`, `list_presets`, `render`, `apply_preset`,
`update_layer`, `add_layer`, `remove_layer`, `move_layer`, `split_layer`,
`set_active_profile`, `update_profile`,
`import_code`, `update_options`, `set_visible`, `ui_screenshot`.

Le serveur décrit lui-même les réglages d'un calque (formes, halo, animations) : l'IA
les découvre en lisant la liste des outils.

## Pour les développeurs

### Compiler

```powershell
cargo build --release
.\target\release\mire.exe
```

Un seul exécutable, plusieurs modes :

| Commande | Rôle |
|---|---|
| `mire.exe` | Overlay, icône près de l'horloge et raccourcis clavier |
| `mire.exe --settings` | Fenêtre de réglages (ouverte par l'overlay) |
| `mire.exe --mcp` | Serveur MCP sur l'entrée / la sortie standard |
| `mire.exe --after-update` | Relance après une mise à jour |

Tests : `cargo test`. Chaque envoi sur GitHub les lance aussi
(`.github/workflows/ci.yml`).

### Publier une version

1. Change `version` dans `Cargo.toml` (par exemple `1.5.0`).
2. Ajoute une rubrique `## 1.5.0` en haut de `CHANGELOG.md` et de `CHANGELOG.en.md`, avec
   autant de lignes dans les deux langues, puis commite.
3. Crée et pousse le tag correspondant :

   ```powershell
   git tag v1.5.0
   git push origin v1.5.0
   ```

Le workflow `.github/workflows/release.yml` compile Mire, lance les tests et publie la
release avec `mire.exe`, une archive zip et les sommes SHA-256. La mise à jour
automatique s'appuie sur ces fichiers. Les notes de la release reprennent la rubrique du
`CHANGELOG` dans les deux langues : c'est ce que Mire affiche avant d'installer la
version, et dans « Quoi de neuf » après.

### Traduire

Les textes de l'interface sont écrits en français dans le code, entourés de `t("…")` ou
`tf("…{}…", …)`. Leur version anglaise est dans `src/i18n_en.rs`. Un test échoue si un
texte n'a pas de traduction.

## Licence

Aucune licence : tous droits réservés. Tu peux télécharger et utiliser Mire, mais pas
copier, modifier ou redistribuer son code sans accord.
