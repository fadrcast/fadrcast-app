# Versions de Fadrcast

Ce que chaque version change pour ceux qui s'en servent. L'interface lit ce fichier : garder ses titres et sa forme.

## 0.2.1 - 2027-01-02

### Corrections
- Un titre ou un flash pouvait passer deux fois de suite, surtout avec une image dans le fichier. Il ne passe plus qu'une fois.
- La page Antenne ne plante plus quand deux titres identiques se suivent.
- Certains MP3 étaient mesurés à quelques millisecondes, ce qui faussait les heures annoncées et la simulation. Ils sont mesurés à nouveau tout seuls après la mise à jour.

## 0.2.0 - 2027-01-01

### Nouveautés
- Les administrateurs du serveur installent les nouvelles versions depuis la page Serveur, en un clic. Si la nouvelle version ne marche pas, la précédente revient avec sa base.
- Mises à jour automatiques, au choix : la nuit, à l'heure où il y a le moins d'auditeurs, après avoir prévenu. Une version qui demande une action attend toujours un accord.
- Le numéro de version est en bas de chaque page. Il mène à la liste des nouveautés.
- Simulation dans Planning : ce que la station passerait sur 24 heures ou 7 jours, avec la raison de chaque titre. L'historique donne aussi cette raison.
- Thème clair, sombre ou celui de l'appareil, à choisir dans le menu du compte.

### Améliorations
- Chaque bouton a une icône, la même pour le même geste sur toutes les pages.
- Interface et statistiques plus rapides, surtout avec beaucoup d'auditeurs et un long historique : moins de mémoire et de données envoyées.
- L'analyse des fichiers passe après la radio quand le processeur est chargé.
- Au démarrage, les stations sont préparées une par une : un serveur à plusieurs stations demande beaucoup moins de mémoire.

### Sécurité
- Quand un administrateur du serveur change le mot de passe ou l'adresse d'un compte, la personne reçoit un e-mail, si le serveur en envoie. Le journal garde qui a créé, modifié ou supprimé un compte.
- Avec une base de pays, le mot de passe d'administration d'Icecast ne peut plus être retrouvé à partir des questions qu'Icecast pose à Fadrcast.

## 0.1.0 - 2026-12-30

### Nouveautés
- Première version : bibliothèque, playlists, clocks, planning et interruptions, directs, podcasts, statistiques d'audience, équipes et plusieurs stations.
