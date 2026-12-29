# Journal de bord

Où en est LUCID TEXT, jour par jour. Le plus récent en premier. Les règles de tenue sont dans `CLAUDE.md`.

## Où on en est

- **Version publiée** : 0.1.0.
- **Ensuite, dans l'ordre** (détail dans `ROADMAP.md`) :
  1. [ ] Version 0.2.0 : écrire directement dans l'aperçu Markdown, placer l'aperçu à droite, dessous, à gauche ou dessus
  2. [ ] Vérifier que la version 0.1.0 installée se met à jour seule
  3. [ ] Version 0.3.0 : un fichier JSON en tableau, avec `Ctrl+Maj+M`
  4. [ ] Essayer sur Windows 10, un PC ARM et un vrai bureau Linux
- **À savoir** : même base que RUSTY-RDC pour le dépôt, les mises à jour et l'installation. La clé de RUSTY-RDC ne sert jamais ici.

## 2026-12-29

- Relecture complète par une session neuve : 14 défauts trouvés, tous traités. Les plus graves : un texte tapé pendant le retour des onglets était perdu, fermer pendant un enregistrement le coupait, deux programmes pouvaient écraser leurs onglets.
- Essai réel du programme sous Windows 11 : un second lancement ne donnait pas ses fichiers au premier. Corrigé, puis réessayé : 42 ms.
- Démarrage : de 0,62 s à 0,4 s. L'objectif de 0,3 s n'est pas atteint, le reste est l'ouverture du pilote graphique.
- Dépôt GitHub créé, privé pour l'instant. Première CI verte sous Windows et Linux.
- Installation complète, comme RUSTY-RDC : liste des applications de Windows avec taille et liens, choix de l'application par défaut, désinstallation qui demande et répond. Le programme installé reprend la main avec les onglets.
- Bandeau de mise à jour sous les onglets : téléchargement, redémarrer, nouveautés, plus tard.
- Essayé pour de vrai sous Windows 11 : installer avec un texte jamais enregistré, le retrouver dans le programme installé, désinstaller pendant qu'il tourne. Rien ne reste. La page « Applications par défaut » de Windows s'ouvre parfois sur la liste complète : la question le dit.
- Dépôt public. Clé de signature créée : partie privée dans l'environnement `release` de GitHub, avec une copie chez le mainteneur, à garder hors ligne aussi.
- Pas encore essayé : une mise à jour de bout en bout, Windows 10, un PC ARM, un vrai bureau Linux, l'application par défaut sous Linux.

## 2026-12-28

- Début du projet : un éditeur de texte très rapide, avec un aperçu Markdown à côté du texte quand on le veut.
- Écrits : l'éditeur et son effet d'écriture, les onglets gardés ou non, l'enregistrement sans risque, l'aperçu, la coloration, la mise à jour, l'installation, l'organisation du dépôt.
- Essayé : les tests de `crates/updater` et `crates/win` sous Windows 11 et sous Ubuntu 22.04 (WSL), les scripts de la CI.
- Pas encore essayé : la CI sur GitHub, le `.deb` et l'AppImage, une mise à jour de bout en bout, Windows 10, un PC ARM.
- Ce journal commence.
