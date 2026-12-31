# Équipes et stations

Un serveur Fadrcast peut porter plusieurs stations, tenues par des personnes différentes.

## Les équipes

Une station appartient à une équipe, et les membres de l'équipe la gèrent ensemble. Chaque nouveau compte a son équipe ; il peut faire partie de plusieurs. Une équipe ne voit rien des autres.

| Rôle | Peut |
|---|---|
| Programmateur | gérer la bibliothèque, les playlists, les clocks, le planning et les interruptions, passer au morceau suivant |
| Administrateur | en plus : créer et régler les stations, les mettre à l'antenne, gérer les membres et les DJ |
| Propriétaire | en plus : nommer d'autres propriétaires, supprimer l'équipe |

Une équipe a toujours au moins un propriétaire.

Pour faire venir quelqu'un, ouvrez **Équipes et stations**, puis **Inviter quelqu'un** : Fadrcast crée un lien à envoyer. Il sert une fois, pendant sept jours. Si le serveur envoie des e-mails, le lien peut partir directement à l'adresse de la personne.

## Les comptes

L'administrateur du serveur gère les comptes, dans **Serveur**. Ce rôle ne donne pas accès aux stations des autres équipes. C'est aussi là qu'il choisit qui peut créer un compte :

| Inscriptions | Qui crée un compte |
|---|---|
| Fermées (par défaut) | l'administrateur seulement ; une invitation ne sert qu'à ceux qui ont déjà un compte |
| Sur invitation | aussi les personnes invitées dans une équipe |
| Ouvertes | tout le monde, après confirmation de son adresse. Il faut [régler l'envoi d'e-mails](configuration.md#e-mails) |

L'administrateur peut donner un nouveau mot de passe ou une autre adresse à un compte. La personne en est avertie à l'adresse qu'elle avait, si le serveur [envoie des e-mails](configuration.md#e-mails). Le journal du serveur garde, par leurs numéros, quel administrateur a créé, modifié ou supprimé quel compte.

Chacun peut supprimer son compte, dans **Mon compte**. Les équipes où il est seul disparaissent avec lui, stations comprises.

## Les stations

Chaque station a sa bibliothèque, son planning, ses DJ, son flux et ses statistiques. Rien n'est partagé.

À sa création, une station reçoit une adresse et un dossier à son nom, affichés dans ses réglages. Pour « Ma radio » :

| | |
|---|---|
| Flux | `/stream/ma-radio` |
| Musique | `ma-radio`, dans le dossier de musique du serveur (`MEDIA_PATH`) |
| Point de montage des DJ | celui du flux |

Un fichier posé à côté de ces dossiers n'est à aucune station. L'adresse du flux se change dans les réglages, station hors antenne. Avec un reverse proxy, vérifiez qu'il laisse passer `/stream/` ([HTTPS](https.md)).

Supprimer une station supprime tout ce qu'elle contient, y compris les fichiers de son dossier.

## Combien de stations à la fois

Chaque station à l'antenne a son propre Liquidsoap : quand l'un s'arrête, les autres continuent. Comptez pour chacune 100 Mo de mémoire et un tiers de cœur (mesuré sur un serveur à quatre cœurs, en MP3 à 128 kb/s). Voir aussi la [configuration requise](installation-docker.md#configuration-requise).

`STATIONS_ON_AIR` limite leur nombre à l'antenne, à 5 par défaut. Une station de plus est refusée, avec un message.
