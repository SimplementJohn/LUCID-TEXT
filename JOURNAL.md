# Journal de bord

Où en est LUCID-TEXT, jour par jour. Le plus récent en premier. Les règles de tenue sont dans `CLAUDE.md`.

## Où on en est

- **Version publiée** : 0.18.0.
- **Ensuite, dans l'ordre** (détail dans `ROADMAP.md`) :
  1. [ ] Imprimer sur une vraie imprimante, par la boîte de dialogue de Windows
  2. [ ] Essayer sur Windows 10, un PC ARM et un vrai bureau Linux
  3. [ ] Mesurer les chiffres du README sur de vrais ordinateurs
  4. [ ] Décider : laisser ou non le programme en veille après la fermeture, pour un démarrage immédiat
  5. [ ] Exporter l'aperçu en HTML
  6. [ ] Suivre la demande d'entrée dans la boutique de rustyfiles (n° 7910), puis lui proposer chaque nouvelle version
  7. [ ] Faire relire les traductions par des personnes dont c'est la langue
- **À savoir** : même base que RUSTY-RDC pour le dépôt, les mises à jour et l'installation. La clé de RUSTY-RDC ne sert jamais ici.

## 2026-12-31

- Boutique de rustyfiles : le mainteneur a relu le code de la demande n° 7910 (réseau, système, mises à jour) et n'a rien trouvé de nocif. Il demandait le lien VirusTotal du zip ARM64, oublié : 0 sur 65, ajouté à la demande. Sa décision est attendue. Toujours pas essayé : un PC ARM.

## 2026-12-30

