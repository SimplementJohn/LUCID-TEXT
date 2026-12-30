<div align="center">

<img src="crates/app/assets/icon/lucid-text-256.png" alt="Logo de LUCID-TEXT" width="120">

# LUCID-TEXT

**Ouvrez n’importe quoi. Lisez-le comme il a été pensé. Écrivez sans attendre.**

[![Test](https://github.com/SimplementJohn/LUCID-TEXT/actions/workflows/test.yml/badge.svg)](https://github.com/SimplementJohn/LUCID-TEXT/actions/workflows/test.yml)
[![Release](https://img.shields.io/github/v/release/SimplementJohn/LUCID-TEXT?color=f9ae58)](https://github.com/SimplementJohn/LUCID-TEXT/releases/latest)
[![Rust](https://img.shields.io/badge/Rust-2024-dea584?logo=rust&logoColor=white)](https://www.rust-lang.org/)
[![GPUI](https://img.shields.io/badge/UI-GPUI-c4642d)](https://www.gpui.rs/)
[![Platform](https://img.shields.io/badge/platform-Windows%20%7C%20Linux-3b3b3b)](#installer)
[![License: MIT](https://img.shields.io/badge/license-MIT-2ea043)](LICENSE)

[![Télécharger pour Windows](https://img.shields.io/badge/T%C3%A9l%C3%A9charger%20pour%20Windows-f97316?style=for-the-badge)](https://github.com/SimplementJohn/LUCID-TEXT/releases/latest)
[![Télécharger pour Linux](https://img.shields.io/badge/T%C3%A9l%C3%A9charger%20pour%20Linux-3b3b3b?style=for-the-badge&logo=linux&logoColor=white)](https://github.com/SimplementJohn/LUCID-TEXT/releases/latest)

[Installer](#installer) · [Fonctions](#fonctions) · [Raccourcis](#raccourcis) · [Mises à jour](#mises-à-jour) · [Limites](#limites) · [Compiler](#compiler) · [English](README.md)

<a href="https://github.com/SimplementJohn/LUCID-TEXT/releases/latest"><img src="docs/images/hero.webp" alt="Trois fenêtres de LUCID-TEXT : un fichier Markdown et son aperçu, un tableau JSON et un schéma draw.io" width="100%"></a>

</div>

Un bloc-notes léger comme une feuille, et un lecteur pour presque tout ce qui traîne sur votre bureau. Texte, code, Markdown, Word, PDF, draw.io, JSON, SVG, images, GIF : **une petite fenêtre, quatre menus, aucun compte.**

## Une fenêtre, tous les fichiers

Double-cliquez. Il est là, tel qu’il est, dans les couleurs que vous avez choisies.

<p align="center">
  <img src="docs/images/show.webp" alt="La même fenêtre avec des fichiers Markdown, Word, PDF, draw.io, JSON et SVG, l’un après l’autre" width="900">
</p>

<table>
<tr>
<td width="25%" align="center"><h3>0,4 s</h3><sub>jusqu’à la première image</sub></td>
<td width="25%" align="center"><h3>0,13 s</h3><sub>pour lire un fichier de 100 Mo</sub></td>
<td width="25%" align="center"><h3>0,3 ms</h3><sub>pour y taper une lettre</sub></td>
<td width="25%" align="center"><h3>0</h3><sub>compte, pisteur, extension</sub></td>
</tr>
</table>

<sub>Mesuré sur l’ordinateur Windows 11 du mainteneur, avec la version publiée. Le démarrage est surtout celui du pilote graphique.</sub>

> [!NOTE]
> LUCID-TEXT est un projet indépendant, sans lien avec Sublime HQ. Il ne contient aucun fichier, icône ou code du programme Sublime Text. Toutes les images montrent des textes inventés.

> [!WARNING]
> **Le projet est jeune.** C'est une première version. Gardez une copie de ce qui compte, et [dites ce qui ne va pas](https://github.com/SimplementJohn/LUCID-TEXT/issues).

## Installer

Tout est dans la [dernière version](https://github.com/SimplementJohn/LUCID-TEXT/releases/latest) :

| Système | Fichier |
|---|---|
| Windows 10 et 11 | **`windows-x64-setup.exe`** (`windows-arm64-setup.exe` pour un PC ARM) |
| Windows, sans installer | `windows-x64.exe`, ou `windows-arm64.exe` |
| Ubuntu 22.04, Debian 12 et plus récents | `linux-x64.deb` |
| Autres systèmes Linux | `linux-x64.AppImage` |

<p align="center">
  <img src="docs/images/setup.webp" alt="La fenêtre d'installation, à sa première page" width="600">
</p>

**Windows.** Lancez le `setup.exe` et suivez la fenêtre. Aucun droit d'administrateur n'est demandé. LUCID-TEXT est alors dans le menu Démarrer, dans « Ouvrir avec » pour les fichiers Markdown, texte et autres fichiers texte courants, et dans les applications installées de Windows et le Panneau de configuration, où vous pouvez le désinstaller. Il se met à jour tout seul. Pour les scripts : `--quiet`.

Le `.exe` sans `setup` marche tel quel, sans rien installer. **Installer sur cet ordinateur...** dans son menu Aide fait la même chose que le setup, et garde vos onglets.

Pour ouvrir vos fichiers avec lui d'un double-clic, choisissez **Application par défaut...** dans le menu Aide. Windows ne laisse que vous en décider : le menu dit quoi choisir et ouvre la page.

Le programme n'a pas de signature Authenticode : Windows peut afficher « Windows a protégé votre ordinateur » au premier lancement. [Vérifiez d'abord le téléchargement](#vérifier-un-téléchargement).

**Ubuntu et Debian.** `sudo apt install ./lucid-text-*-linux-x64.deb`

**AppImage.** Autorisez l'exécution du fichier, lancez-le, puis choisissez **Installer sur cet ordinateur...** dans le menu Aide. `~/.local/share/lucid-text/LUCID-TEXT.AppImage --uninstall` le retire.

## Fonctions

### Markdown à côté du texte

**Écrivez à gauche. Voyez à droite. Ou écrivez dans l’aperçu même.**

`Ctrl+Maj+M`, et la page apparaît à côté de vos mots. Tableaux, tâches, code en couleurs : tout est en direct.

<p align="center">
  <img src="docs/images/markdown.webp" alt="Un texte Markdown et son aperçu côte à côte" width="100%">
</p>

<p align="center">
  <img src="docs/images/write.webp" alt="Un texte Markdown, son aperçu dessous, et un bloc en cours d’écriture dans l’aperçu" width="100%">
</p>

<details>
<summary>Tous les détails</summary>

`Ctrl+Maj+M` passe du texte aux deux côte à côte, puis à l'aperçu seul, et revient. Les deux côtés défilent ensemble. Les tableaux, les listes de tâches et les blocs de code en couleurs sont montrés, ainsi que les images de votre ordinateur. Une image du web n'est pas chargée : son serveur saurait que vous avez ouvert le texte.

Cliquez un bloc de l'aperçu pour **y écrire** : son Markdown s'affiche à sa place pendant la frappe, et va aussitôt dans le texte. `Échap` termine, les flèches passent au bloc voisin, et un clic après le texte ajoute un bloc. La case d'une tâche se coche.

Glissez la poignée en haut de l'aperçu pour le placer **à droite, dessous, à gauche ou dessus** : la place qu'il prendra est montrée. Un clic sur la poignée passe de droite à dessous.

</details>

### Fichiers Word et PDF

**Sombres le soir, blancs comme une feuille : un clic sur la lune.**

De vraies pages, un sommaire à cliquer, des liens, la copie. Aucune suite bureautique à attendre.

<p align="center">
  <img src="docs/images/docx.webp" alt="Un document Word, moitié sombre et moitié sur blanc, avec son sommaire sur le côté" width="100%">
</p>

<p align="center">
  <img src="docs/images/pdf.webp" alt="Un PDF, moitié sombre et moitié sur blanc" width="100%">
</p>

<details>
<summary>Tous les détails</summary>

Un fichier `.docx` ou `.pdf` s'ouvre avec ses pages l'une sous l'autre, pour être lu. Les titres sont sur le côté : cliquez-en un pour y aller. Les liens marchent aussi, même ceux d'un sommaire dans la page.

Les pages prennent les couleurs sombres du programme, et la lune en haut en fait des feuilles blanches, comme dans le fichier. La molette fait défiler, `Ctrl` et la molette zoome, `Début` et `Fin` vont à la première et à la dernière page. Sélectionnez un texte à la souris et copiez-le avec `Ctrl+C`. `Ctrl+F` cherche. Dans un PDF, `Alt+Gauche` revient après un lien, et un mot de passe est demandé si le fichier en a un.

</details>

### Un fichier draw.io en schéma

**Vos plans réseau, sans navigateur.**

Les vraies formes et images de draw.io, toutes les pages, un zoom toujours net. Et il porte votre thème.

<p align="center">
  <img src="docs/images/drawio.webp" alt="Un schéma réseau draw.io, moitié dans les couleurs du programme et moitié dans celles du fichier" width="100%">
</p>

<details>
<summary>Tous les détails</summary>

Un fichier `.drawio` s'ouvre en schéma, avec toutes ses pages, et avec les formes et les images de draw.io lui-même : appareils réseau, nuages, baies. Glissez pour vous déplacer, aussi avec la molette enfoncée, `Ctrl` et la molette pour zoomer, double-clic pour tout voir. Il prend les couleurs sombres du programme ; la lune en haut rend celles du fichier, sur blanc. `Ctrl+Maj+M` passe à son XML et revient. Le schéma se lit seulement : pour le changer, utilisez draw.io.

</details>

### Un fichier JSON en tableau

**Les accolades deviennent des colonnes.**

Une couleur par colonne. Cliquez une valeur, et vous êtes à sa place dans le texte.

<p align="center">
  <img src="docs/images/json.webp" alt="Un fichier JSON et son tableau dessous, une couleur par colonne" width="100%">
</p>

<details>
<summary>Tous les détails</summary>

`Ctrl+Maj+M` sur un fichier JSON montre un tableau : une ligne par élément, une colonne par nom. Cliquez une valeur pour y aller dans le texte, ou une valeur qui en contient d'autres pour ouvrir son propre tableau. Le retour est en haut, ou avec `Retour arrière`. Les commentaires, les virgules en trop et une valeur par ligne (`.jsonl`) sont lus aussi.

</details>

### Images, SVG et GIF

**Un SVG redessiné pendant que vous l’écrivez.**

PNG, JPEG, WebP, BMP, icônes dans toutes leurs tailles, et des GIF qui bougent.

<p align="center">
  <img src="docs/images/svg.webp" alt="Un texte SVG et son dessin côte à côte, sur un damier clair" width="100%">
</p>

<details>
<summary>Tous les détails</summary>

Les fichiers PNG, JPEG, GIF, BMP, WebP et ICO s'ouvrent en image, une icône avec chacune de ses tailles. Ce qui est transparent laisse voir un damier clair. La molette zoome, un glissement déplace, un double-clic montre tout.

`Ctrl+Maj+M` sur un fichier SVG montre son dessin à côté du texte, redessiné pendant que vous écrivez, et net même de très près.

Un GIF animé est joué, autant de fois que son fichier le dit. `Espace` ou le bouton en haut l'arrête et le relance.

Une image se lit seulement, et `Ctrl+Maj+M` montre ses octets.

</details>

### Recherche

**`Ctrl+F`, partout où il y a des mots.**

Code, Markdown, Word, PDF, tableau JSON, toutes les pages d’un draw.io : la même petite fenêtre, et rien ne bouge dessous.

<p align="center">
  <img src="docs/images/search.webp" alt="La recherche au-dessus d’un fichier Word, avec les résultats éclairés" width="100%">
</p>

<details>
<summary>Tous les détails</summary>

Le mot sélectionné est déjà dans le champ. `Entrée` et `Maj+Entrée`, ou `F3` et `Maj+F3`, vont au résultat suivant et au précédent, et `Échap` ferme. Trois boutons : respecter la casse, mot entier, expression régulière. Dans un texte, `Ctrl+H` ajoute le remplacement.

Les images et les fichiers montrés en octets n'ont pas de recherche.

</details>

### Impression

**`Ctrl+P`, toujours sur blanc.**

Sombre à l’écran, de l’encre sur le papier. Le code garde ses couleurs, le Markdown sa mise en page, un schéma ses traits nets.

<p align="center">
  <img src="docs/images/print.webp" alt="Des pages imprimées : un fichier Word, du code, du Markdown et un schéma" width="100%">
</p>

<details>
<summary>Tous les détails</summary>

`Ctrl+P` ou **Fichier > Imprimer** ouvre la fenêtre de Windows, avec l'imprimante, les pages et les copies. « Microsoft Print to PDF » fait un fichier PDF. Les pages partent en arrière-plan : continuez à écrire, ou annulez dans la barre d'état.

- **Texte et code** : les longues lignes sont coupées, avec le nom du fichier et le numéro de page en bas.
- **Markdown** : l'aperçu quand vous le voyez, sinon le texte.
- **Word et PDF** : leurs propres pages. Celles d'un PDF sont imprimées en images de 300 points par pouce. Un PDF dont l'auteur interdit l'impression n'est pas imprimé.
- **draw.io, SVG et images** : une feuille chacun, couchée quand c'est mieux. D'un GIF, l'image que vous voyez.
- **JSON** : son texte, pas son tableau. Les fichiers montrés en octets ne s'impriment pas.

Sous Windows seulement pour l'instant.

</details>

### Paramètres

**Chaque type de fichier s’ouvre à votre façon.**

Les PDF toujours sur blanc ? Le Markdown toujours côte à côte ? Choisissez une fois. `Ctrl+,`, et c’est appliqué aussitôt.

<p align="center">
  <img src="docs/images/settings.webp" alt="La page des paramètres, avec la façon d’ouvrir chaque type de fichier" width="100%">
</p>

<details>
<summary>Tous les détails</summary>

`Ctrl+,` ou la roue dentée de la barre d'état les ouvre. Un choix compte tout de suite. La recherche en haut, ou `Ctrl+F`, trouve un réglage par son nom, son explication ou l'un de ses choix, avec ou sans accents, sur toutes les pages à la fois. `Échap` efface la recherche, puis ferme.

**Types de fichiers** dit comment s'ouvre chacun : Markdown, JSON, SVG et draw.io en texte, côte à côte ou en aperçu seul, et de quel côté va l'aperçu. Les pages des fichiers PDF, Word et draw.io suivent le programme, ou restent toujours claires ou toujours sombres. Pour toute autre extension, comme `.log`, choisissez le retour à la ligne et le langage des couleurs. Dans un fichier ouvert, la lune et `Ctrl+Maj+M` ne changent que lui, et un onglet qui revient est comme vous l'avez laissé.

</details>

### Thèmes

**Quatre ambiances, et du vrai verre.**

LUCID-TEXT, Clair, Sombre, Noir. Sous Windows 11, ajoutez Mica, Acrylique ou HyperGlass, qui courbe ce qui est derrière la fenêtre.

<p align="center">
  <img src="docs/images/themes.webp" alt="La même fenêtre dans les thèmes LUCID-TEXT, Clair, Sombre et Noir" width="100%">
</p>

<p align="center">
  <img src="docs/images/glass.webp" alt="LUCID-TEXT avec HyperGlass, moitié dans le thème LUCID-TEXT et moitié en Clair, devant une image rayée" width="100%">
</p>

<details>
<summary>Tous les détails</summary>

**Affichage > Thème** change les couleurs tout de suite. LUCID-TEXT est celui du départ. En Clair, les documents et les schémas s'ouvrent sur blanc.

Sous Windows 11, une matière peut se voir derrière les barres de chaque thème : Mica, Acrylique, ou HyperGlass, le verre de [rustyfiles](https://github.com/gelenmedya/rustyfiles), qui courbe et floute ce qui est derrière la fenêtre. Le texte garde toujours un fond uni.

</details>

### L'effet d'écriture

**Des lettres qui se posent en douceur.**

Ce que vous tapez apparaît en fondu, et le curseur glisse. Rien ne vous ralentit : ce n’est qu’un dessin.

<p align="center">
  <img src="docs/images/typing.webp" alt="Des lettres qui apparaissent pendant la frappe" width="592">
</p>

<details>
<summary>Tous les détails</summary>

Ce que vous tapez apparaît en douceur, ce que vous effacez s'en va de même, et le curseur glisse. Ce n'est qu'un dessin : une lettre est dans le texte dès que la touche est pressée. L'effet vient du terminal SSH de [RUSTY-RDC](https://github.com/SimplementJohn/RUSTY-RDC). Il s'arrête quand les animations sont désactivées dans votre système, et le menu Affichage le coupe.

</details>

### Enregistrer

**Fermez sans y penser. Rien n’est perdu.**

Les textes s’enregistrent seuls, même ceux que vous n’avez jamais nommés. Un fichier n’est jamais laissé à moitié écrit.

<p align="center">
  <img src="docs/images/tabs.webp" alt="La barre des onglets avec ses deux boutons" width="100%">
</p>

<details>
<summary>Tous les détails</summary>

Le nouveau texte est écrit à côté de l'ancien fichier et ne prend sa place qu'une fois complet. Si un autre programme a changé le fichier entre-temps, LUCID-TEXT demande au lieu de l'écraser. Si l'encodage du fichier n'a pas l'un de vos caractères, il dit lequel et propose l'UTF-8.

Vos textes **s'enregistrent seuls**, tant que la disquette de la barre des onglets est activée : une seconde après la frappe, quand vous passez à un autre programme, à la fermeture, et quand Windows s'arrête. Ce qu'un autre programme a changé n'est jamais écrasé : la barre d'état le dit, et `Ctrl+S` laisse choisir. Un texte sans emplacement est gardé en brouillon, nommé d'après sa première ligne : il est dans **Fichier > Récents**, et `Ctrl+S` le range où vous voulez.

Deux boutons à droite de la barre, activés au départ. Avec le fantôme, **Ne pas garder les onglets**, chaque lancement est propre. Éteignez-le, et vos onglets reviennent comme vous les avez laissés. Avec la disquette, l'[**enregistrement automatique**](#enregistrer), aucun texte n'est perdu dans les deux cas. Sur un ordinateur partagé, éteignez la disquette et laissez le fantôme : rien n'est alors retenu, ni texte ni nom de fichier, et un texte qui n'a jamais eu de fichier disparaît à la fermeture. Deux limites : Windows tient sa propre liste de fichiers récents, que LUCID-TEXT ne touche pas, et rien n'est demandé quand Windows s'arrête.

</details>

### Quatre menus, pas plus

**Rien à apprendre. 35 langues.**

LUCID-TEXT parle la vôtre dès le premier lancement.

<p align="center">
  <img src="docs/images/menu.webp" alt="Le menu Fichier" width="100%">
</p>

<details>
<summary>Tous les détails</summary>

Le reste est dans la barre d'état : cliquez l'encodage, les fins de ligne ou le langage du fichier pour les changer. Le globe change la langue de LUCID-TEXT.

Il démarre dans la langue de votre ordinateur, ou en anglais s'il ne la connaît pas. Le globe, ou **Affichage > Langue**, en propose 35 : les 24 langues de l'Union européenne, l'albanais, le biélorusse, le catalan, le coréen, l'islandais, le macédonien, le norvégien, le russe, le serbe, le turc et l'ukrainien. Le français et l'anglais sont écrits à la main ; les autres sont traduits par IA et pas encore relus par des personnes dont c'est la langue. Une correction, c'est une ligne dans [`crates/win/languages`](crates/win/languages).

</details>

### Dans rustyfiles

**Chez lui dans votre gestionnaire de fichiers.**

En module, il prend l’apparence de rustyfiles, en direct.

<p align="center">
  <img src="docs/images/rustyfiles.webp" alt="LUCID-TEXT en module, moitié dans une apparence sombre et moitié dans une apparence claire de rustyfiles" width="100%">
</p>

<details>
<summary>Tous les détails</summary>

LUCID-TEXT peut aussi être un module du gestionnaire de fichiers [rustyfiles](https://github.com/gelenmedya/rustyfiles), dès qu'il est dans sa boutique. Il prend alors ses couleurs, son accent, sa police, la taille de ses textes, la matière de ses fenêtres et sa langue, et les suit en direct. rustyfiles l'installe, le met à jour et le retire : LUCID-TEXT n'y cherche aucune mise à jour et n'ouvre aucune connexion. Un autre thème reste possible. Les fichiers `addon-x64.zip` et `addon-arm64.zip` d'une version sont pour cette boutique.

</details>

### Pour votre code

| | |
|---|---|
| **Rapide** | Une image coûte autant pour dix lignes que pour un million : seul ce que vous voyez est dessiné. Les fichiers sont lus en arrière-plan |
| **Tout texte** | UTF-8, UTF-16 et Windows-1252, en LF ou CRLF. Chaque fichier garde ce qu'il a. Un fichier qui n'est pas du texte est montré en octets |
| **Code** | Des couleurs pour beaucoup de langages, plusieurs curseurs, recherche et remplacement par expressions régulières |
| **Discret** | Aucun compte, aucune télémétrie, aucune extension. La seule connexion est la recherche de mises à jour |

## Raccourcis

| Raccourci | Effet |
|---|---|
| `Ctrl+N`, `Ctrl+O` | Nouvel onglet, ouvrir |
| Clic molette | Fermer l'onglet ; à côté des onglets, en ouvrir un |
| `Ctrl+S`, `Ctrl+Maj+S` | Enregistrer, enregistrer sous |
| `Ctrl+P` | Imprimer |
| `Ctrl+W`, `Ctrl+Maj+T` | Fermer l'onglet, rouvrir l'onglet fermé |
| `Ctrl+Tab`, `Ctrl+Maj+Tab` | Onglet suivant, précédent |
| `Ctrl+Maj+M` | Texte, côte à côte, aperçu (un tableau pour du JSON, un dessin pour draw.io et SVG) |
| `Ctrl+,` | Paramètres |
| `Espace` | Arrêter un GIF animé, ou le relancer |
| `Alt+Z` | Retour à la ligne |
| `Ctrl++`, `Ctrl+-`, `Ctrl+0` | Agrandir, réduire, taille normale |
| `Ctrl+F`, `F3`, `Maj+F3` | Rechercher, suivant, précédent |
| `Ctrl+H`, `Ctrl+G` | Remplacer, aller à une ligne |
| `Ctrl+D` | Sélectionner le mot, puis le même plus loin, avec un curseur sur chacun |
| `Ctrl`+clic | Un curseur de plus |
| `Ctrl+Maj+↑`, `Ctrl+Maj+↓` | Sélectionner jusqu'au début de la ligne, de la ligne suivante |
| `Ctrl+L` | Sélectionner la ligne |
| `Alt+↑`, `Alt+↓` | Déplacer la ligne |
| `Ctrl+Maj+D`, `Ctrl+Maj+K` | Dupliquer, supprimer la ligne |

## Mises à jour

LUCID-TEXT cherche une nouvelle version sur GitHub peu après le lancement, puis toutes les quelques heures. Le bouton avec la flèche, à droite des onglets, cherche tout de suite, ou active et arrête tout cela, comme le menu Aide. Il devient un « i » orange quand il y a une nouvelle version, et propose alors de redémarrer. Votre version est à droite de la barre d'état. Un bandeau sous les onglets l'annonce et montre le téléchargement. Une mise à jour signée par ce projet est mise en place et sert au lancement suivant, ou tout de suite avec **Redémarrer** : vos onglets reviennent. Le programme ne redémarre jamais tout seul : vous êtes peut-être en train d'écrire.

Un `.deb` appartient au système : le programme annonce une nouvelle version, et vous la téléchargez dans les [versions](https://github.com/SimplementJohn/LUCID-TEXT/releases).

### Vérifier un téléchargement

Chaque fichier est construit par GitHub depuis les sources, avec une attestation :

```sh
gh attestation verify lucid-text-<version>-windows-x64.exe --repo SimplementJohn/LUCID-TEXT
```

Ou comparez son empreinte avec la ligne de `SHA256SUMS` : `Get-FileHash <fichier>` sous Windows, `sha256sum <fichier>` sous Linux. Le détail est dans [SECURITY.md](SECURITY.md).

## Vos données

Les réglages, les fichiers récents et les onglets gardés sont dans `%APPDATA%\Lucid Text`, sous Linux dans `~/.config/lucid-text`. Les textes gardés y sont **tels quels, non chiffrés**. « Ne pas garder les onglets » les efface.

La seule connexion est la recherche de mises à jour, vers GitHub. Aucune télémétrie.

## Limites

- Pas de macOS.
- Mica, Acrylique et HyperGlass demandent Windows 11 22H2, et la barre de titre reste opaque sur HyperGlass. Sur certains ordinateurs, une fenêtre en HyperGlass manque sur les captures et les partages d'écran.
- En module de rustyfiles, « Ouvrir avec » ne le propose pas.
- Un texte de plus de 1 Go ne s'ouvre pas.
- Ni extensions, ni serveur de langage, ni arbre de dossiers : voir [ROADMAP.md](ROADMAP.md#out-of-scope).
- Une ligne de plus de 4 096 octets n'a pas de couleurs. PowerShell n'en a pas encore non plus.
- Le texte suit une grille de cases égales : l'arabe et les autres écritures liées s'affichent mal.
- Un fichier draw.io est dessiné par LUCID-TEXT lui-même, avec les bibliothèques de draw.io. Une forme rare peut manquer et devient alors un rectangle, et une image du web n'est pas chargée.
- Les fichiers Word et PDF se lisent seulement. Un `.docx` est mis en page par LUCID-TEXT lui-même : une ligne ou une page peut finir ailleurs que dans Word. Les images EMF ou WMF deviennent un cadre avec leur nom, les équations sont en texte simple, et un ancien `.doc` ne s'ouvre pas.
- Le tableau JSON s'arrête à 64 Mo et à 500 colonnes, et se lit seulement : le texte se change dans le texte.
- L'aperçu s'arrête à 16 Mo de Markdown, et son texte se sélectionne un bloc à la fois, quand vous y écrivez.
- Les couleurs suivent des motifs et ne comprennent pas le code : un code inhabituel peut être mal coloré.
- L'encodage d'un fichier sans marque est deviné. S'il est faux, cliquez-le dans la barre d'état et relisez le fichier avec un autre.
- Pas encore essayé : Windows 10, un ordinateur ARM64, et l'usage quotidien sur un bureau Linux.

## Compiler

Il faut [rustup](https://rustup.rs/), et sous Windows les [Build Tools for Visual Studio](https://visualstudio.microsoft.com/downloads/) avec « Développement Desktop en C++ ». Sous Ubuntu ou Debian : `xargs sudo apt install -y < packaging/linux/build-packages.txt`.

```sh
git clone https://github.com/SimplementJohn/LUCID-TEXT
cd LUCID-TEXT
cargo run -p app              # le programme
cargo run -p app -- --demo    # avec des textes inventés
cargo build -p app --release  # target/release/lucid-text.exe
```

Le détail, le plan du code et les choix de conception sont dans le [README anglais](README.md#how-it-works) et dans [docs/decisions](docs/decisions/README.md).

## Contribuer

Les issues et les pull requests sont les bienvenues, en français ou en anglais. Commencez par [CONTRIBUTING.md](CONTRIBUTING.md), puis [GUARDRAILS.md](GUARDRAILS.md).

## Licence

[MIT](LICENSE). Les parties qui viennent d'autres projets sont nommées dans [NOTICE](NOTICE).
