# Équipes et stations

Un serveur Fadrcast peut porter plusieurs stations, tenues par des personnes différentes.

## Les équipes

Une station appartient à une équipe, et les membres de l'équipe la gèrent ensemble. Chaque nouveau compte a son équipe ; il peut faire partie de plusieurs. Une équipe ne voit rien des autres.

| Rôle | Peut |
|---|---|
| Programmateur | gérer la bibliothèque, les playlists et le planning, passer au morceau suivant |
| Administrateur | en plus : créer et régler les stations, les mettre à l'antenne, gérer les membres et les DJ |
| Propriétaire | en plus : nommer d'autres propriétaires, supprimer l'équipe |

Une équipe a toujours au moins un propriétaire.

Pour faire venir quelqu'un, ouvrez **Équipes et stations**, puis **Inviter quelqu'un** : Fadrcast crée un lien à envoyer. Il sert une fois, pendant sept jours.

L'administrateur du serveur gère les comptes, dans **Serveur**. Ce rôle ne donne pas accès aux stations des autres équipes.

## Les stations

Chaque station a sa bibliothèque, son planning, ses DJ, son flux et ses statistiques. Rien n'est partagé.

- La première garde le dossier de musique du serveur (`MEDIA_PATH`) et l'adresse `ICECAST_MOUNT`.
- Les suivantes ont un sous-dossier à leur nom et une adresse comme `/stream/ma-radio`. Les deux s'affichent dans les réglages de la station.

L'adresse du flux se change dans les réglages, station hors antenne. Avec un reverse proxy, vérifiez qu'il laisse passer `/stream/` ([HTTPS](https.md)).

Supprimer une station supprime tout ce qu'elle contient, y compris les fichiers de son sous-dossier. Les fichiers de la première restent sur le disque.

## Combien de stations à la fois

Chaque station à l'antenne a son propre Liquidsoap : quand l'un s'arrête, les autres continuent. Comptez pour chacune 100 Mo de mémoire et un tiers de cœur (mesuré sur un serveur à quatre cœurs, en MP3 à 128 kb/s).

`STATIONS_ON_AIR` limite leur nombre à l'antenne, à 5 par défaut. Une station de plus est refusée, avec un message.