- Boutique de rustyfiles : la demande n° 7910 propose maintenant la 0.18.0 au lieu de la 0.15.0, avec « .drawio, .pdf and .docx viewer » en haut de la fiche. Leurs tests automatiques sont verts, la relecture est attendue. VirusTotal, zip x64 : 0 sur 68.
- Zip publié de la 0.18.0 essayé dans une copie à part de rustyfiles 1.3.5 : mise à jour depuis la 0.15.0 pendant qu'elle tourne, ouvrir deux fois, thèmes clair et noir en marche, retrait avec un texte jamais enregistré, installation neuve. Bon. Pas essayé ainsi : HyperGlass, le zip ARM64.
- Version 0.18.0 : un clic molette à côté des onglets en ouvre un. `Ctrl+Maj+↑` et `Ctrl+Maj+↓` sélectionnent, comme ailleurs ; déplacer une ligne passe à `Alt+↑` et `Alt+↓`.
- Version 0.18.0 : page des paramètres redessinée, avec les thèmes en petites fenêtres, une explication sous les réglages et des icônes. La recherche trouve aussi par les choix (« mica »), sans les accents, range les résultats par page et marque les mots. Cinq textes de plus dans les 33 langues, traduits par IA.
- Version 0.18.0, essayé dans une vraie fenêtre, avec de vraies touches : la sélection et le déplacement de lignes, le clic molette à côté d'un onglet et dessus, la recherche « mica ». Démarrage : meilleur temps de 0,61 s, comme la 0.17.0, sur un ordinateur occupé.
- Un test échouait quand le disque de la CI était lent : il tapait moins longtemps que la plus longue pause entre deux écritures. Le test est corrigé, le programme était bon.
- Mise à jour réelle de la 0.17.0 à la 0.18.0 : en place en 10 s, redémarrée, empreinte de la version publiée.
- Version 0.17.0 : `Ctrl+F` partout où il y a des mots (texte, Markdown, Word, PDF, tableau JSON, toutes les pages d'un draw.io), dans une petite fenêtre en haut à droite, la même partout. Rien pour les images et les octets.
- Version 0.17.0 : `Ctrl+P` imprime, sous Windows, toujours sur blanc : texte et code en couleurs, aperçu Markdown, Word, PDF, draw.io, SVG, images. En arrière-plan, avec « Annuler » dans la barre d'état. Un PDF dont l'auteur l'interdit n'est pas imprimé. Les pages d'un PDF partent en images de 300 points par pouce.
- Impression essayée pour de vrai vers « Microsoft Print to PDF », sans la boîte de dialogue, pages regardées : code de 40 pages, README de 17 pages, longs tableaux, Word, PDF, draw.io, SVG, image. Un journal de 20 000 lignes : 351 pages, aucune ligne perdue, 115 Mo de mémoire au plus. L'imprimante PDF de Windows prend environ une demi-seconde par page, le programme moins de 0,1 s. Pas essayé : une vraie imprimante, la boîte de dialogue de Windows.
- Vitesse de la 0.17.0, mesurée avec la 0.16.0 sur le même Windows 11 : démarrage 0,59 s avant et après, fichier de 100 Mo 0,66 s puis 0,64 s, frappe pas plus lente. `Ctrl+F` dessiné en 4 à 7 ms, dans une copie de développement.
- Session Windows déconnectée ce jour-là : la recherche a été vue dans des images que le programme a dessinées lui-même, dans une copie à part, pas à l'écran.
- Mise à jour réelle de la 0.16.0 à la 0.17.0 : en place en 10 s, redémarrée, empreinte de la version publiée.
- Version 0.16.0 : un GIF animé est joué, autant de fois que son fichier le dit, avec un bouton et `Espace` pour l'arrêter. Rien ne tourne quand son onglet est caché.
- Version 0.16.0 : une page de paramètres, avec `Ctrl+,`, le menu Édition ou la roue dentée de la barre d'état. Chaque type de fichier a sa façon de s'ouvrir : texte, côte à côte ou aperçu seul, côté de l'aperçu, pages claires ou sombres. Une autre extension peut avoir son retour à la ligne et son langage.
- Changé dans la 0.16.0 : la lune ne change plus que le fichier ouvert. Le choix fait avant est repris pour les PDF, Word et draw.io.
- README refait en français et en anglais : une grande image par fonction, les détails repliés, une image animée qui passe d'un type de fichier à l'autre.
- Version 0.16.0, essayé dans une vraie fenêtre : un GIF joué puis arrêté avec `Espace`, un PDF toujours sur blanc, un Markdown côte à côte, la page en clair, en sombre et en allemand. Démarrage mesuré avec la 0.15.0 : 0,61 s avant et après. Un GIF joue aussi quand les animations de Windows sont coupées.
- Mise à jour réelle de la 0.15.0 à la 0.16.0 : en place en 10 s, redémarrée, empreinte de la version publiée.
- Version 0.15.0 publiée. Démarrage mesuré avec la 0.14.0 sur le même Windows 11, lancement du processus compris : 0,65 s avant, 0,66 s après, pareil avec HyperGlass.
- Mise à jour réelle de la 0.14.0 à la 0.15.0 : en place en 10 s, redémarrée, empreinte de la version publiée.
- Zip publié de la 0.15.0 essayé dans une copie à part de rustyfiles 1.3.5 : installer, ouvrir deux fois, thème changé, mise à jour et retrait pendant qu'il tourne. Bon. Pas essayé ainsi : HyperGlass.
- Demande d'entrée dans la boutique de rustyfiles ouverte : gelenmedya/rustyfiles, n° 7910. Leur relecture passe le zip à VirusTotal.
- Bibliothèque D-Bus de Linux mise à jour : une faille connue venait d'être publiée.

## 2026-12-29

- Relecture complète par une session neuve : 14 défauts trouvés, tous traités. Les plus graves : un texte tapé pendant le retour des onglets était perdu, fermer pendant un enregistrement le coupait, deux programmes pouvaient écraser leurs onglets.
- Essai réel du programme sous Windows 11 : un second lancement ne donnait pas ses fichiers au premier. Corrigé, puis réessayé : 42 ms.
- Démarrage : de 0,62 s à 0,4 s. L'objectif de 0,3 s n'est pas atteint, le reste est l'ouverture du pilote graphique.
- Dépôt GitHub créé, privé pour l'instant. Première CI verte sous Windows et Linux.
- Installation complète, comme RUSTY-RDC : liste des applications de Windows avec taille et liens, choix de l'application par défaut, désinstallation qui demande et répond. Le programme installé reprend la main avec les onglets.
- Bandeau de mise à jour sous les onglets : téléchargement, redémarrer, nouveautés, plus tard.
- Essayé pour de vrai sous Windows 11 : installer avec un texte jamais enregistré, le retrouver dans le programme installé, désinstaller pendant qu'il tourne. Rien ne reste. La page « Applications par défaut » de Windows s'ouvre parfois sur la liste complète : la question le dit.
- Dépôt public. Clé de signature créée : partie privée dans l'environnement `release` de GitHub, avec une copie chez le mainteneur, à garder hors ligne aussi.
- Version 0.1.0 publiée, signée, vérifiée après téléchargement et installée sur un bureau Windows à part.
- Version 0.2.0 : un clic sur un bloc de l'aperçu permet d'y écrire, la case d'une tâche se coche, l'aperçu se glisse sur un autre côté avec la place montrée. Essayé dans une fenêtre réelle : le glissement de droite à dessous, et un bloc ouvert. La frappe dans un bloc : par les tests seulement.
- Mise à jour essayée pour de vrai sous Windows 11 : la 0.1.0 installée a trouvé la 0.2.0 seule, l'a mise en place en 9 s, a montré le bandeau, et « Redémarrer » a rendu le texte jamais enregistré. L'empreinte est celle de la version publiée.
- Version 0.3.0 : `Ctrl+Maj+M` sur un fichier JSON montre un tableau, une couleur par colonne. Corrigé : Coller et Annuler du menu allaient au texte principal pendant l'écriture dans l'aperçu.
- Version 0.4.0 : un vrai fichier d'installation, `...-setup.exe`. C'est le même programme, qui s'installe quand il porte ce nom. Essayé sous Windows 11 avec une copie construite ici : question, installation, présence dans le Panneau de configuration et le menu Démarrer, lancement.
- Version 0.4.1 : les petites boîtes de l'installation faisaient peur. À la place, une fenêtre d'assistant classique : bienvenue, options, progression, fin, et la même pour désinstaller. Raccourci sur le Bureau en option. Essayé en vrai sous Windows 11, avec une copie construite ici : installer, lancer, désinstaller, rien ne reste.
- Version 0.5.0 : un bouton de mise à jour à côté du fantôme, vert quand une version est là, et la version du programme à droite de la barre d'état.
- Mise à jour réelle de la 0.4.1 à la 0.5.0 sous Windows 11 : trouvée seule, en place en 9 s, « Redémarrer » a rendu le brouillon.
- Version 0.6.0 : un fichier `.drawio` s'ouvre en schéma (pages, zoom, déplacement), en lecture seule. Essayé avec deux vrais schémas réseau, dont un compressé. Le bouton de mise à jour devient un « i » orange et pose une vraie question pour redémarrer : vue en démonstration, pas encore essayée avec une vraie version.
- Mise à jour réelle de la 0.5.0 à la 0.6.0 : bonne. Au premier essai, le renommage a échoué, sans doute parce que le script d'essai lisait le programme au même moment. Corrigé dans la 0.7.0.
- Version 0.6.1 : la fenêtre s'ouvre toujours à une taille normale, jamais agrandie. Essayé en vrai : agrandir, fermer, rouvrir.
- Mise à jour réelle de la 0.6.0 à la 0.6.1 par le « i » orange et sa question : bonne, onglets et brouillon rendus.
- Version 0.7.0 : le bouton de mise à jour ouvre une petite liste, chercher tout de suite ou activer les mises à jour automatiques. Un programme lu par un autre pendant la mise à jour n'est plus un échec : on réessaie pendant 5 s.
- Version 0.8.0, schémas : ils prennent les couleurs sombres du programme, et une lune rend celles du fichier. Le texte garde un contraste d'au moins 4,5 avec son fond.
- Version 0.8.0, vitesse, mesurée avant et après sur le même Windows 11 : ouvrir 200 fichiers, de 1,7 à 0,9 s ; 100 fichiers d'un lecteur réseau, de 1,6 à 0,8 s ; retour de 200 onglets, de 0,8 à 0,7 s ; 40 lettres avec 200 onglets, de 234 à 94 ms de processeur ; une image d'un schéma de 5 000 formes vu en entier, de 100 à 1 ms. Démarrage à vide inchangé, environ 0,55 s jusqu'à la fenêtre, lancement du processus compris.
- Mise à jour réelle de la 0.7.0 à la 0.8.0 : bonne, et la lune essayée dedans.
- Version 0.9.0 : enregistrement automatique, un bouton disquette à côté du fantôme, éteint au départ. Essayé dans une vraie fenêtre : après une pause, à la fermeture, et avec le message d'extinction de Windows envoyé à la main. Pas essayé : une vraie extinction, une coupure de courant.
- Mise à jour réelle de la 0.8.0 à la 0.9.0 : bonne. Enregistrement automatique essayé avec le programme publié.
- Version 0.10.0 : un texte jamais enregistré devient un brouillon, dans un dossier à nous et dans Fichier > Récents. Disquette et fantôme activés au départ. Essayé dans une vraie fenêtre, comme au premier lancement : pause, fermeture aussitôt, retour par le menu.
- Mise à jour réelle de la 0.9.0 à la 0.10.0 : bonne.
- Version 0.11.0, schémas : les vraies formes et images de draw.io sont dans le programme. Un schéma réseau de deux pages comparé à draw.io : pratiquement pareil. La molette enfoncée déplace.
- Version 0.11.0, images : PNG, JPEG, GIF, BMP, WebP, ICO, SVG et PDF s'ouvrent, en lecture seule. `Ctrl+Maj+M` montre le dessin d'un SVG à côté du texte.
- Version 0.11.0, bandeau : il dit quand un texte n'a pas de place sur le PC, n'est gardé nulle part, ou n'a pas pu être enregistré.
- Version 0.11.0, nom : « LUCID-TEXT » partout, aussi dans « Ouvrir avec ». Pas essayé : ce que l'Explorateur montre après la mise à jour d'une vraie installation.
- Mise à jour réelle de la 0.10.0 à la 0.11.0 : bonne, onglets et brouillon rendus. Une première fenêtre d'essai est restée noire : l'ordinateur était à 100 %.
- Version 0.12.0 : les fichiers `.docx` et PDF ont un sommaire à cliquer, des liens, la copie de texte, et deux aspects, sombre comme le programme ou feuille blanche. Recherche et mot de passe pour les PDF. Écrits par des agents, puis assemblés, relus et corrigés ici.
- Version 0.12.0, essayé dans une vraie fenêtre : un document Word et des PDF, en sombre et en clair, le sommaire et la sélection de Word, l'écran du mot de passe. Par les tests seulement : liens, recherche dans un PDF, mot de passe tapé.
- Version 0.12.0, vitesse, mesurée avec la 0.11.0 sur le même Windows 11 : fichier de 100 Mo affiché en 0,61 s au lieu de 0,75 s ; démarrage à vide de 0,585 à 0,572 s, presque pareil. Le reste est le lancement du processus et le pilote graphique.
- Version 0.12.0, logo : nouveau dessin, avec le nom plus grand. Entier à partir de 40 pixels, la lettre seule en dessous.
- Mise à jour réelle de la 0.11.0 à la 0.12.0 : en place en 11 s, redémarrée, onglets et brouillon gardés. Vérifiée par les processus et les fichiers : la session Windows était déconnectée, donc aucune image du programme publié.
- README refait en français et en anglais : toutes les images reprises avec la 0.12.0 publiée, vue à l'écran pour la première fois, une galerie en tête, l'effet d'écriture animé. `scripts/readme-pictures.py` les compose.
- Version 0.13.0 : 35 langues, celles d'Europe et le coréen. La langue du PC par défaut, une autre avec le globe de la barre d'état ou Affichage > Langue, sans redémarrer. Traductions faites par IA, pas relues par des natifs. Vus dans une fenêtre réelle : allemand, coréen, finnois, grec, hongrois, maltais, néerlandais et russe ; les autres par les tests seulement.
- Corrigé dans la 0.13.0 : dans un tableau JSON, « 2 champs » était coupé.
- Logo : sous 40 pixels, la lettre seule passait pour l'ancien logo dans la barre des tâches et le menu Démarrer. Dessin entier à toutes les tailles dès la 0.14.0, et Windows est prié de redessiner les raccourcis à chaque mise à jour.
- Mise à jour réelle de la 0.12.0 à la 0.13.0 : en place en 15 s, redémarrée, empreinte de la version publiée.
- Version 0.14.0 : Affichage > Thème, avec LUCID-TEXT au départ, puis Clair, Sombre et Noir.
- Version 0.14.0 : le même programme est aussi un module de rustyfiles. Il suit son apparence et sa langue, ne se met pas à jour seul et ne touche pas au registre. Essayé dans un dossier de modules imité, avec une copie construite ici : `look.json` changé en marche (clair, allemand puis coréen, Mica, texte plus grand), second lancement, retrait pendant qu'il tourne. Le texte jamais enregistré est resté dans les brouillons.
- Mise à jour réelle de la 0.13.0 à la 0.14.0 : en place en 11 s, redémarrée, onglets et brouillon gardés, empreinte de la version publiée.
- Zip publié de la 0.14.0 essayé dans une copie à part de rustyfiles 1.3.5 : fiche, installer, ouvrir deux fois, thème changé, mise à jour et retrait pendant qu'il tourne. Bon. À côté d'un LUCID-TEXT déjà ouvert, « Ouvrir » l'amène devant, et retirer le module le laisse tranquille.
- Version 0.15.0 : Mica, Acrylique et HyperGlass, le verre de rustyfiles, derrière les barres de chaque thème. Vus sur un vrai écran : HyperGlass en LUCID-TEXT et en Clair, Acrylique. En module, le verre suit les réglages de rustyfiles. Sur cet ordinateur, une fenêtre en HyperGlass manque sur les captures, comme celles de rustyfiles.
- Corrigé dans la 0.15.0 : le module de la 0.14.0 cachait Mica et l'Acrylique sous un fond opaque de GPUI Component. Les essais ne l'avaient pas montré.
- `vendor/gpui_renderer_d3d11` : le moteur de rendu de GPUI, une ligne changée, pour laisser la place au verre.
- Pas encore essayé : Windows 10, un PC ARM, un vrai bureau Linux, l'application par défaut sous Linux.

## 2026-12-28

- Début du projet : un éditeur de texte très rapide, avec un aperçu Markdown à côté du texte quand on le veut.
- Écrits : l'éditeur et son effet d'écriture, les onglets gardés ou non, l'enregistrement sans risque, l'aperçu, la coloration, la mise à jour, l'installation, l'organisation du dépôt.
- Essayé : les tests de `crates/updater` et `crates/win` sous Windows 11 et sous Ubuntu 22.04 (WSL), les scripts de la CI.
- Pas encore essayé : la CI sur GitHub, le `.deb` et l'AppImage, une mise à jour de bout en bout, Windows 10, un PC ARM.
- Ce journal commence.
